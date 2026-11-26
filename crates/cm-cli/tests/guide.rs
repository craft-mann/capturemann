//! `capturemann guide ...` (GDE-4) against an in-process daemon with a scripted click source.

#![allow(clippy::unwrap_used)]

use std::io::Cursor;
use std::sync::Arc;

use cm_capture::fake::FakeBackend;
use cm_capture::Capturer;
use cm_cli::{run, Env, SharedBuf};
use cm_daemon::guide::ScriptedClicks;
use cm_daemon::testing::FixedConfirmer;
use cm_daemon::{Daemon, Decision, Endpoint, IpcServer};
use cm_library::Library;
use serde_json::Value;

struct Out {
    code: i32,
    out: String,
    err: String,
}

async fn cli(endpoint: &Endpoint, args: &[&str]) -> Out {
    let (o, e) = (SharedBuf::default(), SharedBuf::default());
    let mut env = Env {
        endpoint: endpoint.clone(),
        launcher: None,
        stdin: Box::new(Cursor::new(Vec::new())),
        out: Box::new(o.clone()),
        err: Box::new(e.clone()),
    };
    let argv: Vec<String> = std::iter::once("capturemann")
        .chain(args.iter().copied())
        .map(str::to_owned)
        .collect();
    let code = run(argv, &mut env).await;
    Out {
        code,
        out: o.contents(),
        err: e.contents(),
    }
}

#[tokio::test]
async fn gde_4_the_cli_runs_the_whole_flow() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = Endpoint::scratch(dir.path(), "d");
    let backend = FakeBackend::new().with_display(1, 0, 0, 400, 300, 2.0);
    let lib = Library::open_or_create(&dir.path().join("lib")).unwrap();
    let clicks = ScriptedClicks::new();
    let daemon = Daemon::builder(Capturer::new(backend).with_own_pid(None), lib)
        .guide_clicks(clicks.clone())
        .confirmer(Arc::new(FixedConfirmer::new(Decision::Approve)))
        .build();
    let server = IpcServer::bind(&endpoint).unwrap();
    let d = daemon.clone();
    tokio::spawn(async move {
        let _ = server.run(d).await;
    });

    let r = cli(
        &endpoint,
        &[
            "--json",
            "guide",
            "start",
            "--countdown",
            "0",
            "--title",
            "Demo",
        ],
    )
    .await;
    assert_eq!(r.code, 0, "{}", r.err);
    let id = serde_json::from_str::<Value>(&r.out).unwrap()["guide_id"]
        .as_str()
        .unwrap()
        .to_owned();
    for x in [30.0, 90.0, 150.0] {
        assert!(clicks.click(x, 40.0));
    }
    let r = cli(&endpoint, &["guide", "stop"]).await;
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.out.contains("Demo") && r.out.contains("3 steps"),
        "{}",
        r.out
    );
    assert!(r.out.contains("Click here"));

    let g: Value =
        serde_json::from_str(&cli(&endpoint, &["--json", "guide", "get", &id]).await.out).unwrap();
    let ids: Vec<String> = g["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .collect();
    let steps = format!(
        r#"[{{"id":"{}","title":"Open it"}},{{"id":"{}"}},{{"id":"{}","delete":true}}]"#,
        ids[2], ids[0], ids[1]
    );
    let r = cli(
        &endpoint,
        &["guide", "set", &id, "--steps", &steps, "--intro", "Hello"],
    )
    .await;
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.out.contains("Open it") && r.out.contains("2 steps"),
        "{}",
        r.out
    );
    // One call, one undo step per setter; `undo` takes the guide id.
    let r = cli(&endpoint, &["undo", &id]).await;
    assert_eq!(r.code, 0, "{}", r.err);

    let dest = dir.path().join("out");
    let r = cli(
        &endpoint,
        &[
            "guide",
            "export",
            &id,
            "--format",
            "markdown",
            "--dest",
            dest.to_str().unwrap(),
        ],
    )
    .await;
    assert_eq!(r.code, 0, "{}", r.err);
    // 0.3.5 (BUG-2): the Markdown file is named with the local date and time, and its pictures
    // go to a folder with the same stamp.
    let names: Vec<String> = std::fs::read_dir(&dest)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("guide-") && n.ends_with(".md")),
        "{names:?}"
    );
    assert!(names.iter().any(|n| n.starts_with("images-")), "{names:?}");
    let r = cli(
        &endpoint,
        &[
            "guide",
            "export",
            &id,
            "--format",
            "pdf",
            "--paper",
            "letter",
            "--dest",
            dest.to_str().unwrap(),
        ],
    )
    .await;
    assert_eq!(r.code, 0, "{}", r.err);
    let pdf = std::fs::read_dir(&dest)
        .unwrap()
        .flatten()
        .find(|e| e.path().extension().is_some_and(|x| x == "pdf"))
        .unwrap();
    assert!(std::fs::read(pdf.path()).unwrap().starts_with(b"%PDF-"));
}

