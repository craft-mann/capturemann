use super::*;
use serde_json::json;

fn parse_ok(method: &str, params: Value) -> AiParams {
    match Action::parse(method, &params).unwrap() {
        Action::Ai(p) => p,
        other => panic!("not an AI action: {other:?}"),
    }
}

fn parse_err(method: &str, params: Value) -> String {
    Action::parse(method, &params).unwrap_err().to_string()
}

/// Every method name parses to an AI action with the same method name.
#[test]
fn ai_methods_parse_to_themselves() {
    for (m, p) in [
        ("list_models", json!({})),
        (
            "download_model",
            json!({"model": "small", "request_id": "r"}),
        ),
        (
            "import_model",
            json!({"model": "small", "path": "/tmp/m.bin"}),
        ),
        ("select_model", json!({"model": "base"})),
        ("remove_model", json!({"model": "base"})),
        ("list_text_models", json!({})),
        ("download_text_model", json!({"model": "gemma-4-e2b"})),
        ("select_text_model", json!({"model": "gemma-4-e2b"})),
        ("remove_text_model", json!({"model": "gemma-4-e2b"})),
        (
            "transcribe",
            json!({"capture_id": "rec_1", "language": "auto"}),
        ),
        ("get_transcript", json!({"capture_id": "rec_1"})),
        ("get_live_transcript", json!({"recording_id": "rec_1"})),
        ("stop_live_transcript", json!({"recording_id": "rec_1"})),
        ("get_captions", json!({"capture_id": "rec_1"})),
        (
            "set_captions",
            json!({"capture_id": "rec_1", "lines": [{"start": 1, "end": 2.5, "text": "Hi"}]}),
        ),
        (
            "replace_in_captions",
            json!({"capture_id": "rec_1", "replacements": [{"find": "a", "replace": "b"}]}),
        ),
        (
            "fix_transcript_words",
            json!({"capture_id": "rec_1", "word": "Bemeto", "replacement": "Altus", "at": "t:240000"}),
        ),
        (
            "replace_in_transcript",
            json!({"capture_id": "rec_1", "find": "a", "replace": "b", "occurrence": 2}),
        ),
        (
            "suggest_title",
            json!({"capture_id": "rec_1", "language": "vi"}),
        ),
        (
            "export_captions",
            json!({"capture_id": "rec_1", "format": "srt"}),
        ),
        ("suggest_zooms", json!({"capture_id": "rec_1"})),
        ("suggest_cuts", json!({"capture_id": "rec_1"})),
        (
            "diarize",
            json!({"capture_id": "rec_1", "num_speakers": 2, "headset": true}),
        ),
        (
            "set_speakers",
            json!({"capture_id": "rec_1", "rename": {"2": "Linh"},
                   "merge": [{"from": 3, "into": "1"}],
                   "assign": [{"start": 1.0, "end": 2.5, "speaker": 2}]}),
        ),
        (
            "normalize_transcript",
            json!({"capture_id": "rec_1", "language": "vi", "request_id": "r"}),
        ),
        ("get_normalized_transcript", json!({"capture_id": "rec_1"})),
        ("list_report_templates", json!({})),
        (
            "generate_report",
            json!({"capture_id": "rec_1", "template": "minutes", "language": "vi",
                   "context": {"title": "Weekly", "attendees": ["Linh"]},
                   "report_id": "rpt_00000001", "request_id": "r"}),
        ),
        (
            "get_report",
            json!({"capture_id": "rec_1", "report_id": "rpt_00000001"}),
        ),
        (
            "export_report",
            json!({"capture_id": "rec_1", "report_id": "rpt_00000001", "format": "txt"}),
        ),
        (
            "delete_report",
            json!({"capture_id": "rec_1", "report_id": "rpt_00000001"}),
        ),
        (
            "edit_report",
            json!({"capture_id": "rec_1", "report_id": "rpt_00000001", "markdown": "# Mine"}),
        ),
        (
            "check_report_item",
            json!({"capture_id": "rec_1", "report_id": "rpt_00000001",
                   "section": "action_items", "index": 0, "checked": true}),
        ),
        (
            "cut_transcript_words",
            json!({"capture_id": "rec_1", "from": 59.14, "to": 59.84}),
        ),
        (
            "ask_library",
            json!({"question": "what did we decide about pricing?", "kinds": ["audio", "video"],
                   "since": "2026-11-01", "until": "2026-12-01", "limit": 5}),
        ),
        ("get_ask_status", json!({})),
        ("download_ask_model", json!({})),
        ("remove_ask_model", json!({})),
        ("list_live_models", json!({})),
        ("download_live_model", json!({"model": "vi"})),
        ("remove_live_model", json!({"model": "vi"})),
    ] {
        assert_eq!(parse_ok(m, p).op.method(), m);
    }
    assert_eq!(AI_METHODS.len(), 42);
}

