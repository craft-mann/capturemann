//! The local-AI actions through the daemon (M5, AI-1, AI-3, AI-4) with a scripted engine
//! ([`FakeAi`]): the no-model error, model downloads as jobs (progress, cancel), the Confirm gate,
//! transcripts, undoable captions, caption files and suggestions. No Whisper and no network.

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use cm_core::{Actor, ErrorCode, MediaTime, TrackInfo, TrackKind, TrackStats};
use cm_daemon::testing::{FakeAi, FixedConfirmer};
use cm_daemon::{Daemon, DaemonError, Decision, Event};
use common::{builder, desktop};
use serde_json::{json, Map, Value};
use time::macros::datetime;
use tokio::sync::broadcast::Receiver;

fn agent(n: &str) -> Actor {
    Actor::agent(n).unwrap()
}

fn code(e: &DaemonError) -> ErrorCode {
    match e {
        DaemonError::Cm(c) => c.code(),
        DaemonError::WithData { error, .. } => error.code(),
        DaemonError::NotImplemented(_) => ErrorCode::NotImplemented,
        DaemonError::Declined { .. } => ErrorCode::UserDeclined,
        other => panic!("unexpected {other:?}"),
    }
}

fn reason(e: &DaemonError) -> String {
    match e {
        DaemonError::WithData { data, .. } => data["reason"].as_str().unwrap_or("").to_owned(),
        DaemonError::Declined { reason, .. } => (*reason).to_owned(),
        _ => String::new(),
    }
}

struct Rig {
    daemon: Daemon,
    ai: FakeAi,
    /// A finished 60 s recording with a mic track.
    id: String,
    dir: std::path::PathBuf,
    confirmer: Arc<FixedConfirmer>,
    tmp: tempfile::TempDir,
}

fn recording(tmp: &std::path::Path, title: &str, mic: bool) -> (String, std::path::PathBuf) {
    use cm_library::rec::{RecBundle, SessionInfo};
    let now = datetime!(2026-10-22 10:00:00 UTC);
    let session = SessionInfo {
        clock_origin_ns: 1,
        timebase: "uptime_raw_ns".into(),
        displays: vec![],
        devices: json!({}),
        app_version: "0.0.1".into(),
        extra: Map::new(),
    };
    let rec = RecBundle::create(tmp, title, now, json!({}), &session).unwrap();
    std::fs::write(rec.dir().join("screen.mp4"), b"master bytes").unwrap();
    let mut tracks = vec![TrackInfo {
        kind: TrackKind::Screen,
        file: "screen.mp4".into(),
        start: MediaTime::ZERO,
        end: MediaTime::from_secs(60),
        details: json!({}),
        stats: TrackStats::default(),
    }];
    if mic {
        std::fs::write(rec.dir().join("mic.wav"), b"audio").unwrap();
        tracks.push(TrackInfo {
            kind: TrackKind::Mic,
            file: "mic.wav".into(),
            start: MediaTime::ZERO,
            end: MediaTime::from_secs(60),
            details: json!({}),
            stats: TrackStats::default(),
        });
    }
    let dir = rec.dir().to_path_buf();
    let m = rec.finalize(&tracks, now).unwrap();
    (m.id, dir)
}

async fn rig(ai: FakeAi, decision: Decision) -> Rig {
    let (b, tmp) = builder(desktop());
    let queue = cm_daemon::library_job_queue(tmp.path()).unwrap();
    let confirmer = Arc::new(FixedConfirmer::new(decision));
    let daemon = b
        .jobs(queue)
        .confirmer(confirmer.clone())
        .ai(ai.services())
        .build();
    daemon.register_ai_handlers().unwrap();
    daemon.start_jobs().unwrap();
    let (id, dir) = recording(tmp.path(), "Lesson", true);
    daemon
        .execute_method(Actor::User, 0, "rescan_library", &json!({}))
        .await
        .unwrap();
    Rig {
        daemon,
        ai,
        id,
        dir,
        confirmer,
        tmp,
    }
}

async fn call(r: &Rig, who: Actor, method: &str, mut p: Value) -> Result<Value, DaemonError> {
    let on_a_capture = matches!(
        method,
        "transcribe"
            | "get_transcript"
            | "get_captions"
            | "set_captions"
            | "replace_in_captions"
            | "fix_transcript_words"
            | "cut_transcript_words"
            | "replace_in_transcript"
            | "set_caption_options"
            | "export_captions"
            | "suggest_zooms"
            | "suggest_cuts"
            | "cut_segments"
            | "undo"
            | "redo"
    );
    if on_a_capture && p.get("capture_id").is_none() {
        p["capture_id"] = json!(r.id);
    }
    r.daemon.execute_method(who, 0, method, &p).await
}

async fn user(r: &Rig, method: &str, p: Value) -> Result<Value, DaemonError> {
    call(r, Actor::User, method, p).await
}

async fn until<T>(mut f: impl AsyncFnMut() -> Option<T>) -> T {
    for _ in 0..500 {
        if let Some(v) = f().await {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out");
}

async fn job_done(r: &Rig, job_id: &str) -> Value {
    until(async || {
        let j = user(r, "get_job", json!({"job_id": job_id})).await.unwrap();
        matches!(j["state"].as_str(), Some("done" | "failed" | "cancelled")).then_some(j)
    })
    .await
}

fn drain(rx: &mut Receiver<Event>) -> Vec<Event> {
    let mut v = vec![];
    while let Ok(e) = rx.try_recv() {
        v.push(e);
    }
    v
}

fn manifest(dir: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap()
}

/// AI-1: without an installed model `transcribe` fails with `invalid_input` and
/// `data.reason = "no_model"`, points to the AI page, and nothing is queued or downloaded.
#[tokio::test]
async fn ai_1_transcribe_without_a_model_says_no_model_and_downloads_nothing() {
    let r = rig(FakeAi::new(), Decision::Approve).await;
    let e = user(&r, "transcribe", json!({})).await.unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    assert_eq!(reason(&e), "no_model");
    let msg = e.to_string();
    assert!(
        msg.contains("AI page") && msg.contains("capturemann ai models"),
        "{msg}"
    );
    let jobs = user(&r, "list_jobs", json!({})).await.unwrap();
    assert!(jobs["jobs"].as_array().unwrap().is_empty());
    assert!(
        r.ai.downloads_started().is_empty(),
        "nothing is downloaded silently"
    );
    // A model that is named but missing is a different, specific error.
    let r2 = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let e = user(&r2, "transcribe", json!({"model": "medium"}))
        .await
        .unwrap_err();
    assert_eq!(reason(&e), "model_not_installed");
}

/// AI-1: `transcribe` is a job; the transcript lands in the bundle and `get_transcript` returns
/// it with the generated caption lines; `transcript.ready` is published.
#[tokio::test]
async fn ai_1_transcribe_job_writes_transcript_json_and_publishes_ready() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let mut rx = r.daemon.subscribe();
    let started = user(&r, "transcribe", json!({"language": "auto"}))
        .await
        .unwrap();
    assert_eq!(started["model"], "small");
    let job = job_done(&r, started["job_id"].as_str().unwrap()).await;
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(job["result"]["words"], 6);
    assert!(r.dir.join("transcript.json").is_file());
    let calls = r.ai.transcribe_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].model.as_str(), calls[0].language.clone()),
        ("small", None)
    );
    assert_eq!(calls[0].bundle_dir, r.dir);
    assert!(drain(&mut rx).iter().any(|e| e.name == "transcript.ready"
        && e.data["capture_id"] == json!(r.id)
        && e.data["words"] == 6));
    let t = user(&r, "get_transcript", json!({})).await.unwrap();
    assert_eq!(t["transcript"]["language"], "en");
    assert_eq!(t["transcript"]["words"].as_array().unwrap().len(), 6);
    assert_eq!(t["captions_source"], "generated");
    assert_eq!(t["captions"].as_array().unwrap().len(), 2);
    // No transcript yet on another recording: not_found, with the way forward.
    let (other, _) = recording(r.tmp.path(), "Other", true);
    r.daemon
        .execute_method(Actor::User, 0, "rescan_library", &json!({}))
        .await
        .unwrap();
    let e = user(&r, "get_transcript", json!({"capture_id": other}))
        .await
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::NotFound);
    assert!(e.to_string().contains("transcribe"));
}

/// 0.3.1 section 4 (TRN-PROGRESS): a transcription is a `transcribe` job whose `job.progress`
/// events carry the fraction and the stage ("Transcribing 40%"), so the app (a recording's page, the
/// audio page, the library card), the CLI and MCP all report the same percent and stage; `list_jobs`
/// and `get_job` carry them too, so a window opened later reads the running job's state.
#[tokio::test]
async fn trn_progress_a_transcription_reports_percent_and_stage_on_the_bus_and_in_the_job() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let mut rx = r.daemon.subscribe();
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    let id = started["job_id"].as_str().unwrap().to_owned();
    let job = job_done(&r, &id).await;
    assert_eq!(job["state"], "done", "{job}");
    let progress: Vec<Event> = drain(&mut rx)
        .into_iter()
        .filter(|e| e.name == "job.progress" && e.data["job_id"] == json!(id))
        .collect();
    assert!(!progress.is_empty(), "the job reports progress on the bus");
    for e in &progress {
        let p = e.data["progress"].as_f64().unwrap();
        assert!((0.0..=1.0).contains(&p), "{e:?}");
        let message = e.data["message"].as_str().unwrap_or_default();
        assert!(
            message.starts_with("Transcribing ") || message.starts_with("Checking the transcript "),
            "the stage is in the message: {message}"
        );
        assert!(message.ends_with('%'), "{message}");
    }
    // `get_job` and `list_jobs` carry the same fields (the CLI prints them as they are).
    let got = user(&r, "get_job", json!({"job_id": id})).await.unwrap();
    assert_eq!(got["progress"], json!(1.0), "{got}");
    assert!(
        got["message"].as_str().is_some_and(|m| m.contains('%')),
        "{got}"
    );
    let list = user(&r, "list_jobs", json!({"type": "transcribe"}))
        .await
        .unwrap();
    assert_eq!(list["jobs"][0]["inputs"]["capture_id"], json!(r.id));
    assert!(list["jobs"][0].get("progress").is_some() && list["jobs"][0].get("message").is_some());
}

