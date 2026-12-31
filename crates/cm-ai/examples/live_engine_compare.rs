//! The live transcript engines side by side (release 0.4.2 N1, `specs/plans/release-0.4.2-plan.md`):
//! the Whisper live reader as shipped and tinyasr read the same recording, and the word errors
//! against a reference text, the reading speed and the delay are printed for each. Not shipped,
//! never downloads, no microphone and no sound.
//!
//! ```text
//! cargo run --release -p cm-ai --no-default-features --features tinyasr --example live_engine_compare --
//!     --audio <wav or any audio FFmpeg reads> --reference <text file> --language en|vi
//!     --whisper-model <ggml file> --model-id small
//!     --tinyasr-model <.tzf> --vad <silero_vad.onnx> [--threads 4]
//! ```
//!
//! Delay: for tinyasr the audio time at which a word first showed in the open text minus the end
//! time the engine gave it (median and 90th percentile); for the live reader a phrase shows after
//! `PHRASE_PAUSE_SECS` plus its reading time, the mean of which is printed. The reference text is
//! the person-checked words of the recording.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use cm_ai::audio::{decode_16k_mono, SAMPLE_RATE};
use cm_ai::live_text::{read_piece, Cutter, History, PHRASE_PAUSE_SECS};
use cm_ai::measure::{word_errors, word_errors_exact};
use cm_ai::whisper::WhisperTranscriber;

fn arg(name: &str) -> Option<String> {
    let a: Vec<String> = std::env::args().collect();
    a.iter()
        .position(|x| x == name)
        .and_then(|i| a.get(i + 1).cloned())
}

fn percentile(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

fn main() {
    let audio = PathBuf::from(arg("--audio").expect("--audio"));
    let reference = std::fs::read_to_string(arg("--reference").expect("--reference")).unwrap();
    let language = arg("--language").unwrap_or_else(|| "en".into());
    let threads: i32 = arg("--threads").and_then(|v| v.parse().ok()).unwrap_or(4);
    let mut samples = decode_16k_mono(&audio).unwrap();
    let audio_secs = samples.len() as f64 / f64::from(SAMPLE_RATE);
    let score = |text: &str| {
        let e = word_errors(&reference, text);
        let x = word_errors_exact(&reference, text);
        serde_json::json!({ "errors": e.errors(), "errors_with_tones": x.errors(),
                            "words": e.reference_words })
    };

    // The live reader as shipped: the encoder context fitted to each phrase.
    let mut whisper = serde_json::Value::Null;
    if let Some(model) = arg("--whisper-model") {
        let id = arg("--model-id").unwrap_or_else(|| "small".into());
        let mut w = WhisperTranscriber::load_with(&PathBuf::from(model), &id, false, false)
            .unwrap()
            .with_threads(threads)
            .with_n_max_text_ctx(0);
        let decode = w.decode().clone();
        let mut padded = samples.clone();
        padded.extend(std::iter::repeat_n(0.0, SAMPLE_RATE as usize * 3));
        let mut cutter = Cutter::new();
        let mut pieces = Vec::new();
        for chunk in padded.chunks(SAMPLE_RATE as usize / 10) {
            pieces.extend(cutter.push(chunk));
        }
        let mut history = History::default();
        let (mut fed, mut read_s, mut text) = (0usize, Vec::new(), String::new());
        for p in &pieces {
            let len = p.samples.len() as f64 / f64::from(SAMPLE_RATE);
            let mut d = decode.clone();
            d.audio_ctx = Some((((len + 1.0) * 50.0).ceil() as i32).clamp(100, 1500));
            w.set_decode(d);
            let upto = (p.start as usize + p.samples.len()).min(padded.len());
            history.push(&padded[fed..upto]);
            fed = upto;
            let t = Instant::now();
            let lines =
                read_piece(&w, p, &mut history, Some(&language), None, &mut |_| true).unwrap();
            read_s.push(t.elapsed().as_secs_f64());
            for l in lines {
                text.push(' ');
                text.push_str(&l.text);
            }
        }
        let mean = read_s.iter().sum::<f64>() / read_s.len().max(1) as f64;
        whisper = serde_json::json!({
            "score": score(&text), "pieces": pieces.len(),
            "read_secs_mean": mean, "read_secs_max": read_s.iter().cloned().fold(0.0, f64::max),
            "delay_after_phrase_mean_secs": PHRASE_PAUSE_SECS + mean,
            "rtf": read_s.iter().sum::<f64>() / audio_secs,
        });
    }

    // tinyasr, streamed in 100 ms chunks the way the recording would feed it.
    let mut tiny = serde_json::Value::Null;
    if let (Some(model), Some(vad)) = (arg("--tinyasr-model"), arg("--vad")) {
        let mut m = tinyasr::Models::load_file(&model, &vad).unwrap();
        m.set_threads(threads as usize);
        let mut s = tinyasr::Session::new(&m, &language, tinyasr::Options::default()).unwrap();
        samples.extend(std::iter::repeat_n(0.0, SAMPLE_RATE as usize));
        let mut first: HashMap<(String, i64), (f64, f64)> = HashMap::new();
        let mut committed: Vec<String> = Vec::new();
        let (mut max_push, started) = (0.0f64, Instant::now());
        let mut note = |at: f64, ev: &tinyasr::Event, committed: &mut Vec<String>| match ev {
            tinyasr::Event::Commit(w) => committed.extend(w.iter().map(|w| w.text.clone())),
            tinyasr::Event::Replace(w) => *committed = w.iter().map(|w| w.text.clone()).collect(),
            tinyasr::Event::Partial { open, tail } => {
                for w in open.iter().chain(tail) {
                    let key = (w.text.to_lowercase(), (w.start * 2.0).round() as i64);
                    first.entry(key).or_insert((at, f64::from(w.end)));
                }
            }
            tinyasr::Event::Eou { .. } => {}
        };
        for (i, chunk) in samples.chunks(SAMPLE_RATE as usize / 10).enumerate() {
            let at = ((i + 1) * chunk.len().min(1600)) as f64 / f64::from(SAMPLE_RATE);
            let t = Instant::now();
            let evs = s.push(chunk);
            max_push = max_push.max(t.elapsed().as_secs_f64());
            for e in &evs {
                note(at, e, &mut committed);
            }
        }
        for e in &s.finish() {
            note(audio_secs, e, &mut committed);
        }
        let wall = started.elapsed().as_secs_f64();
        let mut delays: Vec<f64> = first
            .values()
            .map(|(at, end)| (at - end).max(0.0))
            .collect();
        tiny = serde_json::json!({
            "score": score(&committed.join(" ")),
            "delay_median_secs": percentile(&mut delays.clone(), 0.5),
            "delay_p90_secs": percentile(&mut delays, 0.9),
            "wall_secs": wall, "rtf": wall / audio_secs, "slowest_push_ms": max_push * 1000.0,
        });
    }
    println!(
        "{}",
        serde_json::json!({ "audio_secs": audio_secs, "language": language, "threads": threads,
                            "whisper_live_reader": whisper, "tinyasr": tiny })
    );
}
