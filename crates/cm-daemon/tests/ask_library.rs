//! ASK-2 and ASK-3 through the daemon: `ask_library` with the scripted hash embedder and a
//! scripted text model (no model, no helper process).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use cm_ai::text_model::{JsonReply, JsonRequest, TextModel, TextModelError};
use cm_ai::transcribe::{Transcript, Word};
use cm_core::{Actor, ErrorCode, MediaTime, TrackInfo, TrackKind, TrackStats};
use cm_daemon::ask_ops::AskOptions;
use cm_daemon::testing::{FakeAi, FakeAsk, FakeTextModels};
use cm_daemon::{Daemon, DaemonError};
use common::{builder, desktop};
use serde_json::{json, Map, Value};
use time::macros::datetime;

struct Says {
    reply: Mutex<String>,
    calls: Mutex<usize>,
}

impl TextModel for Says {
    fn complete_json(&self, _: &JsonRequest) -> Result<JsonReply, TextModelError> {
        *self.calls.lock().unwrap() += 1;
        Ok(JsonReply {
            value: json!({ "answer": *self.reply.lock().unwrap() }),
            attempts: 1,
        })
    }
}

fn recording(tmp: &std::path::Path, title: &str, text: &str) -> String {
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
    let t = Transcript {
        version: 1,
        language: "en".into(),
        model: "small".into(),
        words: text
            .split_whitespace()
            .enumerate()
            .map(|(i, w)| Word {
                text: w.into(),
                start: MediaTime::from_secs_f64(60.0 + i as f64 * 0.5).unwrap(),
                end: MediaTime::from_secs_f64(60.0 + i as f64 * 0.5 + 0.4).unwrap(),
                confidence: 0.9,
            })
            .collect(),
        note: None,
        sounds: vec![],
        segments: vec![],
        dropped: vec![],
    };
    std::fs::write(dir.join("transcript.json"), serde_json::to_vec(&t).unwrap()).unwrap();
    m.id
}

struct Rig {
    daemon: Daemon,
    model: Arc<Says>,
    id: String,
    ask: FakeAsk,
    _tmp: tempfile::TempDir,
}

const PRICING: &str = "we agreed to raise the price of the pro plan by ten percent next month";

async fn rig(installed: bool) -> Rig {
    let (b, tmp) = builder(desktop());
    let ask = FakeAsk::new(installed);
    let services = cm_daemon::AiServices {
        ask: Arc::new(ask.clone()),
        text_models: Arc::new(FakeTextModels::new().with_installed(&["qwen3.5-4b"])),
        ..FakeAi::new().services()
    };
    let daemon = b.ai(services).build();
    let id = recording(tmp.path(), "Pricing call", PRICING);
    recording(
        tmp.path(),
        "Office move",
        "the office move is planned for january and the desks arrive on monday",
    );
    daemon
        .execute_method(Actor::User, 0, "rescan_library", &json!({}))
        .await
        .unwrap();
    let model = Arc::new(Says {
        reply: Mutex::new(String::new()),
        calls: Mutex::new(0),
    });
    daemon.set_text_model_override(Some(model.clone()));
    daemon
        .start_ask_indexer_with(AskOptions {
            debounce: Duration::from_millis(20),
        })
        .unwrap();
    Rig {
        daemon,
        model,
        id,
        ask,
        _tmp: tmp,
    }
}

async fn call(r: &Rig, method: &str, p: Value) -> Result<Value, DaemonError> {
    r.daemon.execute_method(Actor::User, 0, method, &p).await
}

async fn enable(r: &Rig) {
    call(
        r,
        "set_settings",
        json!({ "values": { "ai.ask_library": true, "ai.text.provider": "embedded",
                            "ai.text.model": "qwen3.5-4b" } }),
    )
    .await
    .unwrap();
}

async fn indexed(r: &Rig) {
    for _ in 0..200 {
        r.daemon.wake_ask_indexer();
        tokio::time::sleep(Duration::from_millis(25)).await;
        let s = r.daemon.ask_status();
        if s.indexed == 2 && !s.building {
            return;
        }
    }
    panic!("not indexed: {:?}", r.daemon.ask_status());
}

fn reason(e: &DaemonError) -> String {
    match e {
        DaemonError::WithData { data, .. } => data["reason"].as_str().unwrap_or("").to_owned(),
        _ => String::new(),
    }
}