/// AI-1: a rename while the transcript is being made does not lose it. Found on Nov 8, 2026: the title of
/// a just-recorded meeting was edited while the model ran, the folder moved, and the finished job could not
/// read the old path (`cannot read .../manifest.json`). The job writes into the folder as it is at the end.
#[tokio::test]
async fn ai_1_a_rename_during_the_transcription_does_not_lose_the_transcript() {
    let r = rig(
        FakeAi::new().with_small_installed().slow_downloads(4, 200),
        Decision::Approve,
    )
    .await;
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    tokio::time::sleep(Duration::from_millis(250)).await;
    let renamed = user(
        &r,
        "rename_capture",
        json!({"capture_id": r.id, "title": "Renamed while the model ran"}),
    )
    .await
    .unwrap();
    let new_dir = std::path::PathBuf::from(renamed["path"].as_str().unwrap());
    assert_ne!(new_dir, r.dir, "the folder moved");
    let job = job_done(&r, started["job_id"].as_str().unwrap()).await;
    assert_eq!(job["state"], "done", "{job}");
    assert!(
        new_dir.join("transcript.json").is_file(),
        "the transcript is in the renamed folder"
    );
    assert!(!r.dir.exists(), "nothing was written into the old folder");
}

/// AI-1: the recording's FIRST transcript switches the preview captions on and leaves the export
/// default off, without an extra revision; `get_transcript` reports the switches.
#[tokio::test]
async fn ai_1_first_transcript_shows_captions_but_does_not_burn_them_in() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let revs_before = manifest(&r.dir)["revisions"].as_array().unwrap().len();
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, started["job_id"].as_str().unwrap()).await;
    assert_eq!(job["result"]["captions_shown"], true, "{job}");
    let c = &manifest(&r.dir)["captions"];
    assert_eq!(c["enabled"], true);
    assert_eq!(c["burn_in"], false, "the export default stays off");
    assert_eq!(
        manifest(&r.dir)["revisions"].as_array().unwrap().len(),
        revs_before,
        "no extra undo step"
    );
    let t = user(&r, "get_transcript", json!({})).await.unwrap();
    assert_eq!(
        t["caption_options"],
        json!({"enabled": true, "burn_in": false})
    );

    // The user turns captions off; a re-generated transcript leaves that alone.
    user(&r, "set_caption_options", json!({"enabled": false}))
        .await
        .unwrap();
    let again = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, again["job_id"].as_str().unwrap()).await;
    assert_eq!(job["result"]["captions_shown"], false);
    assert_eq!(manifest(&r.dir)["captions"]["enabled"], false);
}

/// A choice made before the first transcript (even "off", the value it already had) is kept.
#[tokio::test]
async fn ai_1_an_explicit_caption_choice_before_the_first_transcript_is_kept() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    user(&r, "set_caption_options", json!({"enabled": false}))
        .await
        .unwrap();
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, started["job_id"].as_str().unwrap()).await;
    assert_eq!(job["result"]["captions_shown"], false, "{job}");
    assert_eq!(manifest(&r.dir)["captions"]["enabled"], false);
}

/// A repeat with the same `request_id`, and an equal job already running, share one job.
#[tokio::test]
async fn ai_1_transcribe_is_idempotent_and_reuses_the_running_job() {
    let r = rig(
        FakeAi::new().with_small_installed().slow_downloads(60, 10),
        Decision::Approve,
    )
    .await;
    let p = json!({"request_id": "t1"});
    let a = user(&r, "transcribe", p.clone()).await.unwrap();
    let b = user(&r, "transcribe", p).await.unwrap();
    assert_eq!(a["job_id"], b["job_id"]);
    let c = user(&r, "transcribe", json!({})).await.unwrap();
    assert_eq!(c["job_id"], a["job_id"], "an equal job is reused");
    assert_eq!(c["reused"], true);
    // Cancel it so the test ends quickly.
    user(&r, "cancel_job", json!({"job_id": a["job_id"]}))
        .await
        .unwrap();
    assert_eq!(
        job_done(&r, a["job_id"].as_str().unwrap()).await["state"],
        "cancelled"
    );
}

/// Screenshots and recordings without a microphone or system track have nothing to transcribe.
#[tokio::test]
async fn ai_1_recordings_without_audio_and_screenshots_are_refused() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let (silent, _) = recording(r.tmp.path(), "Silent", false);
    r.daemon
        .execute_method(Actor::User, 0, "rescan_library", &json!({}))
        .await
        .unwrap();
    let e = user(&r, "transcribe", json!({"capture_id": silent}))
        .await
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    assert!(e.to_string().contains("no microphone"), "{e}");
    let shot = user(
        &r,
        "capture_screenshot",
        json!({"target": {"display_id": 1}}),
    )
    .await
    .unwrap();
    for m in [
        "transcribe",
        "get_transcript",
        "set_captions",
        "export_captions",
        "suggest_zooms",
    ] {
        let mut p = json!({"capture_id": shot["capture_id"]});
        if m == "set_captions" {
            p["lines"] = json!([]);
        }
        if m == "export_captions" {
            p["format"] = json!("srt");
        }
        let e = user(&r, m, p).await.unwrap_err();
        assert_eq!(code(&e), ErrorCode::InvalidInput, "{m}: {e}");
    }
}

/// AGT-2: `download_model` and `remove_model` are Confirm tier. The dialog says exactly what runs
/// (name, size, where it goes), a decline changes nothing, an approval does the job.
#[tokio::test]
async fn agt_2_download_and_remove_wait_for_the_user_and_show_the_plan() {
    let r = rig(FakeAi::new(), Decision::Decline).await;
    let e = call(
        &r,
        agent("claude"),
        "download_model",
        json!({"model": "small"}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::UserDeclined);
    assert!(r.ai.downloads_started().is_empty());
    let shown = r.confirmer.shown();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].tool, "download_model");
    // P3: the typed plan next to the English dialog text.
    assert_eq!(shown[0].kind, "download_model");
    assert_eq!(
        shown[0].params,
        json!({"model": "small", "name": "Small", "size_mb": 466, "destination": "/models"})
    );
    assert!(
        shown[0].summary.contains("Small") && shown[0].summary.contains("466 MB"),
        "{}",
        shown[0].summary
    );
    assert!(shown[0].summary.contains("internet"));
    assert_eq!(shown[0].details["destination"], "/models");
    assert_eq!(shown[0].details["size_mb"], 466);

    let ok = rig(FakeAi::new(), Decision::Approve).await;
    let started = call(
        &ok,
        agent("claude"),
        "download_model",
        json!({"model": "small"}),
    )
    .await
    .unwrap();
    assert_eq!(
        job_done(&ok, started["job_id"].as_str().unwrap()).await["state"],
        "done"
    );
    assert_eq!(ok.ai.installed(), vec!["small"]);
    // Removing asks too, and a decline keeps the file.
    let keep = rig(FakeAi::new().with_small_installed(), Decision::Decline).await;
    let e = call(
        &keep,
        agent("claude"),
        "remove_model",
        json!({"model": "small"}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::UserDeclined);
    assert_eq!(keep.ai.installed(), vec!["small"]);
    assert!(keep.confirmer.shown()[0]
        .summary
        .contains("Delete the speech model"));
    let gone = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    call(
        &gone,
        agent("claude"),
        "remove_model",
        json!({"model": "small"}),
    )
    .await
    .unwrap();
    assert!(gone.ai.installed().is_empty());
    // The user's own app skips the dialog (it asks itself).
    let own = rig(FakeAi::new(), Decision::Decline).await;
    let s = user(&own, "download_model", json!({"model": "base"}))
        .await
        .unwrap();
    assert_eq!(
        job_done(&own, s["job_id"].as_str().unwrap()).await["state"],
        "done"
    );
    assert!(own.confirmer.shown().is_empty());
}

