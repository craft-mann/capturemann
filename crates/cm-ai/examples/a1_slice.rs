//! A1 diagnosis: the app's piece-by-piece transcription over audio held in memory (the slice path
//! of 0.3.7 and of the new code) with the same engine stack as `a1_long_audio`, writing the words
//! as a `transcript.json` and printing the pieces report. Not shipped.
//!
//! `cargo run --release -p cm-ai --example a1_slice -- <audio> --model <ggml> --model-id large --out <dir> [--language en]`

#![allow(clippy::unwrap_used)]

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let samples = decode_16k_mono(Path::new(&args[0])).unwrap();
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
    eprintln!("{report:?}");
    let out = option(&args, "--out").unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        Path::new(&out).join("transcript.json"),
        serde_json::to_vec(&t).unwrap(),
    )
    .unwrap();
    println!("words {}", t.words.len());
}
