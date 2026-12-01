//! A1 (0.3.8) measurement: the app's own path for a long recording, on a bundle made from one WAV:
//! `transcribe_recording` and `diarize_recording` (what the daemon's two jobs call), alone or at
//! the same time as the app starts them, with the process's memory sampled. Not shipped; never
//! downloads anything. The same file builds against the 0.3.7 code and the windowed code, so the
//! two numbers are comparable.
//!
//! ```text
//! cargo run --release -p cm-ai --example a1_long_audio -- <audio.wav (16 kHz mono 16-bit)> \
//!     --work <dir> [--tasks transcribe,speakers] [--concurrent] [--model <ggml file> --model-id <id>] \
//!     [--sherpa <dir with the two speaker .onnx files>] [--language en] [--people N] [--label x]
//! ```
//!
//! Writes `<work>/transcript.json` and `<work>/diarization.json` (read by `measure wer` and
//! `measure der`) and prints one JSON line: wall seconds per task, words, speakers, the peak
//! resident memory of the process (`getrusage`) and the largest sample of `ps` (every 5 s).
//! `--cancel-after <secs>` stops the tasks that long after they start and reports the memory 5 s
//! later (does memory fall at once?).

#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cm_ai::model::{Catalog, ModelStore};
use cm_ai::recording::{transcribe_recording, write_transcript, TranscribeOptions};
use cm_ai::speaker_engine::SherpaDiarizer;
use cm_ai::speakers::{diarize_recording, write_diarization, DiarizeHints, DiarizeOptions};
use cm_ai::whisper::WhisperTranscriber;
use serde_json::json;