/// Requests that cannot run are refused before any dialog: unknown model, already installed, not
/// installed.
#[tokio::test]
async fn agt_2_impossible_requests_fail_before_the_dialog() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let e = call(
        &r,
        agent("claude"),
        "download_model",
        json!({"model": "huge"}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    assert!(e.to_string().contains("base, small, medium"), "{e}");
    let e = call(
        &r,
        agent("claude"),
        "download_model",
        json!({"model": "small"}),
    )
    .await
    .unwrap_err();
    assert!(e.to_string().contains("already installed"));
    let e = call(
        &r,
        agent("claude"),
        "remove_model",
        json!({"model": "base"}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::NotFound);
    assert!(
        r.confirmer.shown().is_empty(),
        "no dialog for a request that cannot run"
    );
}

/// A daemon without an AI engine answers `not_implemented` and never opens a dialog for the
/// Confirm-tier actions.
#[tokio::test]
async fn a_daemon_without_an_engine_refuses_before_any_dialog() {
    let (b, tmp) = builder(desktop());
    let confirmer = Arc::new(FixedConfirmer::new(Decision::Approve));
    let queue = cm_daemon::library_job_queue(tmp.path()).unwrap();
    let d = b.jobs(queue).confirmer(confirmer.clone()).build();
    for (m, p) in [
        ("download_model", json!({"model": "small"})),
        ("remove_model", json!({"model": "small"})),
    ] {
        let e = d
            .execute_method(agent("claude"), 0, m, &p)
            .await
            .unwrap_err();
        assert_eq!(code(&e), ErrorCode::NotImplemented, "{m}");
    }
    assert!(confirmer.shown().is_empty());
    let e = d
        .execute_method(Actor::User, 0, "list_models", &json!({}))
        .await
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::NotImplemented);
    assert!(e.to_string().contains("not available in this build"));
    // The capability list marks them unavailable.
    let avail = |name: &str| {
        d.actions()
            .into_iter()
            .find(|(s, _)| s.name == name)
            .unwrap()
            .1
    };
    assert!(!avail("download_model"));
}

/// EXP-4 style: a download is a job with progress and `model.download.progress` events; cancel
/// stops it and nothing is installed; the same model is not downloaded twice at once.
#[tokio::test]
async fn model_download_reports_progress_and_can_be_cancelled() {
    let r = rig(FakeAi::new().slow_downloads(500, 10), Decision::Approve).await;
    let mut rx = r.daemon.subscribe();
    let a = user(&r, "download_model", json!({"model": "small"}))
        .await
        .unwrap();
    let b = user(&r, "download_model", json!({"model": "small"}))
        .await
        .unwrap();
    assert_eq!(a["job_id"], b["job_id"]);
    assert_eq!(b["reused"], true);
    let id = a["job_id"].as_str().unwrap().to_owned();
    until(async || {
        let j = user(&r, "get_job", json!({"job_id": id})).await.unwrap();
        (j["progress"].as_f64().unwrap_or(0.0) > 0.0).then_some(())
    })
    .await;
    // A model that is being downloaded cannot be removed.
    let e = user(&r, "remove_model", json!({"model": "small"}))
        .await
        .unwrap_err();
    assert_eq!(
        code(&e),
        ErrorCode::NotFound,
        "not installed yet: nothing to remove ({e})"
    );
    user(&r, "cancel_job", json!({"job_id": id})).await.unwrap();
    assert_eq!(job_done(&r, &id).await["state"], "cancelled");
    assert!(r.ai.installed().is_empty());
    let events = drain(&mut rx);
    assert!(events.iter().any(|e| e.name == "model.download.progress"
        && e.data["model"] == "small"
        && e.data["fraction"].as_f64().unwrap() > 0.0));
    assert!(!events.iter().any(|e| e.name == "model.changed"));
}

/// A finished download installs the model, makes it active when it is the first, and publishes
/// `model.changed`; `list_models` shows it.
#[tokio::test]
async fn model_download_installs_selects_and_lists() {
    let r = rig(FakeAi::new(), Decision::Approve).await;
    let mut rx = r.daemon.subscribe();
    let before = user(&r, "list_models", json!({})).await.unwrap();
    assert_eq!(before["models"].as_array().unwrap().len(), 3);
    assert!(before["models"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["installed"] == false));
    assert_eq!(before["dir"], "/models");
    let s = user(&r, "download_model", json!({"model": "base"}))
        .await
        .unwrap();
    assert_eq!(
        job_done(&r, s["job_id"].as_str().unwrap()).await["state"],
        "done"
    );
    let after = user(&r, "list_models", json!({})).await.unwrap();
    assert_eq!(after["active"], "base");
    assert!(drain(&mut rx)
        .iter()
        .any(|e| e.name == "model.changed" && e.data["change"] == "downloaded"));
    // Import and select.
    let file = cm_daemon::testing::fake_ai::some_file(r.tmp.path());
    user(&r, "import_model", json!({"model": "small", "path": file}))
        .await
        .unwrap();
    let e = user(
        &r,
        "import_model",
        json!({"model": "small", "path": "/nope/x.bin"}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    user(&r, "select_model", json!({"model": "small"}))
        .await
        .unwrap();
    assert_eq!(r.ai.active().as_deref(), Some("small"));
    let e = user(&r, "select_model", json!({"model": "medium"}))
        .await
        .unwrap_err();
    assert!(e.to_string().contains("not installed"));
}

/// A model that a queued or running transcription uses cannot be removed (`busy`).
#[tokio::test]
async fn removing_a_model_in_use_is_busy() {
    let r = rig(
        FakeAi::new().with_small_installed().slow_downloads(60, 10),
        Decision::Approve,
    )
    .await;
    let s = user(&r, "transcribe", json!({})).await.unwrap();
    let e = user(&r, "remove_model", json!({"model": "small"}))
        .await
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::Busy, "{e}");
    user(&r, "cancel_job", json!({"job_id": s["job_id"]}))
        .await
        .unwrap();
    job_done(&r, s["job_id"].as_str().unwrap()).await;
    user(&r, "remove_model", json!({"model": "small"}))
        .await
        .unwrap();
}

/// AI-1: edited caption lines are one revision tagged with the caller and one undo step; undo
/// restores the lines before, redo the edited ones; the master and the edit list are untouched.
#[tokio::test]
async fn ai_1_set_captions_is_one_revision_and_one_undo_step() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    // A transcript first: re-generating one later discards edited lines (see the regenerate test).
    let s = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, s["job_id"].as_str().unwrap()).await;
    let master = std::fs::read(r.dir.join("screen.mp4")).unwrap();
    // The first transcript switched the preview captions on; editing lines must not touch that.
    let enabled_before = manifest(&r.dir)["captions"]["enabled"].clone();
    assert_eq!(enabled_before, true);
    let lines = json!([
        {"start": 1.0, "end": 3.0, "text": "Hello and welcome"},
        {"start": "t:480000", "end": 6.5, "text": "to the demo"}]);
    let a = call(&r, agent("claude"), "set_captions", json!({"lines": lines}))
        .await
        .unwrap();
    assert_eq!(a["action"], "set_captions");
    assert_eq!(a["by"], "agent:claude");
    assert_eq!(a["lines"], 2);
    assert_eq!(a["can_undo"], true);
    let m = manifest(&r.dir);
    assert_eq!(m["captions"]["lines"].as_array().unwrap().len(), 2);
    assert_eq!(m["captions"]["lines"][1]["start"], 480_000);
    assert_eq!(
        m["captions"]["enabled"], enabled_before,
        "other caption fields stay"
    );
    assert_eq!(
        m["revisions"].as_array().unwrap().last().unwrap()["action"],
        "set_captions"
    );
    assert_eq!(std::fs::read(r.dir.join("screen.mp4")).unwrap(), master);

    // get_transcript says the lines were edited.
    let t = user(&r, "get_transcript", json!({})).await.unwrap();
    assert_eq!(t["captions_source"], "edited");
    assert_eq!(t["captions"][0]["text"], "Hello and welcome");

    // Undo / redo of the recording walk the caption step.
    let u = user(&r, "undo", json!({})).await.unwrap();
    assert_eq!(u["changed"], true);
    assert!(manifest(&r.dir)["captions"].get("lines").is_none());
    user(&r, "redo", json!({})).await.unwrap();
    assert_eq!(
        manifest(&r.dir)["captions"]["lines"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Bad lines are refused and change nothing.
    let e = call(
        &r,
        agent("claude"),
        "set_captions",
        json!({"lines": [{"start": 3, "end": 1, "text": "x"}]}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    assert_eq!(
        manifest(&r.dir)["captions"]["lines"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // An empty list clears them, still undoable.
    user(&r, "set_captions", json!({"lines": []}))
        .await
        .unwrap();
    assert!(manifest(&r.dir)["captions"].get("lines").is_none());
    user(&r, "undo", json!({})).await.unwrap();
    assert!(manifest(&r.dir)["captions"].get("lines").is_some());
    // Idempotent by request_id.
    let p = json!({"lines": lines, "request_id": "c1"});
    let one = user(&r, "set_captions", p.clone()).await.unwrap();
    let two = user(&r, "set_captions", p).await.unwrap();
    assert_eq!(one["revision"], two["revision"]);
}

/// AI-1: `export_captions` writes SRT or VTT into `exports/`, from the edited lines when there are
/// some, else from the transcript, and hands the edit list to the renderer.
#[tokio::test]
async fn ai_1_export_captions_writes_srt_and_vtt() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    // Nothing to export yet.
    let e = user(&r, "export_captions", json!({"format": "srt"}))
        .await
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::NotFound);
    let s = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, s["job_id"].as_str().unwrap()).await;
    let srt = user(&r, "export_captions", json!({"format": "srt"}))
        .await
        .unwrap();
    assert_eq!(srt["format"], "srt");
    assert_eq!(srt["lines"], 2);
    let path = std::path::PathBuf::from(srt["path"].as_str().unwrap());
    assert_eq!(path.parent().unwrap(), r.dir.join("exports"));
    assert_eq!(path.extension().unwrap(), "srt");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("1\n00:00:01,000 --> 00:00:02,300\nHello and welcome"),
        "{text}"
    );
    let vtt = user(&r, "export_captions", json!({"format": "vtt"}))
        .await
        .unwrap();
    let text = std::fs::read_to_string(vtt["path"].as_str().unwrap()).unwrap();
    assert!(
        text.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:02.300"),
        "{text}"
    );
    // Edited lines win over the generated ones.
    user(
        &r,
        "set_captions",
        json!({"lines": [{"start": 5, "end": 6, "text": "Only line"}]}),
    )
    .await
    .unwrap();
    let srt = user(&r, "export_captions", json!({"format": "srt"}))
        .await
        .unwrap();
    assert_eq!(srt["lines"], 1);
    assert!(std::fs::read_to_string(srt["path"].as_str().unwrap())
        .unwrap()
        .contains("Only line"));
    let calls = r.ai.render_calls();
    assert_eq!(calls.last().unwrap().1, 1);
    assert_eq!(calls.len(), 3);
}

/// AI-3 and AI-4: suggestions are listed, never applied; cut suggestions add filler words when
/// there is a transcript; each says how to apply it.
#[tokio::test]
async fn ai_3_and_4_suggestions_are_listed_and_not_applied() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let edits_before = manifest(&r.dir)["edits"].clone();
    let z = user(&r, "suggest_zooms", json!({})).await.unwrap();
    assert_eq!(z["count"], 1);
    assert_eq!(z["apply_with"], "set_zooms");
    assert_eq!(z["suggestions"][0]["start_s"], 10.0);
    assert_eq!(z["suggestions"][0]["reason"], "click");
    assert_eq!(z["suggestions"][0]["focus"], json!([0.4f32, 0.6f32]));
    let c = user(&r, "suggest_cuts", json!({})).await.unwrap();
    assert_eq!(c["count"], 1, "silence only without a transcript");
    assert_eq!(c["apply_with"], "cut_segments");
    let s = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, s["job_id"].as_str().unwrap()).await;
    let c = user(&r, "suggest_cuts", json!({})).await.unwrap();
    assert_eq!(c["count"], 2);
    assert_eq!(c["suggestions"][1]["kind"], "filler");
    assert_eq!(
        manifest(&r.dir)["edits"],
        edits_before,
        "nothing was applied"
    );
    // Accepting is the existing action, with the suggested times.
    let cut = &c["suggestions"][0];
    user(
        &r,
        "cut_segments",
        json!({"ranges": [[cut["start_s"], cut["end_s"]]]}),
    )
    .await
    .unwrap();
}