/// AU-7: the arguments of the two transcript edits are checked.
#[test]
fn transcript_edits_check_their_arguments() {
    let p = parse_ok(
        "fix_transcript_words",
        json!({"capture_id": "r", "word": "Bemeto", "replacement": "Altus", "at": 12.5}),
    );
    assert!(matches!(
        p.op,
        AiOp::FixTranscriptWords {
            at: Some(_),
            language: None,
            ..
        }
    ));
    let p = parse_ok(
        "fix_transcript_words",
        json!({"capture_id": "r", "word": "x", "replacement": ""}),
    );
    assert!(matches!(p.op, AiOp::FixTranscriptWords { at: None, .. }));
    assert!(parse_err(
        "fix_transcript_words",
        json!({"capture_id": "r", "word": " ", "replacement": "x"})
    )
    .contains("word"));
    assert!(parse_err(
        "replace_in_transcript",
        json!({"capture_id": "r", "find": "a", "replace": "b", "occurrence": 0})
    )
    .contains("occurrence"));
    assert!(parse_err(
        "replace_in_transcript",
        json!({"capture_id": "r", "find": "a", "replace": "b", "pairs": []})
    )
    .contains("pairs"));
    assert!(parse_err("suggest_title", json!({"capture_id": "r", "x": 1})).contains("x"));
}

#[test]
fn language_and_model_ids_are_checked() {
    let p = parse_ok("transcribe", json!({"capture_id": "r", "language": "auto"}));
    assert!(matches!(p.op, AiOp::Transcribe { language: None, .. }));
    let p = parse_ok("transcribe", json!({"capture_id": "r", "language": "VI"}));
    assert!(matches!(p.op, AiOp::Transcribe { language: Some(l), .. } if l == "vi"));
    assert!(parse_err(
        "transcribe",
        json!({"capture_id": "r", "language": "english!"})
    )
    .starts_with("language"));
    // A list to choose among: `vi,en` (spaces and case are cleaned), at most 8, each a code.
    let p = parse_ok(
        "transcribe",
        json!({"capture_id": "r", "language": "VI, en"}),
    );
    assert!(matches!(p.op, AiOp::Transcribe { language: Some(l), .. } if l == "vi,en"));
    assert!(parse_err(
        "transcribe",
        json!({"capture_id": "r", "language": "vi,english!"})
    )
    .starts_with("language"));
    assert!(parse_err(
        "transcribe",
        json!({"capture_id": "r", "language": "aa,bb,cc,dd,ee,ff,gg,hh,ii"})
    )
    .starts_with("language"));
    assert!(parse_err("download_model", json!({"model": "../x"})).starts_with("model"));
    assert!(parse_err("download_model", json!({})).starts_with("model"));
    assert!(parse_err("list_models", json!({"x": 1})).starts_with('x'));
}

/// AI-1: caption lines keep to 2 rows of 42 characters and 7 s, in order, without overlap.
#[test]
fn ai_1_caption_lines_are_validated() {
    let ok = parse_ok(
        "set_captions",
        json!({"capture_id": "r", "lines": [
            {"start": 1, "end": 3, "text": "First line"},
            {"start": "t:480000", "end": 5.5, "text": "Two\nrows"}]}),
    );
    let AiOp::SetCaptions { lines, .. } = &ok.op else {
        panic!()
    };
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].start.ticks(), 480_000);
    let long = "x".repeat(43);
    for (lines, field) in [
        (json!([{"start": 2, "end": 1, "text": "a"}]), "lines[0].end"),
        (json!([{"start": 0, "end": 9, "text": "a"}]), "lines[0].end"),
        (json!([{"start": 0, "end": 1, "text": ""}]), "lines[0].text"),
        (
            json!([{"start": 0, "end": 1, "text": long}]),
            "lines[0].text",
        ),
        (
            json!([{"start": 0, "end": 1, "text": "a\nb\nc"}]),
            "lines[0].text",
        ),
        (
            json!([{"start": 0, "end": 2, "text": "a"}, {"start": 1, "end": 3, "text": "b"}]),
            "lines[1].start",
        ),
        (
            json!([{"start": 0, "end": 1, "text": "a", "x": 1}]),
            "lines[0].x",
        ),
        (json!([{"end": 1, "text": "a"}]), "lines[0].start"),
    ] {
        let e = parse_err("set_captions", json!({"capture_id": "r", "lines": lines}));
        assert!(e.starts_with(field), "{field}: {e}");
    }
    // An empty list clears the captions.
    assert!(matches!(
        parse_ok("set_captions", json!({"capture_id": "r", "lines": []})).op,
        AiOp::SetCaptions { lines, .. } if lines.is_empty()
    ));
}

