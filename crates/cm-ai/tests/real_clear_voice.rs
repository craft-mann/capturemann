//! Clear voice with the real enhancer (0.3.9, VOC-2.AC27): the cleaned copy of a clip has the
//! length of the original and, transcribed by the real speech model, a word error within one
//! point of the original's. Ignored by default; it never downloads anything and prints counts
//! only (no text).
//!
//! ```text
//! CM_ENHANCE_MODEL=/path/to/dpdfnet2.onnx \
//! CM_WHISPER_MODEL=/path/to/ggml-small.bin \
//! CM_WHISPER_AUDIO=/path/to/speech.wav \
//! CM_WHISPER_REFERENCE=/path/to/reference.txt \
//!   cargo test -p cm-ai --test real_clear_voice -- --ignored --nocapture
//! ```
//!
//! `CM_WHISPER_LANGUAGE` is optional (default `auto`). The word error is compared in points
//! (`CM_CLEAR_VOICE_POINTS`, default 1.0): a clip with overlapping talkers can cost more (the
//! measurement of Dec 1, 2026 had +2.05 on the synthetic overlap set); use a clean clip for the
//! rule of the plan.

#![cfg(feature = "sherpa")]
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use cm_ai::audio::decode_16k_mono;
use cm_ai::enhance::{clear_voice_file, export_enhancer, model_path};
use cm_ai::transcribe::{word_error_rate, Pcm16k, Transcriber};
use cm_ai::whisper::WhisperTranscriber;
use cm_core::MediaTime;

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn wer_of(t: &WhisperTranscriber, samples: &[f32], language: Option<&str>, reference: &str) -> f64 {
    let out = t
        .transcribe(
            Pcm16k {
                samples,
                start: MediaTime::ZERO,
            },
            language,
            &mut |_| true,
        )
        .expect("transcribe");
    word_error_rate(reference, &out.text()) * 100.0
}

#[test]
#[ignore = "needs the enhancer model, a speech model and a clip with its reference; see the file docs"]
fn clear_voice_keeps_the_length_and_the_words() {
    let (Some(whisper), Some(audio), Some(reference)) = (
        env_path("CM_WHISPER_MODEL"),
        env_path("CM_WHISPER_AUDIO"),
        env_path("CM_WHISPER_REFERENCE"),
    ) else {
        println!("SKIPPED: set CM_WHISPER_MODEL, CM_WHISPER_AUDIO and CM_WHISPER_REFERENCE");
        return;
    };
    let Ok(model) = model_path() else {
        println!("SKIPPED: set CM_ENHANCE_MODEL to dpdfnet2.onnx");
        return;
    };
    let reference = std::fs::read_to_string(reference).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cleaned = dir.path().join("clear.wav");
    let began = std::time::Instant::now();
    let mut last = 0.0;
    let done = clear_voice_file(
        &audio,
        &cleaned,
        &mut export_enhancer(model),
        &mut |p| last = p,
        &|| false,
    )
    .unwrap();
    assert!(done && (last - 1.0).abs() < 1e-9);
    let original = decode_16k_mono(&audio).unwrap();
    let clear = decode_16k_mono(&cleaned).unwrap();
    let secs = original.len() as f64 / 16_000.0;
    println!(
        "audio {secs:.1} s cleaned in {:.1} s ({:.1}x real time)",
        began.elapsed().as_secs_f64(),
        secs / began.elapsed().as_secs_f64().max(1e-9)
    );
    // Same length within 20 ms.
    let diff = (original.len() as f64 - clear.len() as f64).abs() / 16.0;
    println!("length difference {diff:.1} ms");
    assert!(diff <= 20.0, "the cleaned copy is {diff} ms off");

    let t = WhisperTranscriber::load(&whisper, "clear-voice", true).unwrap();
    let language = std::env::var("CM_WHISPER_LANGUAGE").ok();
    let before = wer_of(&t, &original, language.as_deref(), &reference);
    let after = wer_of(&t, &clear, language.as_deref(), &reference);
    println!(
        "word error original {before:.2} %, cleaned {after:.2} %, change {:+.2} points",
        after - before
    );
    let allowed: f64 = std::env::var("CM_CLEAR_VOICE_POINTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    assert!(
        after - before <= allowed,
        "word error rose by {:.2} points (allowed {allowed})",
        after - before
    );
}