/// AGT-2: the AI settings are app-only keys: an agent cannot turn auto-transcribe on or off.
#[tokio::test]
async fn ai_settings_are_app_only_for_agents() {
    let r = rig(FakeAi::new(), Decision::Approve).await;
    let e = r
        .daemon
        .execute_method(
            agent("claude"),
            0,
            "set_settings",
            &json!({"values": {"ai.auto_transcribe": true}}),
        )
        .await
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::UserDeclined);
    assert_eq!(reason(&e), "app_only_setting");
    // The app itself can.
    r.daemon
        .execute_method(
            Actor::User,
            0,
            "set_settings",
            &json!({"values": {"ai.auto_transcribe": true}}),
        )
        .await
        .unwrap();
}

/// AI-1: the automatic transcription after a recording: on by the setting, only with an
/// installed model, only for a recording with audio, never touching the network.
#[tokio::test]
async fn ai_1_auto_transcribe_needs_the_setting_a_model_and_audio() {
    let stopped = |r: &Rig, id: &str, tracks: Value| {
        r.daemon.event_bus().publish(
            "recording.stopped",
            json!({"capture_id": id, "tracks": tracks, "reason": "stopped"}),
        );
    };
    let jobs = async |r: &Rig| {
        user(r, "list_jobs", json!({"type": "transcribe"}))
            .await
            .unwrap()["jobs"]
            .as_array()
            .unwrap()
            .len()
    };
    let settle = || tokio::time::sleep(Duration::from_millis(150));
    let on = json!({"values": {"ai.auto_transcribe": true}});

    // Setting on, no model installed: nothing happens and nothing is downloaded.
    let r = rig(FakeAi::new(), Decision::Approve).await;
    user(&r, "set_settings", on.clone()).await.unwrap();
    r.daemon.start_ai_auto_transcribe();
    tokio::task::yield_now().await;
    stopped(&r, &r.id, json!(["screen", "mic"]));
    settle().await;
    assert_eq!(jobs(&r).await, 0);
    assert!(r.ai.downloads_started().is_empty());

    // Setting on, model installed, audio: one job (a repeat event reuses it).
    let r = rig(
        FakeAi::new().with_small_installed().slow_downloads(60, 10),
        Decision::Approve,
    )
    .await;
    user(&r, "set_settings", on.clone()).await.unwrap();
    let mut rx = r.daemon.subscribe();
    r.daemon.start_ai_auto_transcribe();
    tokio::task::yield_now().await;
    stopped(&r, &r.id, json!(["screen", "mic"]));
    stopped(&r, &r.id, json!(["screen", "mic"]));
    until(async || (jobs(&r).await == 1).then_some(())).await;
    settle().await;
    assert_eq!(jobs(&r).await, 1);
    // The app is told, once, so the editor's tabs show the run (a long recording takes minutes).
    let mut started = Vec::new();
    while let Ok(e) = rx.try_recv() {
        if e.name == "transcript.started" {
            started.push(e);
        }
    }
    assert_eq!(started.len(), 1, "one event for the one job: {started:?}");
    assert_eq!(started[0].data["capture_id"], json!(r.id));
    assert_eq!(started[0].data["automatic"], json!(true));
    assert!(started[0].data["job_id"]
        .as_str()
        .is_some_and(|j| !j.is_empty()));

    // No audio track in the event: nothing.
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    user(&r, "set_settings", on).await.unwrap();
    r.daemon.start_ai_auto_transcribe();
    tokio::task::yield_now().await;
    stopped(&r, &r.id, json!(["screen"]));
    settle().await;
    assert_eq!(jobs(&r).await, 0);

    // The user turned it off: nothing, whatever the RAM.
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    user(
        &r,
        "set_settings",
        json!({"values": {"ai.auto_transcribe": false}}),
    )
    .await
    .unwrap();
    r.daemon.start_ai_auto_transcribe();
    tokio::task::yield_now().await;
    stopped(&r, &r.id, json!(["screen", "mic"]));
    settle().await;
    assert_eq!(jobs(&r).await, 0);
}

/// A failing transcription fails the job with the engine's reason and writes no transcript.
#[tokio::test]
async fn ai_1_a_failed_transcription_leaves_no_transcript() {
    let ai = FakeAi::new().with_small_installed();
    ai.fail_transcribe_with(cm_core::CmError::invalid_input("The audio is silent"));
    let r = rig(ai, Decision::Approve).await;
    let s = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, s["job_id"].as_str().unwrap()).await;
    assert_eq!(job["state"], "failed", "{job}");
    assert!(job["error"]["reason"].as_str().unwrap().contains("silent"));
    assert!(!r.dir.join("transcript.json").exists());
}

/// AI-1: `export_captions` with `txt` writes `<title>.txt`: one caption line per row, no times by
/// default, `[mm:ss]` prefixes with `timestamps`; edited lines win; `timestamps` only goes with
/// `txt`; with no transcript it is `not_found` like SRT.
#[tokio::test]
async fn ai_1_export_captions_txt_plain_and_with_timestamps() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let e = user(&r, "export_captions", json!({"format": "txt"}))
        .await
        .unwrap_err();
    assert_eq!(code(&e), ErrorCode::NotFound);
    let s = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, s["job_id"].as_str().unwrap()).await;

    let plain = user(&r, "export_captions", json!({"format": "txt"}))
        .await
        .unwrap();
    assert_eq!(plain["format"], "txt");
    let path = std::path::PathBuf::from(plain["path"].as_str().unwrap());
    assert_eq!(path.parent().unwrap(), r.dir.join("exports"));
    assert_eq!(path.file_name().unwrap(), "Lesson.txt");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("-->") && !text.contains('['), "{text}");
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(text.starts_with("Hello and welcome"), "{text}");
    assert!(text.ends_with('\n'));

    let timed = user(
        &r,
        "export_captions",
        json!({"format": "txt", "timestamps": true}),
    )
    .await
    .unwrap();
    let text = std::fs::read_to_string(timed["path"].as_str().unwrap()).unwrap();
    assert!(text.starts_with("[00:01] Hello and welcome"), "{text}");
    assert_eq!(text.lines().count(), 2, "{text}");

    // Edited lines win, exactly as for SRT.
    user(
        &r,
        "set_captions",
        json!({"lines": [{"start": 5, "end": 6, "text": "Only line"}]}),
    )
    .await
    .unwrap();
    let edited = user(&r, "export_captions", json!({"format": "txt"}))
        .await
        .unwrap();
    assert_eq!(edited["lines"], 1);
    assert_eq!(
        std::fs::read_to_string(edited["path"].as_str().unwrap()).unwrap(),
        "Only line\n"
    );

    // `timestamps` is for txt only; an unknown format names the choices.
    let e = user(
        &r,
        "export_captions",
        json!({"format": "srt", "timestamps": true}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    let e = user(&r, "export_captions", json!({"format": "docx"}))
        .await
        .unwrap_err();
    assert!(e.to_string().contains("txt"), "{e}");
}

/// Re-generating: a second `transcribe` replaces the transcript, and the caption lines the user
/// edited (they belong to the old transcript) are discarded as ONE undoable revision; undo brings
/// them back. `transcript.ready` says it replaced one and cleared the captions.
#[tokio::test]
async fn ai_1_regenerate_replaces_the_transcript_and_clears_edits_undoably() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let first = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, first["job_id"].as_str().unwrap()).await;
    assert_eq!(job["result"]["replaced"], false);
    assert_eq!(job["result"]["captions_cleared"], false);
    user(
        &r,
        "set_captions",
        json!({"lines": [{"start": 5, "end": 6, "text": "My edit"}]}),
    )
    .await
    .unwrap();
    assert_eq!(
        user(&r, "get_transcript", json!({})).await.unwrap()["captions_source"],
        "edited"
    );
    let made_before = user(&r, "get_transcript", json!({})).await.unwrap()["made_at"].clone();
    assert!(made_before.as_u64().is_some(), "made_at is Unix seconds");

    let mut rx = r.daemon.subscribe();
    let again = user(&r, "transcribe", json!({"language": "en"}))
        .await
        .unwrap();
    assert_ne!(
        first["job_id"], again["job_id"],
        "a finished job is not reused"
    );
    let job = job_done(&r, again["job_id"].as_str().unwrap()).await;
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(job["result"]["replaced"], true);
    assert_eq!(job["result"]["captions_cleared"], true);
    let events = drain(&mut rx);
    assert!(events.iter().any(|e| e.name == "transcript.ready"
        && e.data["replaced"] == true
        && e.data["captions_cleared"] == true));
    assert!(events
        .iter()
        .any(|e| e.name == "capture.revised" && e.data["action"] == "set_captions"));
    // The edited lines are gone, the generated ones are back.
    assert!(manifest(&r.dir)["captions"].get("lines").is_none());
    let t = user(&r, "get_transcript", json!({})).await.unwrap();
    assert_eq!(t["captions_source"], "generated");
    assert_eq!(r.ai.transcribe_calls().len(), 2);
    assert_eq!(r.ai.transcribe_calls()[1].language.as_deref(), Some("en"));
    // One undo step brings the edited lines back.
    user(&r, "undo", json!({})).await.unwrap();
    assert_eq!(
        manifest(&r.dir)["captions"]["lines"][0]["text"],
        "My edit",
        "undo restores the discarded edit"
    );
    // A recording without edited lines is not given a pointless revision.
    user(&r, "set_captions", json!({"lines": []}))
        .await
        .unwrap();
    let revs = manifest(&r.dir)["revisions"].as_array().unwrap().len();
    let third = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, third["job_id"].as_str().unwrap()).await;
    assert_eq!(job["result"]["captions_cleared"], false);
    assert_eq!(
        manifest(&r.dir)["revisions"].as_array().unwrap().len(),
        revs
    );
}

