//! A3 analysis helper (0.3.8, not shipped): runs the gate's own transcript path over the clips of
//! one gate set and prints, per clip, one JSON line with the lines of the transcript (before any
//! guard), the decoder's per-segment numbers and the level numbers of the audio, so that
//! candidate rules for the hallucination guard can be swept offline without decoding again.
//!
//! ```text
//! cargo run --release -p cm-ai --example a3_features -- --sets <dir> --set <name> --model <ggml> --model-id <id>
//!     [--only <clip id substring>]
//! ```

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use cm_ai::audio::{decode_16k_mono, is_digital_silence};
use cm_ai::guard;
use cm_ai::pieces::transcribe_pieces;
use cm_ai::pipeline::{Configured, Normalize, RepairTimes};
use cm_ai::transcribe::{Pcm16k, SegmentStat, Transcriber, Transcript};
use cm_ai::whisper::WhisperTranscriber;
use cm_core::{CmError, MediaTime, TICKS_PER_SECOND};
use serde_json::{json, Value};

fn option(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn secs(t: MediaTime) -> f64 {
    t.ticks() as f64 / TICKS_PER_SECOND as f64
}

/// Passes every call on and keeps the segment numbers of the answers (`careful` marks a re-read).
struct Capture<'a> {
    inner: &'a dyn Transcriber,
    segs: Mutex<Vec<(bool, SegmentStat)>>,
}

impl Transcriber for Capture<'_> {
    fn transcribe(
        &self,
        audio: Pcm16k<'_>,
        language: Option<&str>,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Transcript, CmError> {
        self.transcribe_prompted(audio, language, None, progress)
    }
    fn transcribe_prompted(
        &self,
        audio: Pcm16k<'_>,
        language: Option<&str>,
        prompt: Option<&str>,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Transcript, CmError> {
        let t = self
            .inner
            .transcribe_prompted(audio, language, prompt, progress)?;
        self.segs
            .lock()
            .unwrap()
            .extend(t.segments.iter().cloned().map(|s| (false, s)));
        Ok(t)
    }
    fn transcribe_careful(
        &self,
        audio: Pcm16k<'_>,
        language: Option<&str>,
        prompt: Option<&str>,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Transcript, CmError> {
        let t = self
            .inner
            .transcribe_careful(audio, language, prompt, progress)?;
        self.segs
            .lock()
            .unwrap()
            .extend(t.segments.iter().cloned().map(|s| (true, s)));
        Ok(t)
    }
}

const FRAME: usize = 320;

fn db_frames(samples: &[f32]) -> (Vec<f32>, Vec<bool>) {
    let chunks = samples.as_chunks::<FRAME>().0;
    let db = chunks
        .iter()
        .map(|c| 10.0 * (c.iter().map(|s| s * s).sum::<f32>() / FRAME as f32 + 1e-12).log10())
        .collect();
    let silent = chunks.iter().map(|c| is_digital_silence(&c[..])).collect();
    (db, silent)
}

fn pct(sorted: &[f32], p: f64) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    sorted[((sorted.len() as f64 * p) as usize).min(sorted.len() - 1)]
}

fn run(clip: &Value, dir: &Path, whisper: &WhisperTranscriber) -> Value {
    let language = clip["language"].as_str().unwrap();
    let samples = decode_16k_mono(&dir.join(clip["wav"].as_str().unwrap())).unwrap();
    let configured = Configured {
        inner: whisper,
        vad: None,
        gate: None,
        normalize: Some(Normalize::default()),
    };
    let cap = Capture {
        inner: &configured,
        segs: Mutex::new(Vec::new()),
    };
    let repaired = RepairTimes { inner: &cap };
    let began = std::time::Instant::now();
    let (tr, _) = transcribe_pieces(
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
    let took = began.elapsed().as_secs_f64();
    let (db, silent) = db_frames(&samples);
    let mut live: Vec<f32> = db
        .iter()
        .zip(&silent)
        .filter(|(_, s)| !**s)
        .map(|(d, _)| *d)
        .collect();
    live.sort_by(f32::total_cmp);
    let floor = pct(&live, 0.1);
    let reference = guard::Reference::new(&samples);
    let lines: Vec<Value> = guard::lines(&tr.words)
        .into_iter()
        .map(|r| {
            let w = &tr.words[r];
            let (a, b) = (secs(w[0].start), secs(w[w.len() - 1].end));
            let (fa, fb) = (
                ((a * 50.0) as usize).min(db.len()),
                ((b * 50.0) as usize).max((a * 50.0) as usize + 1).min(db.len()),
            );
            let mut seg: Vec<f32> = db[fa..fb].to_vec();
            seg.sort_by(f32::total_cmp);
            let nsil = silent[fa..fb].iter().filter(|s| **s).count();
            let over10 = db[fa..fb]
                .iter()
                .zip(&silent[fa..fb])
                .filter(|(d, s)| !**s && **d - floor >= 10.0)
                .count();
            let n = (fb - fa).max(1) as f64;
            json!({
                "a": a, "b": b,
                "words": w.iter().map(|x| json!([secs(x.start), secs(x.end), x.confidence,
                    x.text.chars().any(char::is_alphanumeric)])).collect::<Vec<_>>(),
                "p80": pct(&seg, 0.8), "p50": pct(&seg, 0.5), "p20": pct(&seg, 0.2),
                "silent_frac": nsil as f64 / n, "over10": over10 as f64 / n,
                "old_unsupported": reference.as_ref().map(|r| guard::is_unsupported(w, MediaTime::ZERO, r)),
                "old_doubtful": reference.as_ref().map(|r| guard::is_doubtful(w, MediaTime::ZERO, r)),
            })
        })
        .collect();
    let segs: Vec<Value> = cap
        .segs
        .lock()
        .unwrap()
        .iter()
        .map(|(c, s)| json!([secs(s.start), secs(s.end), s.no_speech, s.avg_logprob, c]))
        .collect();
    json!({
        "clip": clip["id"], "set": clip["set"], "language": language, "split": clip["split"],
        "kind": clip["kind"], "audio_secs": samples.len() as f64 / 16000.0, "decode_secs": took,
        "speech_spans": clip.get("speech_spans"),
        "floor": floor, "p90": pct(&live, 0.9), "p50": pct(&live, 0.5),
        "silent_frames": silent.iter().filter(|s| **s).count() as f64 / silent.len().max(1) as f64,
        "reference": reference.is_some(),
        "lang_out": tr.language,
        "lines": lines, "segments": segs,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(option(&args, "--sets").expect("--sets"));
    let set = option(&args, "--set").expect("--set");
    let model = PathBuf::from(option(&args, "--model").expect("--model"));
    let id = option(&args, "--model-id").expect("--model-id");
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    let whisper = WhisperTranscriber::load(&model, &id, true).unwrap();
    for clip in manifest["clips"].as_array().unwrap() {
        if clip["set"] != set.as_str() {
            continue;
        }
        if let Some(only) = option(&args, "--only") {
            if !clip["id"].as_str().unwrap().contains(&only) {
                continue;
            }
        }
        println!("{}", run(clip, &dir, &whisper));
    }
}
