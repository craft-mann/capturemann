//! 0.3.9 carry-over 1.6 (not shipped): how many words would a Silero second opinion remove, over
//! non-speech clips (words that are all invented) and over speech clips (words that are all real)?
//!
//! ```text
//! GATE_DUMP=<dumps> gate_run --system asr ...        # writes <clip>.words.json
//! silero_check --sets <dir with manifest.json> --dumps <dumps> --model <ggml-silero-v5.1.2.bin> [--set <name>]
//! ```
//!
//! For each clip with a words dump: the word count, and for each speech-share threshold the number
//! of words whose span has a Silero speech share below it (`removed_<t>`). On a clip with
//! `kind: nonspeech` every word counts as invented; on a speech clip every removed word is a loss.
//!
//! 0.4.0 E7: `removed_<t>_c<c>` is the combined rule, a line removed only when its speech share is
//! below `t` **and** the mean confidence of its words is below `c` (a dump with confidences).

#![allow(clippy::unwrap_used)]

use std::path::Path;

use cm_ai::audio::decode_16k_mono;
use cm_ai::silero::{speech_share, SileroVad};
use serde_json::{json, Value};

fn option(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sets = std::path::PathBuf::from(option(&args, "--sets").expect("--sets"));
    let dumps = std::path::PathBuf::from(option(&args, "--dumps").expect("--dumps"));
    let model = option(&args, "--model").expect("--model");
    let only = option(&args, "--set");
    let vad = SileroVad::load(Path::new(&model)).unwrap();
    let m: Value =
        serde_json::from_str(&std::fs::read_to_string(sets.join("manifest.json")).unwrap())
            .unwrap();
    for c in m["clips"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        if only.as_deref().is_some_and(|s| c["set"] != s) {
            continue;
        }
        let Ok(words) = std::fs::read_to_string(dumps.join(format!("{id}.words.json"))) else {
            continue;
        };
        let words: Vec<Value> = serde_json::from_str(&words).unwrap();
        let samples = decode_16k_mono(&sets.join(c["wav"].as_str().unwrap())).unwrap();
        let probs = vad.probabilities(&samples).unwrap();
        let mut row = json!({"clip": id, "set": c["set"], "language": c["language"], "kind": c["kind"],
            "audio_secs": samples.len() as f64 / 16000.0, "words": words.len()});
        // Lines as the guard sees them: words joined until a pause of 0.8 s or 7 s of speech.
        // (start, end, words, sum of confidences)
        let mut lines: Vec<(f64, f64, usize, f64)> = Vec::new();
        for w in &words {
            let (a, b) = (w["start"].as_f64().unwrap(), w["end"].as_f64().unwrap());
            let confidence = w["confidence"].as_f64();
            match lines.last_mut() {
                Some(l) if a - l.1 <= 0.8 && b - l.0 <= 7.0 => {
                    l.1 = b;
                    l.2 += 1;
                    l.3 += confidence.unwrap_or(1.0);
                }
                _ => lines.push((a, b, 1, confidence.unwrap_or(1.0))),
            }
        }
        for t in [0.05, 0.1, 0.2, 0.3, 0.5] {
            let removed: usize = lines
                .iter()
                .filter(|l| speech_share(&probs, l.0, l.1, 0.5) < t)
                .map(|l| l.2)
                .sum();
            row[format!("removed_{t}")] = json!(removed);
            if words.iter().all(|w| w["confidence"].is_number()) {
                for c in [0.3, 0.4, 0.5, 0.6, 0.7, 0.8] {
                    let removed: usize = lines
                        .iter()
                        .filter(|l| {
                            l.3 / (l.2 as f64) < c && speech_share(&probs, l.0, l.1, 0.5) < t
                        })
                        .map(|l| l.2)
                        .sum();
                    row[format!("removed_{t}_c{c}")] = json!(removed);
                }
            }
        }
        println!("{row}");
    }
}