/// Re-generating can choose the model for the run; a failed re-generate leaves the previous
/// transcript, its caption edits and the file system exactly as they were (no temp files).
#[tokio::test]
async fn ai_1_a_failed_regenerate_keeps_the_previous_transcript_and_edits() {
    let ai = FakeAi::new().with_small_installed();
    let r = rig(ai, Decision::Approve).await;
    let first = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, first["job_id"].as_str().unwrap()).await;
    user(
        &r,
        "set_captions",
        json!({"lines": [{"start": 5, "end": 6, "text": "My edit"}]}),
    )
    .await
    .unwrap();
    let before = std::fs::read(r.dir.join("transcript.json")).unwrap();
    let manifest_before = manifest(&r.dir);

    r.ai.fail_transcribe_with(cm_core::CmError::invalid_input("The audio is silent"));
    let again = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, again["job_id"].as_str().unwrap()).await;
    assert_eq!(job["state"], "failed", "{job}");
    assert_eq!(
        std::fs::read(r.dir.join("transcript.json")).unwrap(),
        before
    );
    assert_eq!(
        manifest(&r.dir),
        manifest_before,
        "edits and history untouched"
    );
    let leftovers: Vec<String> = std::fs::read_dir(&r.dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("transcript") && n != "transcript.json")
        .collect();
    assert!(leftovers.is_empty(), "no temp files: {leftovers:?}");
}

/// A cancelled re-generate does the same: the previous transcript stays.
#[tokio::test]
async fn ai_1_a_cancelled_regenerate_keeps_the_previous_transcript() {
    let ai = FakeAi::new().with_small_installed();
    let r = rig(ai, Decision::Approve).await;
    let first = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, first["job_id"].as_str().unwrap()).await;
    let before = std::fs::read(r.dir.join("transcript.json")).unwrap();
    // The fake's runs become slow, so the second one can be cancelled part-way.
    r.ai.set_slow(500, 10);
    let again = user(&r, "transcribe", json!({})).await.unwrap();
    let id = again["job_id"].as_str().unwrap().to_owned();
    until(async || {
        let j = user(&r, "get_job", json!({"job_id": id})).await.unwrap();
        (j["progress"].as_f64().unwrap_or(0.0) > 0.0).then_some(())
    })
    .await;
    user(&r, "cancel_job", json!({"job_id": id})).await.unwrap();
    assert_eq!(job_done(&r, &id).await["state"], "cancelled");
    assert_eq!(
        std::fs::read(r.dir.join("transcript.json")).unwrap(),
        before
    );
}

/// Seen on Oct 28, 2026: a long transcription at 7x% started over from 0% when the user began a
/// recording (the queue holds jobs while one runs). The job saves a checkpoint as it goes and the
/// resumed run is handed it, so it goes on instead.
#[tokio::test]
async fn ai_1_a_held_transcription_goes_on_from_its_checkpoint() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_slow(80, 10);
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    let id = started["job_id"].as_str().unwrap().to_owned();
    until(async || {
        let j = user(&r, "get_job", json!({"job_id": id})).await.unwrap();
        (j["progress"].as_f64().unwrap_or(0.0) > 0.25).then_some(())
    })
    .await;
    // A recording starts: the job is held.
    assert!(r.daemon.hold_job_type(cm_jobs::JOB_TRANSCRIBE));
    until(async || {
        let j = user(&r, "get_job", json!({"job_id": id})).await.unwrap();
        (j["state"] == "paused").then_some(())
    })
    .await;
    // The recording ends: the job is released and finishes.
    assert!(r.daemon.resume_job_type(cm_jobs::JOB_TRANSCRIBE));
    let done = job_done(&r, &id).await;
    assert_eq!(done["state"], "done", "{done}");
    let calls = r.ai.transcribe_calls();
    assert_eq!(calls.len(), 2, "run, then run again after the hold");
    assert_eq!(calls[0].resume, None);
    let step = calls[1]
        .resume
        .as_ref()
        .and_then(|c| c["fake_step"].as_u64());
    assert!(
        step.is_some_and(|s| s >= 20),
        "resumed from {:?}",
        calls[1].resume
    );
}

/// The audio of a run: the original microphone by default (setting `ai.transcribe_raw_mic`, on
/// when nothing is stored), the noise-reduced copy when the request or the setting says so; an
/// equal run is reused, one on the other audio is not, and a wrong type is refused.
#[tokio::test]
async fn ai_1_the_original_microphone_is_the_default_audio_of_a_run() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_slow(60, 10); // slow enough that the runs overlap in the queue
    let a = user(&r, "transcribe", json!({})).await.unwrap();
    assert_eq!(a["original_audio"], json!(true));
    // The same request again is the same job; the noise-reduced copy is a different run.
    let same = user(&r, "transcribe", json!({})).await.unwrap();
    assert_eq!(same["reused"], json!(true));
    assert_eq!(same["job_id"], a["job_id"]);
    let other = user(&r, "transcribe", json!({"original_audio": false}))
        .await
        .unwrap();
    assert_eq!(other["original_audio"], json!(false));
    assert_eq!(other["reused"], json!(false));
    assert_ne!(other["job_id"], a["job_id"]);
    let again = user(&r, "transcribe", json!({"original_audio": false}))
        .await
        .unwrap();
    assert_eq!(again["job_id"], other["job_id"]);
    // Named true is the default run.
    let named = user(&r, "transcribe", json!({"original_audio": true}))
        .await
        .unwrap();
    assert_eq!(named["job_id"], a["job_id"]);
    assert!(user(&r, "transcribe", json!({"original_audio": "yes"}))
        .await
        .is_err());
    job_done(&r, a["job_id"].as_str().unwrap()).await;
    job_done(&r, other["job_id"].as_str().unwrap()).await;
    let calls = r.ai.transcribe_calls();
    let mut asked: Vec<bool> = calls.iter().map(|c| c.original_audio).collect();
    asked.sort();
    assert_eq!(asked, vec![false, true], "each run reached the engine once");
}

/// The setting is read when a transcription starts, and there is no migration: a library with no
/// stored `ai.transcribe_raw_mic` reads the original microphone; a stored `false` (the
/// noise-reduced copy, the choice before 0.3.1) is kept as it is and becomes the default of the
/// next run; a request that names its audio still wins over the setting.
#[tokio::test]
async fn ai_1_the_raw_microphone_setting_has_an_off_switch_and_no_migration() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    // No key stored (`get_settings` says the key is not set): the original microphone.
    assert!(
        user(
            &r,
            "get_settings",
            json!({"keys": ["ai.transcribe_raw_mic"]})
        )
        .await
        .is_err(),
        "a fresh library stores nothing for the key"
    );
    let a = user(&r, "transcribe", json!({})).await.unwrap();
    assert_eq!(a["original_audio"], json!(true));
    job_done(&r, a["job_id"].as_str().unwrap()).await;
    // A stored `false` is kept, so the noise-reduced copy is the default of the next run; a
    // transcript that was already made is not touched (the re-run is a new job, not a rewrite).
    user(
        &r,
        "set_settings",
        json!({"values": {"ai.transcribe_raw_mic": false}}),
    )
    .await
    .unwrap();
    let b = user(&r, "transcribe", json!({})).await.unwrap();
    assert_eq!(b["original_audio"], json!(false));
    assert_ne!(b["job_id"], a["job_id"]);
    job_done(&r, b["job_id"].as_str().unwrap()).await;
    let c = user(&r, "transcribe", json!({"original_audio": true}))
        .await
        .unwrap();
    assert_eq!(c["original_audio"], json!(true));
    job_done(&r, c["job_id"].as_str().unwrap()).await;
    // The store holds only what was written: `false` stays on disk, nothing else about it.
    let settings = user(
        &r,
        "get_settings",
        json!({"keys": ["ai.transcribe_raw_mic"]}),
    )
    .await
    .unwrap();
    assert_eq!(settings["settings"]["ai.transcribe_raw_mic"], json!(false));
}

