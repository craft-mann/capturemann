//! A1 (windowed audio) through the real FFmpeg path: a 15 minute recording in a bundle is
//! transcribed by `transcribe_recording` and given to `diarize_recording` without being decoded
//! whole. Needs FFmpeg to make the audio (SKIPPED without it).

#![allow(clippy::unwrap_used)]

use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cm_ai::recording::{transcribe_recording, TranscribeOptions};
use cm_ai::speakers::{diarize_recording, DiarizeHints, DiarizeOptions, ScriptedDiarizer};
use cm_ai::transcribe::{media_secs, Pcm16k, Transcriber, Transcript, Word, TRANSCRIPT_VERSION};
use cm_core::CmError;

const RATE: usize = 16_000;

/// One word per whole second of the file, named after that second; remembers the longest audio it
/// was handed in one call.
struct EverySecond {
    longest: AtomicUsize,
}

impl Transcriber for EverySecond {
    fn transcribe(
        &self,
        audio: Pcm16k<'_>,
        _language: Option<&str>,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Transcript, CmError> {
        self.longest
            .fetch_max(audio.samples.len(), Ordering::SeqCst);
        assert!(progress(1.0));
        let (a, b) = (
            audio.start.as_secs_f64(),
            audio.start.as_secs_f64() + audio.samples.len() as f64 / RATE as f64,
        );
        let words = ((a.ceil() as u64)..)
            .take_while(|s| (*s as f64) < b)
            .map(|s| Word {
                text: format!("t{s}"),
                start: media_secs(s as f64),
                end: media_secs(s as f64 + 0.5),
                confidence: 0.9,
            })
            .collect();
        Ok(Transcript {
            version: TRANSCRIPT_VERSION,
            language: "en".into(),
            model: "scripted".into(),
            words,
            note: None,
            sounds: Vec::new(),
            segments: Vec::new(),
            dropped: Vec::new(),
        })
    }
}

#[test]
fn a_fifteen_minute_bundle_is_read_by_piece_and_every_second_is_kept_once() {
    let Ok(tools) = cm_media::tools::locate() else {
        println!("SKIPPED: FFmpeg not found");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    // A tone with a short quiet stretch about every 41 s, at 48 kHz stereo as a master would be.
    let ok = Command::new(&tools.ffmpeg)
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg("sine=frequency=300:duration=900:sample_rate=48000")
        .args(["-af", "volume='if(lt(mod(t,41.3),0.4),0.001,1)':eval=frame"])
        .args(["-ac", "2", "-y"])
        .arg(dir.path().join("mic.wav"))
        .status()
        .unwrap()
        .success();
    assert!(ok, "FFmpeg could not make the tone");
    std::fs::write(
        dir.path().join("manifest.json"),
        serde_json::json!({
            "schema": 1, "id": "rec_a1", "title": "a1", "created": "2026-11-26T10:00:00Z",
            "tick_rate": 120000,
            "tracks": {"mic": {"file": "mic.wav", "start": 0}},
            "edits": [], "revisions": [], "gaps": [],
        })
        .to_string(),
    )
    .unwrap();

    let engine = EverySecond {
        longest: AtomicUsize::new(0),
    };
    let t = transcribe_recording(
        dir.path(),
        &engine,
        &TranscribeOptions {
            model_id: Some("scripted"),
            ..Default::default()
        },
        &mut |_| true,
    )
    .unwrap();
    // 900 s, one word per second, each once and in order: the pieces meet without a loss or a repeat.
    let n = t.words.len();
    assert!((899..=900).contains(&n), "{n} words");
    for (i, w) in t.words.iter().enumerate() {
        assert_eq!(w.text, format!("t{i}"), "word {i}");
    }
    // A piece is at most one and a half of 300 s: never the 900 s of the file.
    assert!(
        engine.longest.load(Ordering::SeqCst) <= 450 * RATE + RATE,
        "{} s in one call",
        engine.longest.load(Ordering::SeqCst) / RATE
    );

    // The speaker job reads the same bundle by window and returns what the diarizer says.
    let d = ScriptedDiarizer::from_secs(&[(1.0, 100.0, 0, 0.5), (100.0, 880.0, 1, 0.5)]);
    let done = diarize_recording(
        dir.path(),
        &d,
        &DiarizeOptions {
            hints: DiarizeHints::default(),
            headset: false,
            display_name: "Me",
            created: "2026-11-26T10:00:00Z",
        },
        &mut |_| true,
    )
    .unwrap();
    assert_eq!(done.speakers.len(), 2);
    assert_eq!(done.file.segments.len(), 2);
}