fn option(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn speaker_store(dir: &Path, models: &Path) -> ModelStore {
    let store = ModelStore::with_catalog(dir, Catalog::builtin());
    std::fs::create_dir_all(store.models_dir()).unwrap();
    for (id, name) in [
        (
            cm_ai::speaker_engine::SEGMENTATION_ID,
            "pyannote-segmentation-3-0.onnx",
        ),
        (
            cm_ai::speaker_engine::EMBEDDING_ID,
            "campplus-sv-zh-en-16k-advanced.onnx",
        ),
    ] {
        let file = &store.catalog().get(id).unwrap().file;
        let from = models.join(name).canonicalize().unwrap();
        let to = store.models_dir().join(file);
        let _ = std::fs::remove_file(&to);
        #[cfg(unix)]
        std::os::unix::fs::symlink(from, to).unwrap();
        #[cfg(not(unix))]
        std::fs::copy(from, to).unwrap();
    }
    store
}

fn rss_mb() -> f64 {
    let pid = std::process::id().to_string();
    if let Ok(out) = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
    {
        return String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0)
            / 1024.0;
    }
    // Windows: `tasklist` prints the working set as "123,456 K".
    let Ok(out) = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
    else {
        return 0.0;
    };
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let field = text.split("\",\"").nth(4).unwrap_or("");
    let digits: String = field.chars().filter(char::is_ascii_digit).collect();
    digits.parse::<f64>().unwrap_or(0.0) / 1024.0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let audio = PathBuf::from(args.first().expect("audio file"));
    let work = PathBuf::from(option(&args, "--work").expect("--work <dir>"));
    let tasks = option(&args, "--tasks").unwrap_or_else(|| "transcribe,speakers".into());
    let concurrent = args.iter().any(|a| a == "--concurrent");
    let label = option(&args, "--label").unwrap_or_else(|| "run".into());
    let cancel_after = option(&args, "--cancel-after").and_then(|s| s.parse::<u64>().ok());

    // The bundle: a manifest and the file as the microphone track.
    std::fs::create_dir_all(&work).unwrap();
    let mic = work.join("mic.wav");
    let _ = std::fs::remove_file(&mic);
    #[cfg(unix)]
    std::os::unix::fs::symlink(audio.canonicalize().unwrap(), &mic).unwrap();
    #[cfg(not(unix))]
    std::fs::copy(&audio, &mic).unwrap();
    std::fs::write(
        work.join("manifest.json"),
        json!({
            "schema": 1, "id": "rec_a1", "title": "a1", "created": "2026-11-26T10:00:00Z",
            "tick_rate": 120000,
            "tracks": {"mic": {"file": "mic.wav", "start": 0}},
            "edits": [], "revisions": [], "gaps": [],
        })
        .to_string(),
    )
    .unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let peak_ps = Arc::new(AtomicU64::new(0));
    let started = Instant::now();
    let sampler = {
        let (stop, peak) = (stop.clone(), peak_ps.clone());
        let log = work.join("rss.log");
        std::thread::spawn(move || {
            let mut text = String::new();
            let mut n = 0u32;
            while !stop.load(Ordering::SeqCst) {
                let r = rss_mb();
                peak.fetch_max(r as u64, Ordering::SeqCst);
                if n.is_multiple_of(6) {
                    text.push_str(&format!("{:.0} {r:.0}\n", started.elapsed().as_secs_f64()));
                    let _ = std::fs::write(&log, &text);
                }
                n += 1;
                std::thread::sleep(Duration::from_secs(5));
            }
        })
    };
    let cancel = Arc::new(AtomicBool::new(false));
    if let Some(s) = cancel_after {
        let c = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(s));
            c.store(true, Ordering::SeqCst);
        });
    }

    let do_t = tasks.contains("transcribe");
    let do_s = tasks.contains("speakers");
    let language = option(&args, "--language");
    let model_path = option(&args, "--model");
    let model_id = option(&args, "--model-id").unwrap_or_else(|| "model".into());
    let sherpa = option(&args, "--sherpa");
    let people = option(&args, "--people").and_then(|s| s.parse::<u32>().ok());

    let t_task = do_t.then(|| {
        let (work, cancel, language, model_path, model_id) = (
            work.clone(),
            cancel.clone(),
            language.clone(),
            model_path.clone().expect("--model"),
            model_id.clone(),
        );
        move || {
            let began = Instant::now();
            let whisper = WhisperTranscriber::load(Path::new(&model_path), &model_id, true).unwrap();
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
            let engine: &dyn cm_ai::transcribe::Transcriber = if settings.repair_word_times {
                &repaired
            } else {
                &configured
            };
            let opts = TranscribeOptions {
                language: language.as_deref(),
                model_id: Some(&model_id),
                original_audio: true,
                drop_unsupported_lines: settings.drop_unsupported_lines,
                ..Default::default()
            };
            let mut last = -1.0f32;
            let r = transcribe_recording(&work, engine, &opts, &mut |p| {
                if p - last >= 0.05 {
                    last = p;
                    eprintln!("[transcribe] {:.0}% rss {:.0} MB", p * 100.0, rss_mb());
                }
                !cancel.load(Ordering::SeqCst)
            });
            let secs = began.elapsed().as_secs_f64();
            match r {
                Ok(t) => {
                    write_transcript(&work, &t).unwrap();
                    json!({"ok": true, "secs": secs, "words": t.words.len(), "language": t.language})
                }
                Err(e) => json!({"ok": false, "secs": secs, "error": e.to_string(),
                                 "cancelled": cm_ai::transcribe::is_cancelled(&e)}),
            }
        }
    });
    let s_task = do_s.then(|| {
        let (work, cancel) = (work.clone(), cancel.clone());
        let sherpa = sherpa.clone().expect("--sherpa");
        move || {
            let began = Instant::now();
            let store = speaker_store(&work.join("speaker-models"), Path::new(&sherpa));
            let d = SherpaDiarizer::new(store);
            let opts = DiarizeOptions {
                hints: DiarizeHints {
                    num_speakers: people,
                    ..Default::default()
                },
                headset: false,
                display_name: "Me",
                created: "2026-11-26T10:00:00Z",
            };
            let mut last = -1.0f32;
            let r = diarize_recording(&work, &d, &opts, &mut |p| {
                if p - last >= 0.05 {
                    last = p;
                    eprintln!("[speakers] {:.0}% rss {:.0} MB", p * 100.0, rss_mb());
                }
                !cancel.load(Ordering::SeqCst)
            });
            let secs = began.elapsed().as_secs_f64();
            match r {
                Ok(done) => {
                    write_diarization(&work, &done.file).unwrap();
                    json!({"ok": true, "secs": secs, "speakers": done.speakers.len(),
                           "segments": done.file.segments.len()})
                }
                Err(e) => json!({"ok": false, "secs": secs, "error": e.to_string(),
                                 "cancelled": cm_ai::transcribe::is_cancelled(&e)}),
            }
        }
    });

    let (rt, rs) = match (t_task, s_task) {
        (Some(t), Some(s)) if concurrent => {
            let th = std::thread::spawn(t);
            let sh = std::thread::spawn(s);
            (Some(th.join().unwrap()), Some(sh.join().unwrap()))
        }
        (t, s) => (t.map(|f| f()), s.map(|f| f())),
    };
    let after_task_mb = rss_mb();
    if cancel_after.is_some() {
        std::thread::sleep(Duration::from_secs(6));
    }
    let after_wait_mb = rss_mb();
    stop.store(true, Ordering::SeqCst);
    let _ = sampler.join();
    println!(
        "{}",
        json!({
            "label": label, "wall_secs": started.elapsed().as_secs_f64(),
            "transcribe": rt, "speakers": rs, "concurrent": concurrent,
            "peak_rss_getrusage_mb": cm_platform::memory::peak_rss_bytes().map(|b| b as f64 / 1e6),
            "peak_rss_ps_sampled_mb": peak_ps.load(Ordering::SeqCst),
            "rss_after_tasks_mb": after_task_mb, "rss_6s_later_mb": after_wait_mb,
        })
    );
}
