//! The audio quality gate's runner (0.3.8, A2). Not shipped; never downloads anything.
//!
//! Measures one set of the gate with the product's own engines and prints one JSON line per clip
//! and a last `summary` line (peak memory of this process, model load time). The orchestration
//! (all sets, three runs, the comparison with the stored baseline) is `cm-regress --tier audio`;
//! how to build the sets and read the numbers: `docs/development/audio-gate.md`.
//!
//! ```text
//! cargo run --release -p cm-ai --example gate_run -- --sets <dir with manifest.json> --set <name>
//!     --system asr|diar --model-id <id> [--model <ggml file>] [--sherpa <dir with the two .onnx>]
//!     [--only <clip id substring>] [--show-text]
//! ```
//!
//! * `asr`: the app's own path for a transcript: `transcribe_pieces` over `RepairTimes` over the
//!   quiet-input lift (`pipeline::Configured`), exactly as `cm-daemon` assembles it by default
//!   (gate off, repair of word times on); then the shape check (`guard::drop_unsupported` and
//!   `drop_doubtful`) for the languages the shipped build applies it to (`guard::applies_to`).
//!   Per clip: word errors against the reference text (speech clips), words written over
//!   non-speech (probe clips, and the stretches of speech clips with known speech spans), time and
//!   audio seconds. Both the count before the shape check (`words_raw`) and after (`words`) are
//!   printed, so a later change of that rule can be compared.
//! * `diar`: the speaker engine as the app runs it (`diarize_audio`, speaker count unknown), and
//!   once more with the true count: DER against the reference turns, and the count found.
//!
//! One process measures one set, so the peak resident memory in the summary belongs to that set.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::time::Instant;

use cm_ai::audio::decode_16k_mono;
use cm_ai::measure::{diarization_errors, parse_turns, word_errors, word_errors_exact, Turn};
use cm_ai::model::{Catalog, ModelStore};
use cm_ai::pieces::transcribe_pieces;
use cm_ai::pipeline::{Configured, Normalize, RepairTimes};
use cm_ai::speaker_engine::{SherpaDiarizer, SherpaEngine, TurnEngine};
use cm_ai::speakers::{diarize_audio, DiarizeHints, DiarizeInput, DiarizeOptions};
use cm_ai::transcribe::{Pcm16k, Word};
use cm_ai::whisper::WhisperTranscriber;
use cm_core::{MediaTime, TICKS_PER_SECOND};
use serde_json::{json, Value};