fn word(text: &str, a: f64, b: f64, conf: f32) -> cm_ai::transcribe::Word {
    cm_ai::transcribe::Word {
        text: text.into(),
        start: MediaTime::from_secs_f64(a).unwrap(),
        end: MediaTime::from_secs_f64(b).unwrap(),
        confidence: conf,
    }
}

fn six_words(third: &str) -> Vec<cm_ai::transcribe::Word> {
    vec![
        word("Open", 1.0, 1.4, 0.9),
        word("Logo", 1.5, 1.7, 0.4),
        word(third, 1.8, 2.3, 0.9),
        word("then", 2.4, 2.5, 0.9),
        word("save", 2.6, 2.7, 0.9),
        word("it", 2.8, 3.4, 0.9),
    ]
}

/// AI-6a: the glossary is an app-only setting (agents can read it, not write it); the job passes
/// it to the transcriber (it primes Whisper) and replaces the heard-as spellings in the stored
/// words, with the multi-word variant merged into one word.
#[tokio::test]
async fn ai_6a_glossary_is_app_only_primes_the_run_and_fixes_the_words() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_words(six_words("Drive"));
    let g = json!([{"term": "Google Drive", "heard_as": ["logo drive"]}, {"term": "CaptureMann"}]);
    let e = r
        .daemon
        .execute_method(
            agent("claude"),
            0,
            "set_settings",
            &json!({"values": {"ai.glossary": g}}),
        )
        .await
        .unwrap_err();
    assert_eq!(reason(&e), "app_only_setting");
    r.daemon
        .execute_method(
            Actor::User,
            0,
            "set_settings",
            &json!({"values": {"ai.glossary": g}}),
        )
        .await
        .unwrap();
    // An agent can read it.
    let got = r
        .daemon
        .execute_method(agent("claude"), 0, "get_settings", &json!({}))
        .await
        .unwrap();
    assert_eq!(got["settings"]["ai.glossary"][0]["term"], "Google Drive");

    let t = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, t["job_id"].as_str().unwrap()).await;
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(job["result"]["glossary_replaced"], 1);
    let call = &r.ai.transcribe_calls()[0];
    assert_eq!(call.glossary.len(), 2);
    assert_eq!(call.glossary[1].term, "CaptureMann");
    let words = user(&r, "get_transcript", json!({})).await.unwrap()["transcript"]["words"].clone();
    let texts: Vec<&str> = words
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, vec!["Open", "Google Drive", "then", "save", "it"]);
    // Without a glossary nothing changes.
    r.daemon
        .execute_method(
            Actor::User,
            0,
            "set_settings",
            &json!({"values": {"ai.glossary": []}}),
        )
        .await
        .unwrap();
    let t = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, t["job_id"].as_str().unwrap()).await;
    assert_eq!(job["result"]["glossary_replaced"], 0);
    assert_eq!(
        user(&r, "get_transcript", json!({})).await.unwrap()["transcript"]["words"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
}

/// AI-1.AC13: the ignore list is an app-only setting (agents can read it, not write it), empty by
/// default; with a phrase set, a new transcription leaves out the lines that contain it (folded
/// text) and counts them; without one nothing changes.
#[tokio::test]
async fn ai_1_ac13_ignore_phrases_are_app_only_empty_by_default_and_drop_lines() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_words(vec![
        word("Open", 1.0, 1.4, 0.9),
        word("the", 1.5, 1.7, 0.9),
        word("file", 1.8, 2.3, 0.9),
        word("Hãy", 6.0, 6.3, 0.9),
        word("Subscribe", 6.4, 6.8, 0.9),
        word("cho", 6.9, 7.2, 0.9),
        word("kênh", 7.3, 7.6, 0.9),
        word("X", 7.7, 8.0, 0.9),
        word("then", 12.0, 12.3, 0.9),
        word("save", 12.4, 12.8, 0.9),
    ]);
    let phrases = json!(["subscribe CHO kenh"]);
    let e = r
        .daemon
        .execute_method(
            agent("claude"),
            0,
            "set_settings",
            &json!({"values": {"ai.ignore_phrases": phrases}}),
        )
        .await
        .unwrap_err();
    assert_eq!(reason(&e), "app_only_setting");
    // Empty by default: nothing is dropped.
    let t = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, t["job_id"].as_str().unwrap()).await;
    assert_eq!(job["result"]["lines_ignored"], 0);
    assert_eq!(job["result"]["words"], 10);
    r.daemon
        .execute_method(
            Actor::User,
            0,
            "set_settings",
            &json!({"values": {"ai.ignore_phrases": phrases}}),
        )
        .await
        .unwrap();
    let got = r
        .daemon
        .execute_method(agent("claude"), 0, "get_settings", &json!({}))
        .await
        .unwrap();
    assert_eq!(
        got["settings"]["ai.ignore_phrases"][0],
        "subscribe CHO kenh"
    );
    let t = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, t["job_id"].as_str().unwrap()).await;
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(job["result"]["lines_ignored"], 1);
    assert_eq!(job["result"]["words"], 5);
    let tr = user(&r, "get_transcript", json!({})).await.unwrap();
    let dropped = &tr["transcript"]["dropped"];
    assert_eq!(dropped[0]["reason"], "ignored");
    assert_eq!(dropped[0]["words"], 5);
}

/// AI-6a: a re-generate keeps the caption edits where the same words are heard again and counts
/// the ones it cannot place; one undo step brings back the previous captions.
#[tokio::test]
async fn ai_6a_regenerate_keeps_edits_on_the_same_words_and_counts_the_rest() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_words(six_words("Drive"));
    let first = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, first["job_id"].as_str().unwrap()).await;
    let lines = user(&r, "get_captions", json!({})).await.unwrap()["lines"].clone();
    assert_eq!(lines.as_array().unwrap().len(), 2);
    // Edit both lines.
    // (Times come back as ticks; `set_captions` takes seconds or "t:<ticks>".)
    let line = |i: usize, text: &str| {
        json!({"start": format!("t:{}", lines[i]["start"]), "end": format!("t:{}", lines[i]["end"]),
               "text": text})
    };
    let edited = json!([line(0, "Open Google Drive"), line(1, "Then save it!")]);
    user(&r, "set_captions", json!({"lines": edited}))
        .await
        .unwrap();
    // Heard again with line 2's words changed.
    r.ai.set_words(vec![
        word("Open", 1.0, 1.4, 0.9),
        word("Logo", 1.5, 1.7, 0.4),
        word("Drive", 1.8, 2.3, 0.9),
        word("then", 2.4, 2.5, 0.9),
        word("safe", 2.6, 2.7, 0.9),
        word("it", 2.8, 3.4, 0.9),
    ]);
    let revs = manifest(&r.dir)["revisions"].as_array().unwrap().len();
    let again = user(&r, "transcribe", json!({})).await.unwrap();
    let job = job_done(&r, again["job_id"].as_str().unwrap()).await;
    assert_eq!(job["result"]["reapplied"], 1);
    assert_eq!(job["result"]["dropped"], 1);
    assert_eq!(
        manifest(&r.dir)["revisions"].as_array().unwrap().len(),
        revs + 1,
        "one revision"
    );
    let now = user(&r, "get_captions", json!({})).await.unwrap();
    assert_eq!(now["source"], "edited");
    assert_eq!(now["lines"][0]["text"], "Open Google Drive");
    assert_eq!(now["lines"][1]["text"], "then safe it");
    // Undo brings the previous captions back in one step.
    user(&r, "undo", json!({})).await.unwrap();
    let back = user(&r, "get_captions", json!({})).await.unwrap();
    assert_eq!(back["lines"][1]["text"], "Then save it!");
}