/// 0.3.8 (3d): `library list --kind guide --status ...` returns the Click Guides with (or
/// without) an upload record, the same rows as the daemon and the MCP tool.
#[tokio::test]
async fn library_list_kind_guide_with_status() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = Endpoint::scratch(dir.path(), "d");
    let backend = FakeBackend::new().with_display(1, 0, 0, 400, 300, 2.0);
    let lib_dir = dir.path().join("lib");
    let lib = Library::open_or_create(&lib_dir).unwrap();
    let clicks = ScriptedClicks::new();
    let daemon = Daemon::builder(Capturer::new(backend).with_own_pid(None), lib)
        .guide_clicks(clicks.clone())
        .confirmer(Arc::new(FixedConfirmer::new(Decision::Approve)))
        .build();
    let server = IpcServer::bind(&endpoint).unwrap();
    let d = daemon.clone();
    tokio::spawn(async move {
        let _ = server.run(d).await;
    });

    let mut ids = Vec::new();
    for title in ["Sent", "Kept"] {
        let r = cli(
            &endpoint,
            &[
                "--json",
                "guide",
                "start",
                "--countdown",
                "0",
                "--title",
                title,
            ],
        )
        .await;
        assert_eq!(r.code, 0, "{}", r.err);
        let id = serde_json::from_str::<Value>(&r.out).unwrap()["guide_id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(clicks.click(30.0, 40.0));
        let r = cli(&endpoint, &["guide", "stop"]).await;
        assert_eq!(r.code, 0, "{}", r.err);
        ids.push(id);
    }
    let sent = std::fs::read_dir(&lib_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension().is_some_and(|x| x == "cmguide")
                && std::fs::read_to_string(p.join("manifest.json"))
                    .unwrap()
                    .contains(&format!("\"{}\"", ids[0]))
        })
        .unwrap();
    cm_library::record_upload(
        &sent,
        serde_json::json!({"destination_id": "d1", "what": "guide", "remote_id": "r1"}),
    )
    .unwrap();
    let r = cli(&endpoint, &["--json", "library", "list", "--kind", "guide"]).await;
    assert_eq!(r.code, 0, "{}", r.err);
    daemon
        .execute_method(
            cm_core::Actor::User,
            0,
            "rescan_library",
            &serde_json::json!({}),
        )
        .await
        .unwrap();
    let rows = |out: &str| -> Vec<String> {
        serde_json::from_str::<Value>(out).unwrap()["captures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let up = cli(
        &endpoint,
        &[
            "--json", "library", "list", "--kind", "guide", "--status", "uploaded",
        ],
    )
    .await;
    assert_eq!(up.code, 0, "{}", up.err);
    assert_eq!(rows(&up.out), vec![ids[0].clone()], "{}", up.out);
    let not_up = cli(
        &endpoint,
        &[
            "--json",
            "library",
            "list",
            "--kind",
            "guide",
            "--status",
            "not_uploaded",
        ],
    )
    .await;
    assert_eq!(rows(&not_up.out), vec![ids[1].clone()], "{}", not_up.out);
}