fn option(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn secs(t: MediaTime) -> f64 {
    t.ticks() as f64 / TICKS_PER_SECOND as f64
}

/// Union of spans, each widened by `guard` seconds, merged and sorted.
fn widened(spans: &[(f64, f64)], guard: f64) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = spans.iter().map(|&(a, b)| (a - guard, b + guard)).collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (a, b) in v {
        match out.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Seconds of `total` that lie outside the (merged) spans.
fn outside_secs(spans: &[(f64, f64)], total: f64) -> f64 {
    let inside: f64 = spans
        .iter()
        .map(|&(a, b)| (b.min(total) - a.max(0.0)).max(0.0))
        .sum();
    (total - inside).max(0.0)
}

fn words_outside(words: &[Word], spans: &[(f64, f64)]) -> usize {
    words
        .iter()
        // Marks such as "." or "-" alone are not words (Whisper writes them over silence).
        .filter(|w| w.text.chars().any(char::is_alphanumeric))
        .filter(|w| {
            let mid = (secs(w.start) + secs(w.end)) / 2.0;
            !spans.iter().any(|&(a, b)| mid >= a && mid <= b)
        })
        .count()
}

fn spans_of(clip: &Value) -> Option<Vec<(f64, f64)>> {
    let v = clip.get("speech_spans")?.as_array()?;
    Some(
        v.iter()
            .filter_map(|s| Some((s.get(0)?.as_f64()?, s.get(1)?.as_f64()?)))
            .collect(),
    )
}

fn run_asr(
    clips: &[Value],
    dir: &Path,
    model: &Path,
    model_id: &str,
    args: &[String],
) -> (f64, usize) {
    let began = Instant::now();
    let whisper = WhisperTranscriber::load(model, model_id, true).unwrap();
    let load = began.elapsed().as_secs_f64();
    let configured = Configured {
        inner: &whisper,
        vad: None,
        gate: None,
        normalize: Some(Normalize::default()),
    };
    let repaired = RepairTimes { inner: &configured };
    let mut done = 0;
    for clip in clips {
        let id = clip["id"].as_str().unwrap();
        if let Some(only) = option(args, "--only") {
            if !id.contains(&only) {
                continue;
            }
        }
        let language = clip["language"].as_str().unwrap();
        let samples = decode_16k_mono(&dir.join(clip["wav"].as_str().unwrap())).unwrap();
        let audio_secs = samples.len() as f64 / 16_000.0;
        let began = Instant::now();
        let (mut tr, report) = transcribe_pieces(
            &repaired,
            Pcm16k {
                samples: &samples,
                start: MediaTime::ZERO,
            },
            Some(language),
            None,
            &mut |_| true,
        )
        .unwrap();
        let transcribe_secs = began.elapsed().as_secs_f64();
        let words_raw = tr.words.len();
        // The checks of the text against the audio as `transcribe_recording_resumable` applies
        // them (AI-1.AC12, AC17).
        let (kept, _sounds, dropped) = cm_ai::guard::check_lines(
            std::mem::take(&mut tr.words),
            &samples,
            MediaTime::ZERO,
            &tr.language,
        );
        let dropped_lines = dropped.len();
        tr.words = kept;
        // `GATE_DUMP=<dir>`: the words of each clip as `<id>.words.json` (seconds), for the
        // word-level speaker check (`word_speakers` example).
        if let Ok(d) = std::env::var("GATE_DUMP") {
            let words: Vec<Value> = tr
                .words
                .iter()
                .map(|w| json!({"text": w.text, "start": w.start.as_secs_f64(), "end": w.end.as_secs_f64(), "confidence": w.confidence}))
                .collect();
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(
                Path::new(&d).join(format!("{id}.words.json")),
                json!(words).to_string(),
            )
            .unwrap();
        }
        let hyp = tr.text();
        let mut row = json!({
            "type": "asr", "clip": id, "set": clip["set"], "language": language,
            "split": clip["split"], "kind": clip["kind"],
            "audio_secs": audio_secs, "secs": transcribe_secs,
            "words_raw": words_raw, "words": tr.words.len(), "dropped_lines": dropped_lines,
            "pieces": report.pieces,
        });
        if let Some(reference) = clip["reference"]
            .as_str()
            .and_then(|f| std::fs::read_to_string(dir.join(f)).ok())
        {
            let e = word_errors_exact(&reference, &hyp);
            let f = word_errors(&reference, &hyp);
            row["ref_words"] = json!(e.reference_words);
            row["errors"] = json!(e.errors());
            row["substitutions"] = json!(e.substitutions);
            row["insertions"] = json!(e.insertions);
            row["deletions"] = json!(e.deletions);
            row["errors_folded"] = json!(f.errors());
        }
        // Words over non-speech: the whole clip for a probe, the gaps for a clip with known spans.
        let spans = if clip["kind"] == "nonspeech" {
            Some(Vec::new())
        } else {
            spans_of(clip).map(|s| widened(&s, 0.5))
        };
        if let Some(spans) = spans {
            row["nonspeech_secs"] = json!(outside_secs(&spans, audio_secs));
            row["invented_words"] = json!(words_outside(&tr.words, &spans));
        }
        if args.iter().any(|a| a == "--show-text") {
            row["text_head"] = json!(hyp.chars().take(240).collect::<String>());
        }
        println!("{row}");
        done += 1;
    }
    (load, done)
}

/// The two speaker models, linked into a private store (the app's file names).
fn model_store(dir: &Path, models: &Path) -> ModelStore {
    let store = ModelStore::with_catalog(dir, Catalog::builtin());
    std::fs::create_dir_all(store.models_dir()).unwrap();
    for (id, names) in [
        (
            cm_ai::speaker_engine::SEGMENTATION_ID,
            &["pyannote-segmentation-3-0.onnx", "model.onnx"][..],
        ),
        (
            cm_ai::speaker_engine::EMBEDDING_ID,
            &[
                "campplus-sv-zh-en-16k-advanced.onnx",
                "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx",
            ][..],
        ),
    ] {
        // `GATE_EMBEDDING=<onnx file>` swaps the voice-print model (0.3.9 model comparison).
        let swapped = (id == cm_ai::speaker_engine::EMBEDDING_ID)
            .then(|| std::env::var("GATE_EMBEDDING").ok())
            .flatten()
            .map(PathBuf::from);
        let from = swapped.unwrap_or_else(|| {
            names
                .iter()
                .map(|n| models.join(n))
                .find(|p| p.is_file())
                .unwrap_or_else(|| panic!("none of {names:?} in {}", models.display()))
        });
        let file = &store.catalog().get(id).unwrap().file;
        let to = store.models_dir().join(file);
        #[cfg(unix)]
        std::os::unix::fs::symlink(from.canonicalize().unwrap(), to).unwrap();
        #[cfg(not(unix))]
        std::fs::copy(from, to).map(drop).unwrap();
    }
    store
}

fn found_turns(samples: &[f32], models: &Path, count: Option<u32>) -> (Vec<Turn>, f64) {
    let dir = tempfile::tempdir().unwrap();
    let engine: std::sync::Arc<dyn TurnEngine> = std::sync::Arc::new(SherpaEngine::default());
    let mut d = SherpaDiarizer::with_engine(model_store(dir.path(), models), engine);
    // `GATE_THRESHOLD=<f32>`: the clustering distance of an automatic run (measurements).
    if let Some(t) = std::env::var("GATE_THRESHOLD")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        d = d.with_tuning(cm_ai::speaker_engine::Tuning {
            auto_threshold: t,
            ..Default::default()
        });
    }
    let input = DiarizeInput {
        mix: samples,
        mic: None,
        system: None,
        start: MediaTime::ZERO,
        gaps: &[],
    };
    let opts = DiarizeOptions {
        hints: DiarizeHints {
            num_speakers: count,
            ..Default::default()
        },
        headset: false,
        display_name: "Me",
        created: "2026-11-26T00:00:00Z",
    };
    let began = Instant::now();
    let out = diarize_audio(&d, &input, &opts, &mut |_| true).unwrap();
    let took = began.elapsed().as_secs_f64();
    let turns = out
        .file
        .segments
        .iter()
        .map(|s| Turn {
            start: s.start.as_secs_f64(),
            end: s.end.as_secs_f64(),
            speaker: s.speaker.to_string(),
        })
        .collect();
    (turns, took)
}

fn run_diar(clips: &[Value], dir: &Path, models: &Path, args: &[String]) -> usize {
    let mut done = 0;
    for clip in clips {
        let id = clip["id"].as_str().unwrap();
        if let Some(only) = option(args, "--only") {
            if !id.contains(&only) {
                continue;
            }
        }
        let Some(rttm) = clip["rttm"]
            .as_str()
            .and_then(|f| std::fs::read_to_string(dir.join(f)).ok())
        else {
            continue;
        };
        let reference = parse_turns(&rttm).unwrap();
        let samples = decode_16k_mono(&dir.join(clip["wav"].as_str().unwrap())).unwrap();
        let audio_secs = samples.len() as f64 / 16_000.0;
        let truth = diarization_errors(&reference, &[], 0.25).reference_speakers;
        let (turns, took) = found_turns(&samples, models, None);
        if let Ok(dd) = std::env::var("GATE_DUMP") {
            let segs: Vec<Value> = turns
                .iter()
                .map(|t| json!({"start": t.start, "end": t.end, "speaker": t.speaker}))
                .collect();
            std::fs::create_dir_all(&dd).unwrap();
            std::fs::write(
                Path::new(&dd).join(format!("{id}.segments.json")),
                json!(segs).to_string(),
            )
            .unwrap();
        }
        let d = diarization_errors(&reference, &turns, 0.25);
        let (turns_n, took_n) = found_turns(&samples, models, Some(truth as u32));
        let dn = diarization_errors(&reference, &turns_n, 0.25);
        let row = json!({
            "type": "diar", "clip": id, "set": clip["set"], "language": clip["language"],
            "split": clip["split"], "audio_secs": audio_secs, "secs": took, "secs_true_count": took_n,
            "ref_speakers": truth, "found_speakers": d.found_speakers,
            "scored": d.scored, "missed": d.missed, "false_alarm": d.false_alarm, "confusion": d.confusion,
            "scored_true_count": dn.scored,
            "errors_true_count": dn.missed + dn.false_alarm + dn.confusion,
        });
        println!("{row}");
        done += 1;
    }
    done
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(option(&args, "--sets").expect("--sets <dir>"));
    let set = option(&args, "--set").expect("--set <name>");
    let system = option(&args, "--system").expect("--system asr|diar");
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    let clips: Vec<Value> = manifest["clips"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["set"] == set.as_str())
        .cloned()
        .collect();
    if clips.is_empty() {
        eprintln!("gate_run: no clip of set `{set}` in the manifest");
        std::process::exit(2);
    }
    let began = Instant::now();
    let (load_secs, clips_done) = match system.as_str() {
        "asr" => {
            let model = PathBuf::from(option(&args, "--model").expect("--model <ggml file>"));
            let id = option(&args, "--model-id").expect("--model-id");
            run_asr(&clips, &dir, &model, &id, &args)
        }
        "diar" => {
            let models = PathBuf::from(option(&args, "--sherpa").expect("--sherpa <dir>"));
            (0.0, run_diar(&clips, &dir, &models, &args))
        }
        other => {
            eprintln!("gate_run: unknown system `{other}`");
            std::process::exit(2);
        }
    };
    println!(
        "{}",
        json!({
            "type": "summary", "set": set, "system": system, "clips": clips_done,
            "load_secs": load_secs, "wall_secs": began.elapsed().as_secs_f64(),
            "peak_rss_mb": cm_core::perf::peak_rss_bytes().map(|b| b / 1_000_000),
            "model_id": option(&args, "--model-id"),
        })
    );
}
