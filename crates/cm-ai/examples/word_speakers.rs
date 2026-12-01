//! Word-level speaker check for the speaker clean-up (0.3.9, part 3; not shipped).
//!
//! ```text
//! GATE_DUMP=<dumps> gate_run --system asr  ...   # writes <clip>.words.json
//! GATE_DUMP=<dumps> gate_run --system diar ...   # writes <clip>.segments.json
//! cargo run --release -p cm-ai --example word_speakers -- --sets <sets dir> --dumps <dumps> [--set <name>]
//! ```
//!
//! For every clip that has a reference RTTM and both dumps it labels the recognised words twice
//! (the plain speaker at the word's midpoint, and [`cm_ai::speakers::clean_labels`] on top), maps
//! the found speakers to the reference speakers by the most shared word time, and prints one JSON
//! line per clip: words scored, word speaker errors for both, turns in both, and the turns of the
//! reference. A word is scored when exactly one reference speaker is active at its midpoint.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::Path;

use cm_ai::measure::parse_turns;
use cm_ai::speakers::{assign_words, clean_labels, turns, Segment, WordLabel};
use cm_ai::transcribe::Word;
use cm_core::MediaTime;
use serde_json::{json, Value};

fn option(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn secs(t: f64) -> MediaTime {
    MediaTime::from_ticks((t * cm_core::TICKS_PER_SECOND as f64).round() as i64)
}

/// Errors of `labels` against the reference turns after the best one-to-one mapping.
fn word_errors(
    words: &[Word],
    labels: &[WordLabel],
    reference: &[(f64, f64, String)],
) -> (usize, usize) {
    let mut table: HashMap<(u32, String), usize> = HashMap::new();
    let mut scored: Vec<(u32, String)> = Vec::new();
    for (w, l) in words.iter().zip(labels) {
        let Some(h) = l.speaker else { continue };
        let mid = (w.start.as_secs_f64() + w.end.as_secs_f64()) / 2.0;
        let active: Vec<&String> = reference
            .iter()
            .filter(|(a, b, _)| *a <= mid && mid < *b)
            .map(|(_, _, s)| s)
            .collect();
        let mut distinct = active.clone();
        distinct.sort();
        distinct.dedup();
        if distinct.len() == 1 {
            *table.entry((h, distinct[0].clone())).or_default() += 1;
            scored.push((h, distinct[0].clone()));
        }
    }
    // Greedy one-to-one mapping by the most shared words.
    let mut pairs: Vec<(&(u32, String), &usize)> = table.iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let (mut used_h, mut used_r): (Vec<u32>, Vec<&str>) = (vec![], vec![]);
    let mut map: HashMap<u32, String> = HashMap::new();
    for ((h, r), _) in pairs {
        if !used_h.contains(h) && !used_r.contains(&r.as_str()) {
            used_h.push(*h);
            used_r.push(r.as_str());
            map.insert(*h, r.clone());
        }
    }
    let wrong = scored.iter().filter(|(h, r)| map.get(h) != Some(r)).count();
    (scored.len(), wrong)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sets = std::path::PathBuf::from(option(&args, "--sets").expect("--sets"));
    let dumps = std::path::PathBuf::from(option(&args, "--dumps").expect("--dumps"));
    let only = option(&args, "--set");
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(sets.join("manifest.json")).unwrap())
            .unwrap();
    for clip in manifest["clips"].as_array().unwrap() {
        let id = clip["id"].as_str().unwrap();
        if only.as_deref().is_some_and(|s| clip["set"] != s) {
            continue;
        }
        let (Some(rttm), Ok(w), Ok(g)) = (
            clip["rttm"]
                .as_str()
                .and_then(|f| std::fs::read_to_string(sets.join(f)).ok()),
            std::fs::read_to_string(dumps.join(format!("{id}.words.json"))),
            std::fs::read_to_string(dumps.join(format!("{id}.segments.json"))),
        ) else {
            continue;
        };
        let words: Vec<Word> = serde_json::from_str::<Vec<Value>>(&w)
            .unwrap()
            .iter()
            .map(|v| Word {
                text: v["text"].as_str().unwrap().into(),
                start: secs(v["start"].as_f64().unwrap()),
                end: secs(v["end"].as_f64().unwrap()),
                confidence: 0.9,
            })
            .collect();
        let mut names: Vec<String> = Vec::new();
        let segments: Vec<Segment> = serde_json::from_str::<Vec<Value>>(&g)
            .unwrap()
            .iter()
            .map(|v| {
                let n = v["speaker"].as_str().unwrap().to_owned();
                let id = names.iter().position(|x| *x == n).unwrap_or_else(|| {
                    names.push(n);
                    names.len() - 1
                }) as u32;
                Segment {
                    start: secs(v["start"].as_f64().unwrap()),
                    end: secs(v["end"].as_f64().unwrap()),
                    speaker: id,
                    energy: 0.0,
                }
            })
            .collect();
        let reference: Vec<(f64, f64, String)> = parse_turns(&rttm)
            .unwrap()
            .into_iter()
            .map(|t| (t.start, t.end, t.speaker))
            .collect();
        let plain = assign_words(&words, &segments);
        let cleaned = clean_labels(&words, &plain);
        let (n, e_plain) = word_errors(&words, &plain, &reference);
        let (_, e_clean) = word_errors(&words, &cleaned, &reference);
        println!(
            "{}",
            json!({
                "clip": id, "set": clip["set"], "language": clip["language"], "split": clip["split"],
                "words": words.len(), "scored": n, "errors_plain": e_plain, "errors_clean": e_clean,
                "turns_plain": turns(&words, &plain).len(), "turns_clean": turns(&words, &cleaned).len(),
                "ref_turns": reference.len(),
            })
        );
    }
    let _ = Path::new("");
}
