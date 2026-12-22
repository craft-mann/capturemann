//! ASK-1: the background index of Ask your recordings through the daemon, with the scripted
//! hash embedder (no model, no helper process).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use cm_ai::transcribe::{Transcript, Word};
use cm_core::{Actor, MediaTime, TrackInfo, TrackKind, TrackStats};
use cm_daemon::ask_ops::AskOptions;
use cm_daemon::testing::{FakeAi, FakeAsk};
use cm_daemon::Daemon;
use common::{builder, desktop};
use serde_json::{json, Map};
use time::macros::datetime;

fn recording(tmp: &std::path::Path, title: &str) -> (String, std::path::PathBuf) {
    use cm_library::rec::{RecBundle, SessionInfo};
    let now = datetime!(2026-12-20 10:00:00 UTC);
    let session = SessionInfo {
        clock_origin_ns: 1,
        timebase: "uptime_raw_ns".into(),
        displays: vec![],
        devices: json!({}),
        app_version: "0.0.1".into(),
        extra: Map::new(),
    };
    let rec = RecBundle::create(tmp, title, now, json!({}), &session).unwrap();
    std::fs::write(rec.dir().join("mic.wav"), b"audio").unwrap();
    let tracks = vec![TrackInfo {
        kind: TrackKind::Mic,
        file: "mic.wav".into(),
        start: MediaTime::ZERO,
        end: MediaTime::from_secs(90),
        details: json!({}),
        stats: TrackStats::default(),
    }];
    let dir = rec.dir().to_path_buf();
    let m = rec.finalize(&tracks, now).unwrap();
    (m.id, dir)
}

fn write_transcript(dir: &std::path::Path, text: &str) {
    let words: Vec<Word> = text
        .split_whitespace()
        .enumerate()
        .map(|(i, w)| Word {
            text: w.into(),
            start: MediaTime::from_secs_f64(i as f64 * 0.5).unwrap(),
            end: MediaTime::from_secs_f64(i as f64 * 0.5 + 0.4).unwrap(),
            confidence: 0.9,
        })
        .collect();
    let t = Transcript {
        version: 1,
        language: "en".into(),
        model: "small".into(),
        words,
        note: None,
        sounds: vec![],
        segments: vec![],
        dropped: vec![],
    };
    std::fs::write(dir.join("transcript.json"), serde_json::to_vec(&t).unwrap()).unwrap();
}

struct Rig {
    daemon: Daemon,
    ask: FakeAsk,
    root: std::path::PathBuf,
    _tmp: tempfile::TempDir,
}

async fn rig(installed: bool) -> Rig {
    let (b, tmp) = builder(desktop());
    let ask = FakeAsk::new(installed);
    let services = cm_daemon::AiServices {
        ask: Arc::new(ask.clone()),
        ..FakeAi::new().services()
    };
    let daemon = b.ai(services).build();
    let (_id, dir) = recording(tmp.path(), "Pricing call");
    write_transcript(
        &dir,
        "we agreed to raise the price of the pro plan next month",
    );
    daemon
        .execute_method(Actor::User, 0, "rescan_library", &json!({}))
        .await
        .unwrap();
    daemon
        .start_ask_indexer_with(AskOptions {
            debounce: Duration::from_millis(20),
        })
        .unwrap();
    Rig {
        daemon,
        ask,
        root: tmp.path().to_path_buf(),
        _tmp: tmp,
    }
}

async fn settle(r: &Rig, done: impl Fn(&cm_daemon::ask_ops::AskStatus) -> bool) {
    for _ in 0..200 {
        r.daemon.wake_ask_indexer();
        tokio::time::sleep(Duration::from_millis(25)).await;
        if done(&r.daemon.ask_status()) {
            return;
        }
    }
    panic!("status never settled: {:?}", r.daemon.ask_status());
}

fn chunk_count(r: &Rig) -> usize {
    cm_library::Library::open(&r.root)
        .unwrap()
        .ask_chunks(None)
        .unwrap()
        .len()
}

async fn set(r: &Rig, on: bool) {
    r.daemon
        .execute_method(
            Actor::User,
            0,
            "set_settings",
            &json!({ "values": { "ai.ask_library": on } }),
        )
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn off_means_no_chunks_then_on_indexes_and_reports_n_of_m() {
    let r = rig(true).await;
    // AC1, off: nothing is made.
    settle(&r, |s| s.reason.as_deref() == Some("ask_library_off")).await;
    assert_eq!(chunk_count(&r), 0);
    assert!(!r.daemon.ask_status().enabled);
    // AC1, on: every transcript has chunks and the status shows "indexed n of m".
    set(&r, true).await;
    settle(&r, |s| s.enabled && !s.building && s.indexed == 1).await;
    let s = r.daemon.ask_status();
    assert_eq!((s.indexed, s.total), (1, 1));
    assert_eq!(chunk_count(&r), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_model_is_named_and_nothing_is_built() {
    let r = rig(false).await;
    set(&r, true).await;
    settle(&r, |s| s.reason.as_deref() == Some("no_embedding_model")).await;
    assert!(r.daemon.ask_status().enabled);
    assert!(!r.daemon.ask_status().model_installed);
    assert_eq!(chunk_count(&r), 0);
    // The model arrives: the index builds on the next pass.
    r.ask.set_installed(true);
    settle(&r, |s| s.indexed == 1 && !s.building).await;
    assert_eq!(chunk_count(&r), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_capture_drops_its_chunks() {
    let r = rig(true).await;
    set(&r, true).await;
    settle(&r, |s| s.indexed == 1 && !s.building).await;
    let id = cm_library::Library::open(&r.root)
        .unwrap()
        .list(&Default::default())
        .unwrap()[0]
        .id
        .clone();
    cm_library::Library::open(&r.root)
        .unwrap()
        .remove(&id)
        .unwrap();
    assert_eq!(chunk_count(&r), 0);
}
