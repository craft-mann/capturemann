//! A1 robustness check: the app's piece-by-piece transcription of the same audio started at several
//! offsets (a piece that starts a few ms earlier or later), one model load for all runs. Builds
//! against the 0.3.7 code and the new code alike (only `transcribe_pieces` and the pipeline).
//!
//! `a1_offsets --model <ggml> --model-id large --offsets -160,-80,0,80 [--base-sample N] [--language en] <audio.wav>...`
//!
//! A positive offset drops that many ms from the start, a negative one puts that many ms of digital
//! silence before it. `--base-sample N` first drops N samples (to start at a piece's own cut). A
//! `<audio>.txt` beside the file is the reference: WER is printed. Prints one JSON line per run with
//! the words, the share of 8-word groups that repeat an earlier one, and the WER. Not shipped.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;
use std::path::Path;

use cm_ai::audio::decode_16k_mono;
use cm_ai::pieces::transcribe_pieces;
use cm_ai::transcribe::{Pcm16k, Transcriber};
use cm_ai::whisper::WhisperTranscriber;
use cm_core::MediaTime;

fn option(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn dup_share(words: &[String]) -> f64 {
    let fold: Vec<String> = words
        .iter()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect()
        })
        .collect();
    if fold.len() < 8 {
        return 0.0;
    }
    let mut seen: HashSet<&[String]> = HashSet::new();
    let mut dup = 0usize;
    for i in 0..=fold.len() - 8 {
        if !seen.insert(&fold[i..i + 8]) {
            dup += 1;
        }
    }
    dup as f64 / (fold.len() - 7) as f64
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let whisper = WhisperTranscriber::load(
        Path::new(&option(&args, "--model").unwrap()),
        &option(&args, "--model-id").unwrap(),
        true,
    )
    .unwrap();
    let settings = cm_ai::pipeline::PipelineSettings::from_settings(&Default::default());
    let configured = cm_ai::pipeline::Configured {
        inner: &whisper,
        vad: None,
        gate: settings.gate.then(Default::default),
        normalize: settings
            .lift_quiet_input
            .then(cm_ai::pipeline::Normalize::default),
    };
    let repaired = cm_ai::pipeline::RepairTimes { inner: &configured };
    let engine: &dyn Transcriber = if settings.repair_word_times {
        &repaired
    } else {
        &configured
    };
    let language = option(&args, "--language");
    let offsets: Vec<i64> = option(&args, "--offsets")
        .unwrap()
        .split(',')
        .map(|s| s.parse().unwrap())
        .collect();
    let base: usize = option(&args, "--base-sample")
        .map(|s| s.parse().unwrap())
        .unwrap_or(0);
    let files: Vec<&String> = args.iter().filter(|a| a.ends_with(".wav")).collect();
    for file in files {
        let all = decode_16k_mono(Path::new(file)).unwrap();
        let reference = std::fs::read_to_string(Path::new(file).with_extension("txt")).ok();
        for d in &offsets {
            let start = base as i64 + d * 16;
            let mut samples: Vec<f32> = Vec::new();
            if start < 0 {
                samples.extend(std::iter::repeat_n(0.0, (-start) as usize));
                samples.extend_from_slice(&all);
            } else {
                samples.extend_from_slice(&all[(start as usize).min(all.len())..]);
            }
            let (t, report) = transcribe_pieces(
                engine,
                Pcm16k {
                    samples: &samples,
                    start: MediaTime::ZERO,
                },
                language.as_deref(),
                None,
                &mut |_| true,
            )
            .unwrap();
            let texts: Vec<String> = t.words.iter().map(|w| w.text.clone()).collect();
            let wer = reference.as_ref().map(|r| {
                let e = cm_ai::measure::word_errors(r, &texts.join(" "));
                100.0 * e.errors() as f64 / e.reference_words.max(1) as f64
            });
            println!(
                "{}",
                serde_json::json!({
                    "file": Path::new(file).file_name().unwrap().to_string_lossy(),
                    "offset_ms": d, "words": texts.len(),
                    "dup_share": (dup_share(&texts) * 1000.0).round() / 1000.0,
                    "wer": wer.map(|w| (w * 100.0).round() / 100.0),
                    "split": report.split, "repeats_dropped": report.repeats_dropped,
                })
            );
        }
    }
}