/// AI-6a: `replace_in_captions` replaces across the lines (the generated ones before any edit),
/// counts replacements and lines, is one undo step, idempotent, Free for agents, leaves
/// `transcript.json` alone, and refuses a result that breaks the row rules.
#[tokio::test]
async fn ai_6a_replace_in_captions() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let e = user(
        &r,
        "replace_in_captions",
        json!({"replacements": [{"find": "a", "replace": "b"}]}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::NotFound);
    r.ai.set_words(six_words("Drive"));
    let t = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, t["job_id"].as_str().unwrap()).await;
    let transcript_before = std::fs::read(r.dir.join("transcript.json")).unwrap();

    let p = json!({"replacements": [
        {"find": "logo drive", "replace": "Google Drive"},
        {"find": "SAVE", "replace": "keep", "match_case": true},
        {"find": "it", "replace": "IT", "whole_word": true},
    ], "request_id": "rep1"});
    let out = call(&r, agent("claude"), "replace_in_captions", p.clone())
        .await
        .unwrap();
    // "Open Logo Drive" -> 1; "save" does not match case; "it" is a whole word once.
    assert_eq!(out["replacements"], 2, "{out}");
    assert_eq!(out["lines_touched"], 2);
    assert_eq!(out["by"], "agent:claude");
    let lines = user(&r, "get_captions", json!({})).await.unwrap();
    assert_eq!(lines["source"], "edited");
    assert_eq!(lines["lines"][0]["text"], "Open Google Drive");
    assert_eq!(lines["lines"][1]["text"], "then save IT");
    // Same request id: no second revision.
    let revs = manifest(&r.dir)["revisions"].as_array().unwrap().len();
    let again = call(&r, agent("claude"), "replace_in_captions", p)
        .await
        .unwrap();
    assert_eq!(again["revision"], out["revision"]);
    assert_eq!(
        manifest(&r.dir)["revisions"].as_array().unwrap().len(),
        revs
    );
    // One undo step.
    user(&r, "undo", json!({})).await.unwrap();
    let lines = user(&r, "get_captions", json!({})).await.unwrap();
    assert_eq!(lines["source"], "generated");
    // Nothing found: no revision.
    let none = user(
        &r,
        "replace_in_captions",
        json!({"replacements": [{"find": "zzz", "replace": "y"}]}),
    )
    .await
    .unwrap();
    assert_eq!(none["replacements"], 0);
    assert_eq!(none["changed"], false);
    // A result over two rows of 42 characters is refused and changes nothing.
    let long = "word ".repeat(30);
    let e = user(
        &r,
        "replace_in_captions",
        json!({"replacements": [{"find": "save", "replace": long}]}),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&e), ErrorCode::InvalidInput);
    assert_eq!(
        user(&r, "get_captions", json!({})).await.unwrap()["source"],
        "generated"
    );
    // Input checks.
    for bad in [
        json!({"replacements": []}),
        json!({"replacements": [{"find": "", "replace": "x"}]}),
        json!({"replacements": [{"find": "a"}]}),
        json!({"replacements": [{"find": "a", "replace": "b", "regex": true}]}),
    ] {
        let e = user(&r, "replace_in_captions", bad).await.unwrap_err();
        assert_eq!(code(&e), ErrorCode::InvalidInput);
    }
    assert_eq!(
        std::fs::read(r.dir.join("transcript.json")).unwrap(),
        transcript_before,
        "the original transcript is not modified"
    );
}

/// AU-7: `fix_transcript_words` changes one occurrence by its time or all of them, and
/// `replace_in_transcript` one match by its number or all; both count the matches, are one undo
/// step tagged with the caller, leave `transcript.json` alone and write nothing when nothing
/// matched.
#[tokio::test]
async fn au_7_fix_words_and_replace_in_transcript() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_words(six_words("Drive"));
    let t = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, t["job_id"].as_str().unwrap()).await;
    let transcript_before = std::fs::read(r.dir.join("transcript.json")).unwrap();
    let lines = user(&r, "get_captions", json!({})).await.unwrap();
    assert_eq!(lines["lines"][0]["text"], "Open Logo Drive");
    let revisions = |r: &Rig| manifest(&r.dir)["revisions"].as_array().unwrap().len();

    // One occurrence by its time: the "Logo" that starts at 1.5 s; the agent is tagged.
    let p = json!({"word": "logo", "replacement": "Google", "at": 1.5, "request_id": "fix1"});
    let one = call(&r, agent("claude"), "fix_transcript_words", p.clone())
        .await
        .unwrap();
    assert_eq!(one["matches"], 1);
    assert_eq!(one["replacements"], 1);
    assert_eq!(one["changed"], true);
    assert_eq!(one["by"], "agent:claude");
    let lines = user(&r, "get_captions", json!({})).await.unwrap();
    assert_eq!(lines["source"], "edited");
    assert_eq!(lines["lines"][0]["text"], "Open Google Drive");
    // The same request id changes nothing more.
    let revs = revisions(&r);
    let again = call(&r, agent("claude"), "fix_transcript_words", p)
        .await
        .unwrap();
    assert_eq!(again["revision"], one["revision"]);
    assert_eq!(revisions(&r), revs);
    // One undo step puts the word back.
    user(&r, "undo", json!({})).await.unwrap();
    let lines = user(&r, "get_captions", json!({})).await.unwrap();
    assert_eq!(lines["source"], "generated");

    // All occurrences of a word, whole word, any case.
    let all = user(
        &r,
        "fix_transcript_words",
        json!({"word": "LOGO", "replacement": "Google"}),
    )
    .await
    .unwrap();
    assert_eq!(all["replacements"], 1);
    assert_eq!(all["by"], "user");
    // Find and replace: the match number counts over all lines in reading order.
    let m = user(
        &r,
        "replace_in_transcript",
        json!({"find": "e", "replace": "E", "match_case": true, "occurrence": 2}),
    )
    .await
    .unwrap();
    assert_eq!(m["replacements"], 1, "{m}");
    assert!(m["matches"].as_u64().unwrap() >= 2);
    let every = user(
        &r,
        "replace_in_transcript",
        json!({"find": "E", "replace": "e", "match_case": true}),
    )
    .await
    .unwrap();
    assert_eq!(every["replacements"], every["matches"]);
    // Nothing found: no revision, no error. A time with no such word: the same.
    let revs = revisions(&r);
    let none = user(
        &r,
        "replace_in_transcript",
        json!({"find": "zzz", "replace": "y"}),
    )
    .await
    .unwrap();
    assert_eq!(none["changed"], false);
    assert_eq!(none["matches"], 0);
    let far = user(
        &r,
        "fix_transcript_words",
        json!({"word": "save", "replacement": "keep", "at": 90}),
    )
    .await
    .unwrap();
    assert_eq!(far["changed"], false);
    assert_eq!(revisions(&r), revs);
    // A result over two rows of 42 characters is not refused: the line is dealt out over lines that
    // keep the rules (same words, in order), one revision.
    let long = user(
        &r,
        "fix_transcript_words",
        json!({"word": "save", "replacement": "word ".repeat(30).trim_end()}),
    )
    .await
    .unwrap();
    assert_eq!(long["changed"], true);
    // AI-1: `lines_touched` counts the lines changed, not the pieces a split made of them.
    assert!(
        long["lines_touched"].as_u64().unwrap() >= 1
            && long["lines_touched"].as_u64() <= long["replacements"].as_u64(),
        "{long}"
    );
    assert_eq!(revisions(&r), revs + 1);
    let lines = user(&r, "get_captions", json!({})).await.unwrap();
    let rows_ok = |t: &str| {
        let rows: Vec<&str> = t.split('\n').collect();
        rows.len() <= 2 && rows.iter().all(|x| x.chars().count() <= 42)
    };
    let all = lines["lines"].as_array().unwrap();
    assert!(all.iter().all(|l| rows_ok(l["text"].as_str().unwrap())));
    let words = all
        .iter()
        .map(|l| l["text"].as_str().unwrap().replace('\n', " "))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        words.matches("word").count(),
        30 * long["replacements"].as_u64().unwrap() as usize
    );
    user(&r, "undo", json!({})).await.unwrap();
    let back = user(&r, "get_captions", json!({})).await.unwrap();
    assert!(!back["lines"].to_string().contains("word word"));
    // Input checks.
    for (m, bad) in [
        (
            "fix_transcript_words",
            json!({"word": "", "replacement": "x"}),
        ),
        ("fix_transcript_words", json!({"word": "a"})),
        (
            "replace_in_transcript",
            json!({"find": "a", "replace": "b", "occurrence": 0}),
        ),
        (
            "replace_in_transcript",
            json!({"find": "a", "replace": "b", "regex": true}),
        ),
    ] {
        let e = user(&r, m, bad).await.unwrap_err();
        assert_eq!(code(&e), ErrorCode::InvalidInput, "{m}");
    }
    assert_eq!(
        std::fs::read(r.dir.join("transcript.json")).unwrap(),
        transcript_before,
        "the original transcript is not modified"
    );
}

/// A recording whose language was not asked for is transcribed among the languages the user said
/// they speak (`ai.languages`); a language in the request wins.
#[tokio::test]
async fn transcribe_chooses_among_the_languages_the_user_speaks() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    user(
        &r,
        "set_settings",
        json!({"values": {"ai.languages": ["vi", "en"]}}),
    )
    .await
    .unwrap();
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, started["job_id"].as_str().unwrap()).await;
    let again = user(&r, "transcribe", json!({"language": "en"}))
        .await
        .unwrap();
    job_done(&r, again["job_id"].as_str().unwrap()).await;
    let calls = r.ai.transcribe_calls();
    assert_eq!(calls[0].language.as_deref(), Some("vi,en"));
    assert_eq!(calls[1].language.as_deref(), Some("en"));
}

/// `ai.background_priority` (default on) reaches the transcription job: the run is asked to stay
/// polite to the app's windows, and the setting turns that off.
#[tokio::test]
async fn the_background_priority_setting_reaches_the_transcription_job() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    let a = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, a["job_id"].as_str().unwrap()).await;
    user(
        &r,
        "set_settings",
        json!({"values": {"ai.background_priority": false}}),
    )
    .await
    .unwrap();
    // Another run (the noise-reduced copy is a different request).
    let b = user(&r, "transcribe", json!({"original_audio": false}))
        .await
        .unwrap();
    job_done(&r, b["job_id"].as_str().unwrap()).await;
    let asked: Vec<bool> =
        r.ai.transcribe_calls()
            .iter()
            .map(|c| c.background)
            .collect();
    assert_eq!(asked, vec![true, false]);
}