/// The automatic transcription defaults on only with enough RAM; the user's choice wins.
#[test]
fn ai_1_auto_transcribe_default_depends_on_ram() {
    let none = Map::new();
    assert!(auto_transcribe_enabled(&none, Some(16)));
    assert!(auto_transcribe_enabled(&none, Some(64)));
    assert!(!auto_transcribe_enabled(&none, Some(8)));
    assert!(!auto_transcribe_enabled(&none, None));
    let mut on = Map::new();
    on.insert(SETTING_AUTO_TRANSCRIBE.into(), json!(true));
    assert!(auto_transcribe_enabled(&on, Some(8)));
    let mut off = Map::new();
    off.insert(SETTING_AUTO_TRANSCRIBE.into(), json!(false));
    assert!(!auto_transcribe_enabled(&off, Some(64)));
}

fn list(models: &[(&str, bool, bool)]) -> ModelList {
    ModelList {
        models: models
            .iter()
            .map(|(id, installed, active)| ModelInfo {
                id: (*id).to_owned(),
                label: (*id).to_owned(),
                size_mb: 100,
                ram_mb: 0,
                hint: String::new(),
                installed: *installed,
                active: *active,
                path: None,
                ..Default::default()
            })
            .collect(),
        active: None,
        dir: "/models".to_owned(),
    }
}

#[test]
fn model_choice_prefers_the_active_one_and_says_no_model() {
    let l = list(&[
        ("base", true, false),
        ("small", true, true),
        ("medium", false, false),
    ]);
    assert_eq!(Inner::pick_model(&l, None).unwrap(), "small");
    assert_eq!(Inner::pick_model(&l, Some("base")).unwrap(), "base");
    let e = Inner::pick_model(&l, Some("medium")).unwrap_err();
    assert!(
        matches!(&e, DaemonError::WithData { data, .. } if data["reason"] == "model_not_installed")
    );
    let none = list(&[("base", false, false)]);
    let e = Inner::pick_model(&none, None).unwrap_err();
    assert!(matches!(&e, DaemonError::WithData { data, .. } if data["reason"] == "no_model"));
    let e = Inner::pick_model(&none, Some("base")).unwrap_err();
    assert!(matches!(&e, DaemonError::WithData { data, .. } if data["reason"] == "no_model"));
}

/// An installed speaker model is not a speech model: with only speaker models installed a
/// transcription says `no_model` instead of running a speaker model as Whisper.
#[test]
fn model_choice_ignores_speaker_models() {
    let mut l = list(&[
        ("speaker-segmentation", true, false),
        ("base", false, false),
    ]);
    l.models[0].kind = cm_ai::model::ModelKind::Speaker;
    let e = Inner::pick_model(&l, None).unwrap_err();
    assert!(matches!(&e, DaemonError::WithData { data, .. } if data["reason"] == "no_model"));
    let e = Inner::pick_model(&l, Some("speaker-segmentation")).unwrap_err();
    assert!(matches!(&e, DaemonError::WithData { data, .. } if data["reason"] == "no_model"));
}

/// M2i: after a speaker run, a `[noise]` sound the engine heard speech in becomes `[unclear]` in
/// `transcript.json`; one it did not stays; a transcript without sounds is not rewritten.
#[test]
fn m2i_upgrade_sounds_makes_heard_noise_unclear() {
    use cm_ai::transcribe::{media_secs, Sound, SoundKind, Transcript};
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("manifest.json"),
        json!({
            "schema": 1, "id": "rec_s", "title": "s", "created": "2026-11-03T10:00:00Z",
            "tick_rate": 120000, "tracks": {}, "edits": [], "revisions": [], "gaps": [],
            "speakers": [{"id": 1, "name": "Speaker 1"}],
            "speaker_segments": [{"start": media_secs(10.0).ticks(), "end": media_secs(14.0).ticks(), "speaker": 1}],
        })
        .to_string(),
    )
    .unwrap();
    let sound = |a: f64, b: f64| Sound {
        kind: SoundKind::Noise,
        start: media_secs(a),
        end: media_secs(b),
    };
    let t = Transcript {
        version: 1,
        language: "en".into(),
        model: "m".into(),
        words: Vec::new(),
        note: None,
        sounds: vec![sound(11.0, 13.0), sound(30.0, 33.0)],
        segments: Vec::new(),
        dropped: Vec::new(),
    };
    std::fs::write(
        dir.path().join(TRANSCRIPT_FILE),
        serde_json::to_vec(&t).unwrap(),
    )
    .unwrap();
    transcripts::upgrade_sounds(dir.path());
    let back: Transcript =
        serde_json::from_slice(&std::fs::read(dir.path().join(TRANSCRIPT_FILE)).unwrap()).unwrap();
    assert_eq!(back.sounds[0].kind, SoundKind::Unclear);
    assert_eq!(back.sounds[1].kind, SoundKind::Noise);
}
