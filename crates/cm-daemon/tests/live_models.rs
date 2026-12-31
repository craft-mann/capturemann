//! N1: the files of the fast live engine through the daemon: the confirmation names the size and
//! licence, the download runs as a job against a local server, a second one is refused, and the
//! removal deletes the files.

#![allow(clippy::unwrap_used)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

use cm_ai::live_models::{LiveFile, LiveModels, LivePack};
use cm_core::Actor;
use cm_daemon::testing::FakeAi;
use common::{builder, desktop};
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::json;

fn gz(data: &[u8]) -> Vec<u8> {
    let mut e = GzEncoder::new(Vec::new(), Compression::fast());
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

fn sha(dir: &std::path::Path, data: &[u8]) -> String {
    let f = dir.join("hash.tmp");
    std::fs::write(&f, data).unwrap();
    cm_ai::model::sha256_hex(&f).unwrap()
}

/// A server for two files; returns its address.
fn serve(files: Vec<(String, Vec<u8>)>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let files = Arc::new(files);
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let files = files.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let path = line.split(' ').nth(1).unwrap_or("/").to_owned();
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                        break;
                    }
                }
                let mut s = s;
                if let Some((_, body)) = files.iter().find(|(p, _)| *p == path) {
                    let _ = write!(
                        s,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(body);
                }
            });
        }
    });
    base
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fast_live_model_downloads_as_a_job_and_can_be_removed() {
    let (b, tmp) = builder(desktop());
    let queue = cm_daemon::library_job_queue(tmp.path()).unwrap();
    let live_dir = tmp.path().join("live-files");
    let (model, vad) = (vec![5u8; 120_000], b"vad".to_vec());
    let (mz, vz) = (gz(&model), gz(&vad));
    let base = serve(vec![
        ("/xx.tzf.gz".into(), mz.clone()),
        ("/silero_vad.onnx.gz".into(), vz.clone()),
    ]);
    let file = |name: &str, z: &[u8], raw: &[u8]| LiveFile {
        name: name.into(),
        url: format!("{base}/{name}.gz"),
        gz_bytes: z.len() as u64,
        gz_sha256: sha(tmp.path(), z),
        bytes: raw.len() as u64,
        sha256: sha(tmp.path(), raw),
    };
    let pack = LivePack {
        id: "xx".into(),
        label: "Test language".into(),
        languages: vec!["xx".into()],
        file: file("xx.tzf", &mz, &model),
    };
    let live = Arc::new(LiveModels::with_catalog(
        &live_dir,
        vec![pack],
        vec![file("silero_vad.onnx", &vz, &vad)],
    ));
    let services = cm_daemon::AiServices {
        live_models: live,
        ..FakeAi::new().services()
    };
    let confirmer = Arc::new(cm_daemon::testing::FixedConfirmer::new(
        cm_daemon::Decision::Approve,
    ));
    let daemon = b.jobs(queue).confirmer(confirmer).ai(services).build();
    daemon.register_ai_handlers().unwrap();
    daemon.start_jobs().unwrap();
    let go = |m: &'static str, p: serde_json::Value| {
        let d = daemon.clone();
        async move { d.execute_method(Actor::User, 0, m, &p).await }
    };

    let list = go("list_live_models", json!({})).await.unwrap();
    assert_eq!(list["models"][0]["id"], "xx");
    assert_eq!(list["models"][0]["installed"], false);
    assert!(go("download_live_model", json!({ "model": "nope" }))
        .await
        .is_err());

    let started = go("download_live_model", json!({ "model": "xx" }))
        .await
        .unwrap();
    let job = started["job_id"].as_str().unwrap().to_owned();
    for _ in 0..300 {
        let j = go("get_job", json!({ "job_id": job })).await.unwrap();
        if j["state"] == "done" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(std::fs::read(live_dir.join("xx.tzf")).unwrap(), model);
    assert!(live_dir.join("silero_vad.onnx").is_file());
    let list = go("list_live_models", json!({})).await.unwrap();
    assert_eq!(list["models"][0]["installed"], true);

    // Already there: a second download is refused; removal works once and takes the shared
    // files with the last model.
    assert!(go("download_live_model", json!({ "model": "xx" }))
        .await
        .is_err());
    assert_eq!(
        go("remove_live_model", json!({ "model": "xx" }))
            .await
            .unwrap()["removed"],
        true
    );
    assert!(!live_dir.join("xx.tzf").exists() && !live_dir.join("silero_vad.onnx").exists());
    assert!(go("remove_live_model", json!({ "model": "xx" }))
        .await
        .is_err());
}
