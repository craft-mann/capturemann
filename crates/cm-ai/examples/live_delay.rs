//! Where the live transcript's delay goes (release 0.4.1 F1): cuts a WAV the way the live reader
//! does and times the reading of each piece under one set of options. Not shipped, never
//! downloads, no microphone and no sound.
//!
//! ```text
//! cargo run --release -p cm-ai --example live_delay -- --model <ggml file> --model-id base
//!     --audio <wav> [--reference <text file>] [--threads 2] [--dtw on|off] [--audio-ctx on|off]
//!     [--flash on|off] [--fallback on|off] [--language en]
//! ```
//!
//! `audio-ctx on` shortens the encoder context to the piece (plus one second) instead of 30 s.
//! Prints one line per piece (length, reading time, text) and one JSON line of totals: the
//! reading time divided by the audio length is the real-time factor of the live reader; the
//! delay after a pause is about `PHRASE_PAUSE_SECS + reading time`.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::time::Instant;

use cm_ai::audio::{decode_16k_mono, SAMPLE_RATE};
use cm_ai::live_text::{read_piece, Cutter, History};
use cm_ai::measure::word_errors;
use cm_ai::whisper::WhisperTranscriber;

fn arg(name: &str) -> Option<String> {
    let a: Vec<String> = std::env::args().collect();
    a.iter()
        .position(|x| x == name)
        .and_then(|i| a.get(i + 1).cloned())
}

fn on(name: &str, default: bool) -> bool {
    arg(name).map_or(default, |v| v == "on")
}

fn main() {
    let model = PathBuf::from(arg("--model").expect("--model"));
    let model_id = arg("--model-id").unwrap_or_else(|| "base".into());
    let audio = PathBuf::from(arg("--audio").expect("--audio"));
    let threads: i32 = arg("--threads").and_then(|v| v.parse().ok()).unwrap_or(2);
    let dtw = on("--dtw", true);
    let audio_ctx = on("--audio-ctx", false);
    let flash = on("--flash", false);
    let fallback = on("--fallback", true);
    let language = arg("--language").unwrap_or_else(|| "en".into());

    // An id without alignment heads turns DTW off.
    let id_for_load = if dtw {
        model_id.clone()
    } else {
        "no-dtw".into()
    };
    let mut w = WhisperTranscriber::load_with(&model, &id_for_load, false, flash)
        .unwrap()
        .with_threads(threads)
        .with_n_max_text_ctx(0);
    let mut decode = w.decode().clone();
    if !fallback {
        decode.temperature_inc = Some(0.0);
    }
    w.set_decode(decode.clone());

    let mut samples = decode_16k_mono(&audio).unwrap();
    let audio_secs = samples.len() as f64 / f64::from(SAMPLE_RATE);
    samples.extend(std::iter::repeat_n(0.0, SAMPLE_RATE as usize * 3));
    let mut cutter = Cutter::new();
    let mut pieces = Vec::new();
    for chunk in samples.chunks(SAMPLE_RATE as usize / 10) {
        pieces.extend(cutter.push(chunk));
    }

    let mut history = History::default();
    let mut fed = 0usize;
    let (mut read_s, mut piece_s, mut text) = (0.0f64, 0.0f64, String::new());
    for p in &pieces {
        let len = p.samples.len() as f64 / f64::from(SAMPLE_RATE);
        let mut d = decode.clone();
        if audio_ctx {
            // 50 encoder frames per second, plus a second of room, never above 30 s.
            d.audio_ctx = Some((((len + 1.0) * 50.0).ceil() as i32).clamp(100, 1500));
        }
        w.set_decode(d);
        let upto = (p.start as usize + p.samples.len()).min(samples.len());
        history.push(&samples[fed..upto]);
        fed = upto;
        let t = Instant::now();
        let lines = read_piece(&w, p, &mut history, Some(&language), None, &mut |_| true).unwrap();
        let took = t.elapsed().as_secs_f64();
        read_s += took;
        piece_s += len;
        let joined = lines
            .iter()
            .map(|l| format!("[{:.1}-{:.1}] {}", l.start_s, l.end_s, l.text))
            .collect::<Vec<_>>()
            .join(" | ");
        println!("piece {len:5.1}s read {took:5.2}s  {joined}");
        text.push(' ');
        text.push_str(
            &lines
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    let wer = arg("--reference").map(|f| {
        let r = std::fs::read_to_string(f).unwrap();
        let e = word_errors(&r, &text);
        serde_json::json!({ "errors": e.errors(), "words": e.reference_words })
    });
    println!(
        "{}",
        serde_json::json!({
            "threads": threads, "dtw": dtw, "audio_ctx": audio_ctx, "flash": flash,
            "fallback": fallback, "pieces": pieces.len(), "audio_secs": audio_secs,
            "piece_secs": piece_s, "read_secs": read_s, "rtf": read_s / piece_s.max(1e-9),
            "wer": wer,
        })
    );
}