fn code(e: &DaemonError) -> ErrorCode {
    match e {
        DaemonError::Cm(c) => c.code(),
        DaemonError::WithData { error, .. } => error.code(),
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_missing_piece_is_named() {
    let r = rig(true).await;
    let q = json!({ "question": "what did we decide about pricing" });
    let e = call(&r, "ask_library", q.clone()).await.unwrap_err();
    assert_eq!(reason(&e), "ask_library_off");
    // On, but no text model chosen.
    call(
        &r,
        "set_settings",
        json!({ "values": { "ai.ask_library": true } }),
    )
    .await
    .unwrap();
    let e = call(&r, "ask_library", q.clone()).await.unwrap_err();
    assert_eq!(reason(&e), "no_text_model");
    // A text model, but no search model.
    enable(&r).await;
    r.ask.set_installed(false);
    let e = call(&r, "ask_library", q).await.unwrap_err();
    assert_eq!(reason(&e), "no_embedding_model");
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    // Bad input.
    let e = call(&r, "ask_library", json!({ "question": "  " }))
        .await
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    let e = call(
        &r,
        "ask_library",
        json!({ "question": "x", "kinds": ["pdf"] }),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_cites_the_recording_and_the_moment() {
    // AC3
    let r = rig(true).await;
    enable(&r).await;
    indexed(&r).await;
    *r.model.reply.lock().unwrap() =
        "They agreed to raise the price of the pro plan by ten percent [1].".into();
    let a = call(
        &r,
        "ask_library",
        json!({ "question": "what did we decide about the pro plan pricing" }),
    )
    .await
    .unwrap();
    assert_eq!(a["found"], true);
    assert_eq!(a["dropped"], 0);
    let c = &a["citations"][0];
    assert_eq!(c["capture_id"], r.id.as_str());
    assert_eq!(c["title"], "Pricing call");
    assert_eq!(c["start_ms"], 60_000);
    assert!(PRICING.contains(c["quote"].as_str().unwrap().trim()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_nothing_answers_is_not_found() {
    // AC4
    let r = rig(true).await;
    enable(&r).await;
    indexed(&r).await;
    *r.model.reply.lock().unwrap() = "Berlin [1].".into();
    let a = call(
        &r,
        "ask_library",
        json!({ "question": "quarterly revenue forecast for submarines" }),
    )
    .await
    .unwrap();
    assert_eq!(a["found"], false);
    assert_eq!(a["answer"], "Not found in your recordings");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_statement_the_chunk_does_not_support_is_dropped_and_counted() {
    // AC5
    let r = rig(true).await;
    enable(&r).await;
    indexed(&r).await;
    *r.model.reply.lock().unwrap() =
        "The company will open a new office in Berlin next spring [1].".into();
    let a = call(
        &r,
        "ask_library",
        json!({ "question": "what did we decide about the pro plan pricing" }),
    )
    .await
    .unwrap();
    assert_eq!(a["found"], false);
    assert_eq!(a["dropped"], 1);
    assert_eq!(a["nearest"][0]["title"], "Pricing call");
}

#[tokio::test(flavor = "multi_thread")]
async fn filters_narrow_the_search_and_the_status_reports_progress() {
    let r = rig(true).await;
    enable(&r).await;
    indexed(&r).await;
    *r.model.reply.lock().unwrap() = "They agreed to raise the price [1].".into();
    // Audio only: both fixtures are screen+mic recordings, so nothing is searched.
    let a = call(
        &r,
        "ask_library",
        json!({ "question": "what did we decide about the pro plan pricing", "kinds": ["audio"] }),
    )
    .await
    .unwrap();
    assert_eq!(a["found"], false);
    // After the recordings' date: nothing either.
    let a = call(
        &r,
        "ask_library",
        json!({ "question": "what did we decide about the pro plan pricing",
                "since": "2027-01-01" }),
    )
    .await
    .unwrap();
    assert_eq!(a["found"], false);
    let s = call(&r, "get_ask_status", json!({})).await.unwrap();
    assert_eq!(s["status"]["indexed"], 2);
    assert_eq!(s["status"]["total"], 2);
    assert_eq!(s["status"]["enabled"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_about_one_recording_reads_only_that_recording() {
    // ASK-4 (the editor's Ask tab): `capture_ids` limits the search.
    let r = rig(true).await;
    enable(&r).await;
    indexed(&r).await;
    *r.model.reply.lock().unwrap() = "They agreed to raise the price [1].".into();
    let q = "what did we decide about the pro plan pricing";
    let a = call(
        &r,
        "ask_library",
        json!({ "question": q, "capture_ids": [r.id.clone()] }),
    )
    .await
    .unwrap();
    assert_eq!(a["found"], true);
    assert!(a["citations"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["capture_id"] == r.id.as_str()));
    // The other recording alone does not hold the answer.
    let all = call(&r, "list_library", json!({})).await.unwrap();
    let other = all["captures"]
        .as_array()
        .or_else(|| all["items"].as_array())
        .and_then(|l| l.iter().find(|c| c["id"] != r.id.as_str()))
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .expect("a second recording");
    let a = call(
        &r,
        "ask_library",
        json!({ "question": q, "capture_ids": [other] }),
    )
    .await
    .unwrap();
    assert_eq!(a["found"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recording_without_a_transcript_is_a_named_problem() {
    let r = rig(true).await;
    enable(&r).await;
    indexed(&r).await;
    let e = call(
        &r,
        "ask_library",
        json!({ "question": "anything at all", "capture_ids": ["no-such-recording"] }),
    )
    .await
    .unwrap_err();
    assert_eq!(reason(&e), "no_transcript");
    let e = call(
        &r,
        "ask_library",
        json!({ "question": "x", "capture_ids": "abc" }),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_search_model_downloads_as_a_job_and_can_be_removed() {
    let (b, tmp) = builder(desktop());
    let queue = cm_daemon::library_job_queue(tmp.path()).unwrap();
    let ask = FakeAsk::new(false);
    let services = cm_daemon::AiServices {
        ask: Arc::new(ask.clone()),
        ..FakeAi::new().services()
    };
    let confirmer = Arc::new(cm_daemon::testing::FixedConfirmer::new(
        cm_daemon::Decision::Approve,
    ));
    let daemon = b.jobs(queue).confirmer(confirmer).ai(services).build();
    daemon.register_ai_handlers().unwrap();
    daemon.start_jobs().unwrap();
    let go = |m: &'static str| {
        let d = daemon.clone();
        async move { d.execute_method(Actor::User, 0, m, &json!({})).await }
    };
    let started = go("download_ask_model").await.unwrap();
    let job = started["job_id"].as_str().unwrap().to_owned();
    for _ in 0..200 {
        let j = daemon
            .execute_method(Actor::User, 0, "get_job", &json!({ "job_id": job }))
            .await
            .unwrap();
        if j["state"] == "done" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(ask.installed_now());
    // Already there: a second download is refused; removal works once.
    let again = go("download_ask_model").await;
    assert!(again.is_err(), "{again:?}");
    assert_eq!(go("remove_ask_model").await.unwrap()["removed"], true);
    assert!(!ask.installed_now());
    assert!(go("remove_ask_model").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_asked_right_after_an_edit_waits_for_the_index() {
    // 0.4.2 F2: a change just made (the event of an edited transcript) is pending until the index
    // has followed; the question waits for it instead of answering from the old words, and the
    // wait does not need the quiet period to run out.
    let r = rig(true).await;
    enable(&r).await;
    indexed(&r).await;
    *r.model.reply.lock().unwrap() = "They agreed to raise the price [1].".into();
    let mut events = r.daemon.event_bus().subscribe();
    r.daemon.event_bus().publish(
        "transcript.normalized",
        json!({ "capture_id": r.id.clone() }),
    );
    // Give the indexer task a moment to see the event, as a person's next click would.
    tokio::time::sleep(Duration::from_millis(5)).await;
    let a = call(
        &r,
        "ask_library",
        json!({ "question": "what did we decide about the pro plan pricing" }),
    )
    .await
    .unwrap();
    assert_eq!(a["found"], true);
    let mut passes = 0;
    while let Ok(ev) = events.try_recv() {
        if ev.name == "ask.index_updated" {
            passes += 1;
        }
    }
    assert_eq!(
        passes, 1,
        "the answer came after the index pass that followed the edit"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_search_helper_is_stopped_before_the_answer_is_written() {
    // 0.4.2 F2: the two helpers do not hold their memory together.
    let r = rig(true).await;
    enable(&r).await;
    indexed(&r).await;
    *r.model.reply.lock().unwrap() = "They agreed to raise the price [1].".into();
    let before = r.ask.releases_now();
    call(
        &r,
        "ask_library",
        json!({ "question": "what did we decide about the pro plan pricing" }),
    )
    .await
    .unwrap();
    assert_eq!(r.ask.releases_now(), before + 1);
}