// ---- AI-1.AC6 to AC9: the partial transcript of a long run -------------------------------------

fn partial_path(r: &Rig) -> std::path::PathBuf {
    r.dir.join("transcript.partial.json")
}

/// Waits until `get_transcript` answers with a partial transcript covering more than `above`
/// seconds; returns the answer.
async fn partial_above(r: &Rig, above: f64) -> Value {
    until(async || {
        let v = user(r, "get_transcript", json!({})).await.ok()?;
        (v["partial"] == json!(true) && v["covered_secs"].as_f64().unwrap_or(0.0) > above)
            .then_some(v)
    })
    .await
}

/// AI-1.AC6, AC7, AC8, AC9: after each finished piece `transcript.partial.json` holds the words so
/// far (growing `covered_secs`), `transcript.partial` is published, `get_transcript` marks the
/// answer partial, the edit actions refuse with `busy`, and the final transcript removes the file.
#[tokio::test]
async fn ai_1_a_running_transcription_shows_its_first_part_and_cleans_up() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_piece_checkpoints(true);
    r.ai.set_slow(8, 150);
    let mut rx = r.daemon.subscribe();
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    let id = started["job_id"].as_str().unwrap().to_owned();
    let first = partial_above(&r, 0.0).await;
    let covered = first["covered_secs"].as_f64().unwrap();
    assert_eq!(first["total_secs"].as_f64(), Some(8.0 * 300.0));
    assert!(!first["transcript"]["words"].as_array().unwrap().is_empty());
    assert_eq!(first["captions"], Value::Null);
    let file: Value =
        serde_json::from_str(&std::fs::read_to_string(partial_path(&r)).unwrap()).unwrap();
    assert_eq!(file["partial"], json!(true));
    assert!(file["covered_secs"].as_f64().unwrap() > 0.0);
    // It grows.
    let later = partial_above(&r, covered).await;
    assert!(
        later["transcript"]["words"].as_array().unwrap().len()
            > first["transcript"]["words"].as_array().unwrap().len()
    );
    // AC8: nothing that needs the whole transcript works on the first part.
    for (m, p) in [
        ("get_captions", json!({})),
        ("export_captions", json!({"format": "srt"})),
        (
            "replace_in_captions",
            json!({"replacements": [{"find": "a", "replace": "b"}]}),
        ),
    ] {
        let e = user(&r, m, p).await.unwrap_err();
        assert_eq!(code(&e), ErrorCode::Busy, "{m}: {e:?}");
    }
    let done = job_done(&r, &id).await;
    assert_eq!(done["state"], "done", "{done}");
    // AC9: gone with the final transcript, which is not marked partial.
    assert!(!partial_path(&r).exists());
    assert!(r.dir.join("transcript.json").is_file());
    let fin = user(&r, "get_transcript", json!({})).await.unwrap();
    assert_eq!(fin["partial"], json!(false));
    let events = drain(&mut rx);
    let partials: Vec<&Event> = events
        .iter()
        .filter(|e| e.name == "transcript.partial")
        .collect();
    assert!(partials.len() >= 2, "{events:?}");
    assert!(partials.iter().all(|e| e.data["capture_id"] == json!(r.id)
        && e.data.get("words").is_some()
        && e.data["total_secs"].as_f64() == Some(2400.0)));
}

/// AI-1.AC9: a cancelled run leaves no partial transcript (and no transcript).
#[tokio::test]
async fn ai_1_a_cancelled_run_removes_the_partial_transcript() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_piece_checkpoints(true);
    r.ai.set_slow(40, 30);
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    let id = started["job_id"].as_str().unwrap().to_owned();
    partial_above(&r, 0.0).await;
    assert!(partial_path(&r).is_file());
    user(&r, "cancel_job", json!({"job_id": id})).await.unwrap();
    assert_eq!(job_done(&r, &id).await["state"], "cancelled");
    until(async || (!partial_path(&r).exists()).then_some(())).await;
    let e = user(&r, "get_transcript", json!({})).await.unwrap_err();
    assert_eq!(code(&e), ErrorCode::NotFound);
}

/// AI-1.AC9: a held run keeps the partial transcript and the resumed run goes on from it.
#[tokio::test]
async fn ai_1_a_held_run_keeps_the_partial_transcript_and_resumes() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_piece_checkpoints(true);
    r.ai.set_slow(12, 40);
    let started = user(&r, "transcribe", json!({})).await.unwrap();
    let id = started["job_id"].as_str().unwrap().to_owned();
    let before = partial_above(&r, 300.0).await;
    assert!(r.daemon.hold_job_type(cm_jobs::JOB_TRANSCRIBE));
    until(async || {
        let j = user(&r, "get_job", json!({"job_id": id})).await.unwrap();
        (j["state"] == "paused").then_some(())
    })
    .await;
    // Paused: the first part is still readable.
    let paused = user(&r, "get_transcript", json!({})).await.unwrap();
    assert_eq!(paused["partial"], json!(true));
    assert!(paused["covered_secs"].as_f64() >= before["covered_secs"].as_f64());
    assert!(r.daemon.resume_job_type(cm_jobs::JOB_TRANSCRIBE));
    assert_eq!(job_done(&r, &id).await["state"], "done");
    assert!(!partial_path(&r).exists());
    assert_eq!(r.ai.transcribe_calls().len(), 2);
}

/// AI-1.AC7: a partial file with no transcription behind it is stale: ignored and removed.
#[tokio::test]
async fn ai_1_a_stale_partial_transcript_is_ignored_and_removed() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    std::fs::write(
        partial_path(&r),
        json!({"version": 1, "language": "en", "model": "small", "words": [], "note": null,
               "partial": true, "covered_secs": 300.0, "total_secs": 900.0})
        .to_string(),
    )
    .unwrap();
    let e = user(&r, "get_transcript", json!({})).await.unwrap_err();
    assert_eq!(code(&e), ErrorCode::NotFound);
    assert!(!partial_path(&r).exists());
}

/// AU-9: `cut_transcript_words` cuts the words that start from `from` to `to` as one
/// `cut_segments` revision tagged with the caller; the answer carries the edit list and the undo
/// flags; the same request id and a repeat of the same cut change nothing more; one undo restores
/// the audio; a range with no word or a backwards range is `invalid_input`.
#[tokio::test]
async fn au_9_cut_transcript_words() {
    let r = rig(FakeAi::new().with_small_installed(), Decision::Approve).await;
    r.ai.set_words(six_words("Drive"));
    let t = user(&r, "transcribe", json!({})).await.unwrap();
    job_done(&r, t["job_id"].as_str().unwrap()).await;
    let revisions = |r: &Rig| manifest(&r.dir)["revisions"].as_array().unwrap().len();
    let before = revisions(&r);

    // "Logo" (1.5 s to 1.7 s) with half the 0.1 s gaps either side, at most 40 ms and 120 ms.
    let p = json!({"from": 1.5, "to": 1.5, "request_id": "cut1"});
    let one = call(&r, agent("claude"), "cut_transcript_words", p.clone())
        .await
        .unwrap();
    assert_eq!(one["changed"], true, "{one}");
    assert_eq!(one["words"], 1);
    assert_eq!(one["by"], "agent:claude");
    assert_eq!(one["action"], "cut_segments");
    assert_eq!(one["can_undo"], true);
    assert_eq!(one["range"], json!([120 * 1460, 120 * 1750]));
    assert_eq!(
        one["edits"]["cuts"].as_array().map(Vec::len),
        Some(1),
        "{one}"
    );
    assert!((one["removed_s"].as_f64().unwrap() - 0.29).abs() < 1e-6);
    assert_eq!(revisions(&r), before + 1);
    // The same request id: nothing more.
    let again = call(&r, agent("claude"), "cut_transcript_words", p)
        .await
        .unwrap();
    assert_eq!(again["revision"], one["revision"]);
    assert_eq!(revisions(&r), before + 1);
    // The same words again without a request id: already cut, nothing written, edits still given.
    let twice = user(
        &r,
        "cut_transcript_words",
        json!({"from": 1.5, "to": "t:180000"}),
    )
    .await
    .unwrap();
    assert_eq!(twice["changed"], false);
    assert_eq!(twice["edits"], one["edits"]);
    assert_eq!(twice["can_undo"], true);
    assert_eq!(revisions(&r), before + 1);
    // One undo step brings the audio back.
    let undone = user(&r, "undo", json!({})).await.unwrap();
    assert_eq!(
        undone["edits"]["cuts"].as_array().map(Vec::len),
        Some(0),
        "{undone}"
    );
    // A run of words is one cut and one revision.
    let run = user(&r, "cut_transcript_words", json!({"from": 2.4, "to": 2.8}))
        .await
        .unwrap();
    assert_eq!(run["words"], 3);
    assert_eq!(run["by"], "user");
    // Input checks.
    for bad in [
        json!({"from": 2.0, "to": 2.2}),
        json!({"from": 2.0, "to": 1.0}),
        json!({"from": 1.0}),
        json!({"to": 1.0}),
        json!({"from": 1.0, "to": 1.0, "extra": 1}),
    ] {
        let e = user(&r, "cut_transcript_words", bad).await.unwrap_err();
        assert_eq!(code(&e), ErrorCode::InvalidInput);
    }
}
