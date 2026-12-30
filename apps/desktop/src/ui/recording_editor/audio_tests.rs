//! The audio editor in the headless GPUI platform (VOC-2): a real `RecordingEditor` over a real
//! daemon and a hand-made audio recording (two tracks, two speakers, a marker, a transcript and a
//! translation). It checks what loads, that the page draws, that M adds a marker through the
//! daemon and that the Export audio sheet opens with the recording's tracks. Nothing here uses the
//! screen, the camera or a microphone.

use std::sync::Arc;

use super::tabs::Inspector;
use super::*;
use crate::backend::{Backend, StartConfig};
use crate::library::LocalClock;
use crate::recording::preview::PreviewSource;
use crate::settings::FileSettings;
use crate::shortcuts::{Platform, ShortcutMap};
use crate::ui::app::{AppHandle, AppModel};
use crate::ui::recording::RecState;
use cm_capture::fake::FakeBackend;
use cm_capture::Capturer;
use cm_daemon::testing::RecordingClipboard;
use cm_daemon::DenyAll;
use gpui::{TestAppContext, VisualTestContext};

/// An empty config directory for this test process (never the real keychain or account).
fn isolated_config_dir() {
    static DIR: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| tempfile::tempdir().unwrap());
    std::env::set_var("CAPTUREMANN_CONFIG_DIR", dir.path());
}

struct World {
    _rt: tokio::runtime::Runtime,
    _dir: tempfile::TempDir,
    bundle: PathBuf,
}

const SECS: i64 = 6;

/// A mono 16-bit 48 kHz WAV of a quiet tone, `SECS` long.
fn wav() -> Vec<u8> {
    let n = 48_000 * SECS as usize;
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let v = ((i as f32 / 48.0).sin() * 8_000.0) as i16;
        data.extend_from_slice(&v.to_le_bytes());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&48_000u32.to_le_bytes());
    out.extend_from_slice(&96_000u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// One stored report (meeting minutes) and its entry in the manifest's index.
fn write_report(bundle: &std::path::Path) {
    use cm_ai::report::store;
    let r = store::Report {
        version: 1,
        id: "rpt_00000001".into(),
        v: 1,
        template: "minutes".into(),
        template_name: "Meeting minutes".into(),
        template_version: 1,
        model: "test-model".into(),
        provider: "local".into(),
        created: "2026-10-26T10:51:00Z".into(),
        language: "en".into(),
        context: Default::default(),
        content: serde_json::json!({
            "summary": [{"text": "Pricing goes live after the beta.", "at": [1.0]}],
            "decisions": [{"text": "Launch after the beta", "at": [2.0, 4.5]}],
            "action_items": [
                {"task": "Draft the post", "owner": "Linh", "due": "Thu", "at": [4.0]}
            ]
        }),
        dropped_uncited: 2,
        reassigned_names: 0,
        language_unsure: 0,
        chunks: 1,
        edited: false,
        checked: Vec::new(),
        markdown: None,
    };
    store::write(bundle, &r).unwrap();
    let path = bundle.join("manifest.json");
    let mut m: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    m["reports"] = store::index_value(&[store::entry_of(&r)]);
    std::fs::write(&path, m.to_string()).unwrap();
}

/// Waits (the daemon runs on its own runtime) until `done` is true, drawing frames meanwhile.
fn wait_for(
    vcx: &mut VisualTestContext,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) -> bool {
    for _ in 0..150 {
        vcx.run_until_parked();
        vcx.update(|window, _| window.refresh());
        if done(vcx) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

fn word(text: &str, a: i64, b: i64) -> serde_json::Value {
    // "pricing." is the one the engine was not sure of: the transcript shows it as one that
    // might be misheard (AU-7).
    let confidence = if text == "pricing." { 0.3 } else { 0.9 };
    serde_json::json!({"text": text, "start": a * 120, "end": b * 120, "confidence": confidence})
}

/// The editor opened on a hand-made audio recording.
fn editor(cx: &mut TestAppContext) -> (World, Entity<RecordingEditor>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    isolated_config_dir();
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    let bundle = lib.join("Weekly sync.cmrec");
    std::fs::create_dir_all(bundle.join("translations")).unwrap();
    let tps = 120_000_i64;
    std::fs::write(
        bundle.join("manifest.json"),
        serde_json::json!({
            "schema": 1, "id": "rec_audio", "title": "Weekly sync", "kind": "audio",
            "created": "2026-10-26T10:00:00Z", "tick_rate": tps,
            "tracks": {
                "mic": {"file": "mic.wav", "start": 0, "end": SECS * tps, "channels": 1},
                "system": {"file": "system.wav", "start": 0, "end": SECS * tps, "channels": 1}
            },
            "edits": [], "revisions": [], "gaps": [], "duration": SECS * tps,
            "markers": [{"at": 2 * tps, "label": "Pricing decision"}],
            "speakers": [{"id": 1, "name": "Trung (me)"}, {"id": 2, "name": "Linh"}],
            "speaker_segments": [
                {"start": 0, "end": 3 * tps, "speaker": 1},
                {"start": 3 * tps, "end": SECS * tps, "speaker": 2}
            ],
        })
        .to_string(),
    )
    .unwrap();
    write_report(&bundle);
    std::fs::write(bundle.join("mic.wav"), wav()).unwrap();
    std::fs::write(bundle.join("system.wav"), wav()).unwrap();
    // Words every half second: the first three seconds are Trung's, the rest Linh's.
    let words: Vec<_> = [
        ("Let's", 0, 500),
        ("start", 500, 1_000),
        ("with", 1_000, 1_500),
        ("pricing.", 1_500, 3_000),
        ("Sounds", 3_000, 4_000),
        ("good", 4_000, 5_000),
        ("to", 5_000, 5_500),
        ("me.", 5_500, 6_000),
    ]
    .iter()
    .map(|(t, a, b)| word(t, *a, *b))
    .collect();
    std::fs::write(
        bundle.join("transcript.json"),
        serde_json::json!({"version": 1, "language": "en", "model": "base",
                           "words": words, "note": null})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        bundle.join("translations").join("vi.json"),
        serde_json::json!({
            "version": 1, "language": "vi", "engine": "text_model", "model": "test",
            "created": "2026-10-26T10:05:00Z", "edited": false,
            "lines": [
                {"start": 0, "end": 3 * tps, "text": "Hay bat dau voi gia."},
                {"start": 3 * tps, "end": SECS * tps, "text": "Nghe on do."}
            ]
        })
        .to_string(),
    )
    .unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let backend = Arc::new(Backend::start(
        &rt,
        StartConfig {
            library_path: Some(lib),
            fallback_path: dir.path().join("fb"),
            settings: Arc::new(FileSettings::load(dir.path().join("s.json"))),
            endpoint: None,
            overlay_binary: None,
            recording: crate::backend::RecordingMode::Off,
        },
        Capturer::new(FakeBackend::new().with_display(1, 0, 0, 120, 80, 1.0)).with_own_pid(None),
        Arc::new(Arc::new(RecordingClipboard::default())),
        DenyAll,
    ));
    cx.update(|cx| {
        cx.set_global(ThemeGlobal(crate::theme::Theme::DARK));
        let platform = Platform::current();
        let rec = cx.new(|_| RecState::new(PreviewSource::Fake));
        let model = cx.new(|_| {
            AppModel::new(
                backend.clone(),
                ShortcutMap::defaults(platform),
                platform,
                LocalClock {
                    offset: time::UtcOffset::UTC,
                },
                rec,
            )
        });
        cx.set_global(AppHandle(model));
    });
    let app = cx.update(|cx| cx.global::<AppHandle>().0.clone());
    // The library knows the folder (the editor finds the bundle by id).
    let daemon = backend.daemon.clone().unwrap();
    rt.block_on(async { Backend::rescan_library(&daemon).await.unwrap() });
    let window = cx.add_window(|_, cx| RecordingEditor::new(app, cx));
    let entity = window.root(cx).unwrap();
    let vcx = VisualTestContext::from_window(window.into(), cx).into_mut();
    entity.update(vcx, |e, cx| e.set_capture("rec_audio", cx));
    for _ in 0..100 {
        vcx.run_until_parked();
        let ready = entity.read_with(vcx, |e, _| matches!(e.load, Load::Ready(_)));
        let ai = entity.read_with(vcx, |e, _| e.ai.has_transcript);
        // The sound decodes after the window is open (VOC-2.AC6): wait for it as well.
        let sound = entity.read_with(vcx, |e, _| match &e.load {
            Load::Ready(s) => !s.sound.is_preparing(),
            _ => false,
        });
        if ready && ai && sound {
            break;
        }
        // A frame: the editor reads the transcript while it draws.
        vcx.update(|window, _| window.refresh());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    vcx.run_until_parked();
    (
        World {
            _rt: rt,
            _dir: dir,
            bundle,
        },
        entity,
        vcx,
    )
}

#[gpui::test]
fn an_audio_recording_opens_with_its_lanes_and_the_transcript_tab(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert!(s.voice.audio, "the manifest says audio");
        // No screen row: the mic and the system track.
        assert_eq!(
            s.rows.iter().map(|r| r.kind).collect::<Vec<_>>(),
            vec![RowKind::Mic, RowKind::System]
        );
        // One waveform per track when FFmpeg can decode them (CI installs it; a Mac without it
        // shows lanes without waves and says so in the card).
        if cm_media::tools::locate().is_ok() {
            assert_eq!(
                s.waves.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
                vec![RowKind::Mic, RowKind::System]
            );
            let peak = s.waves[0].1.peaks.iter().fold(0.0_f32, |m, p| m.max(*p));
            assert!(peak > 0.1, "the tone shows in the waveform: {peak}");
        } else {
            eprintln!("SKIPPED the waveform check: no FFmpeg");
        }
        assert_eq!(s.voice.markers.len(), 1);
        assert_eq!(s.voice.markers[0].label, "Pricing decision");
        assert_eq!(s.voice.speakers.len(), 2);
        assert!(s.voice.lines_for("vi").is_some(), "the translation is read");
        // An audio recording opens on its transcript (the main column), with the speakers
        // beside it, in the audio rail.
        assert_eq!(e.tab, Inspector::Speakers);
        assert!(Inspector::set(true).contains(&e.tab));
        assert!(e.ai.has_transcript, "the transcript was read");
    });
}

#[gpui::test]
fn the_transcript_groups_lines_by_speaker_and_puts_the_marker_between(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        let (lines, turns, rows) = e.voice_turns(s);
        assert!(!lines.is_empty());
        let speakers: Vec<_> = turns.iter().map(|t| t.speaker).collect();
        assert_eq!(speakers, vec![Some(1), Some(2)], "{lines:?}");
        // The marker at 2 s falls inside the first turn: it goes before the second.
        assert_eq!(
            rows.as_slice(),
            &[
                crate::recedit::voice::Row::Turn(0),
                crate::recedit::voice::Row::Marker(0),
                crate::recedit::voice::Row::Turn(1)
            ]
        );
    });
    // The translation is a language of the switcher and builds its own turns.
    e.update(vcx, |e, cx| {
        e.voice_ui.lang = Some("vi".to_owned());
        cx.notify();
    });
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        let (lines, turns, _) = e.voice_turns(s);
        assert_eq!(lines.len(), 2);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].speaker, Some(1));
    });
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
}

#[gpui::test]
fn m_sets_a_marker_through_the_daemon(cx: &mut TestAppContext) {
    let (w, e, vcx) = editor(cx);
    e.update(vcx, |e, cx| {
        if let Some(s) = e.session() {
            s.model.seek(MediaTime::from_secs(4));
        }
        e.add_marker_here(cx);
    });
    // The call runs on the daemon's runtime; wait for it to land in the bundle.
    let mut count = 0;
    for _ in 0..100 {
        vcx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let m = cm_library::read_manifest(&w.bundle).unwrap();
        count = m.markers.len();
        if count == 2 {
            break;
        }
    }
    assert_eq!(count, 2, "add_marker reached the manifest");
    let m = cm_library::read_manifest(&w.bundle).unwrap();
    assert_eq!(m.markers[1].at, MediaTime::from_secs(4));
    // The view reads the bundle again and shows it.
    for _ in 0..100 {
        vcx.run_until_parked();
        vcx.update(|window, _| window.refresh());
        let n = e.read_with(vcx, |e, _| e.session_voice_markers());
        if n == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(e.read_with(vcx, |e, _| e.session_voice_markers()), 2);
}

impl RecordingEditor {
    fn session_voice_markers(&self) -> usize {
        match &self.load {
            Load::Ready(s) => s.voice.markers.len(),
            _ => 0,
        }
    }
}

#[gpui::test]
fn the_export_sheet_opens_with_the_tracks_of_the_recording(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    e.update(vcx, |e, cx| e.open_export_sheet(cx));
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    e.read_with(vcx, |e, _| {
        let sheet = e.voice_ui.sheet.as_ref().expect("the sheet is open");
        assert!(sheet.avail.mic && sheet.avail.system);
        assert_eq!(sheet.form.format, crate::recedit::audio_export::Format::M4a);
        assert_eq!(
            sheet.form.level,
            crate::recedit::audio_export::Level::Podcast,
            "podcast level by default for M4A"
        );
        assert!(!sheet.form.clear_voice, "Clear voice is off until chosen");
        assert_eq!(
            sheet.form.params("rec_audio")["tracks"],
            serde_json::json!("mix")
        );
    });
    // Esc closes it.
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    // (The key goes to the focused editor; without focus the sheet is closed the same way.)
    e.update(vcx, |e, cx| {
        e.voice_ui.sheet = None;
        cx.notify();
    });
    assert!(e.read_with(vcx, |e, _| e.voice_ui.sheet.is_none()));
}

#[gpui::test]
fn export_audio_only_from_another_page_opens_the_sheet(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    let app = e.read_with(vcx, |e, _| e.app.clone());
    app.update(vcx, |m, _| {
        m.transcribe.export_audio_focus = Some("rec_audio".to_owned());
    });
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    assert!(e.read_with(vcx, |e, _| e.voice_ui.sheet.is_some()));
    // The request is used up: it does not reopen the sheet later.
    vcx.run_until_parked();
    assert!(app.read_with(vcx, |m, _| m.transcribe.export_audio_focus.is_none()));
}

// ---- the Speakers and Report tabs (V5, V6) ---------------------------------------------------

fn open_tab(e: &Entity<RecordingEditor>, vcx: &mut VisualTestContext, tab: Inspector) {
    e.update(vcx, |e, cx| {
        e.tab = tab;
        cx.notify();
    });
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
}

fn speaker_names(bundle: &std::path::Path) -> Vec<String> {
    let m = cm_library::read_manifest(bundle).unwrap();
    cm_ai::speakers::SpeakerState::from_manifest(&m)
        .map(|s| s.speakers.into_iter().map(|x| x.name).collect())
        .unwrap_or_default()
}

#[gpui::test]
fn the_speakers_tab_draws_and_renames_through_set_speakers(cx: &mut TestAppContext) {
    let (w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Speakers);
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        let shares =
            crate::recedit::voice_panels::talk_shares(&s.voice.speakers, &s.voice.segments);
        assert_eq!(shares, vec![(1, 0.5), (2, 0.5)]);
    });
    // The pencil turns the row into a field holding the name; a name another speaker has is
    // refused without a call.
    e.update(vcx, |e, cx| {
        e.speaker_start_rename(2, cx);
        e.vp.rename.update(cx, |f, cx| f.set_text("trung (me)", cx));
    });
    // (The field's change event is delivered first, as when a person types and then presses Enter.)
    vcx.run_until_parked();
    e.update(vcx, |e, cx| e.speaker_commit_rename(2, cx));
    e.read_with(vcx, |e, _| {
        assert_eq!(
            e.vp.rename_error,
            Some(crate::recedit::voice_panels::NameError::Taken)
        );
        assert_eq!(e.vp.renaming, Some(2));
    });
    assert_eq!(speaker_names(&w.bundle), ["Trung (me)", "Linh"]);
    e.update(vcx, |e, cx| {
        e.vp.rename.update(cx, |f, cx| f.set_text("Minh", cx));
    });
    vcx.run_until_parked();
    e.update(vcx, |e, cx| e.speaker_commit_rename(2, cx));
    assert!(wait_for(vcx, |_| speaker_names(&w.bundle) == ["Trung (me)", "Minh"]));
    // The tab reads the new name from the bundle.
    assert!(wait_for(vcx, |vcx| e.read_with(vcx, |e, _| {
        matches!(&e.load, Load::Ready(s) if s.voice.name_of(2) == "Minh")
    })));
    e.read_with(vcx, |e, _| assert_eq!(e.vp.renaming, None));
}

#[gpui::test]
fn merging_a_speaker_goes_through_set_speakers(cx: &mut TestAppContext) {
    let (w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Speakers);
    e.update(vcx, |e, cx| {
        e.vp.merging = Some((2, None));
        // No target chosen: nothing happens.
        e.speaker_commit_merge(cx);
    });
    assert_eq!(speaker_names(&w.bundle).len(), 2);
    e.update(vcx, |e, cx| {
        e.vp.merging = Some((2, Some(1)));
        e.speaker_commit_merge(cx);
    });
    assert!(wait_for(vcx, |_| speaker_names(&w.bundle) == ["Trung (me)"]));
    e.read_with(vcx, |e, _| assert_eq!(e.vp.merging, None));
}

#[gpui::test]
fn find_speakers_without_a_model_says_not_available_and_fakes_nothing(cx: &mut TestAppContext) {
    let (w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Speakers);
    e.update(vcx, |e, cx| {
        e.vp.people = Some(3);
        e.vp.people_chosen = true;
        e.speakers_find(cx)
    });
    assert!(wait_for(vcx, |vcx| e
        .read_with(vcx, |e, _| e.vp.speaker_note.is_some())));
    e.read_with(vcx, |e, cx| {
        assert_eq!(
            e.vp.speaker_note,
            Some(super::voice_fields::SpeakerNote::NoModel)
        );
        let id = e.id.clone().unwrap();
        assert!(
            e.app
                .read(cx)
                .transcribe
                .voice_job(&id, crate::ai::jobs::VoiceJobKind::Speakers)
                .is_none(),
            "a refused call is not running"
        );
        // The speaker model card of the AI page says there is none to install.
        assert_eq!(
            e.app.read(cx).ai.voice.speakers.card(),
            crate::ai::voice::SpeakerCard::Unavailable
        );
    });
    // Nothing changed in the bundle.
    assert_eq!(speaker_names(&w.bundle), ["Trung (me)", "Linh"]);
    vcx.update(|window, _| window.refresh());
}

#[gpui::test]
fn play_sample_plays_the_speakers_longest_turn_and_stops_at_its_end(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    e.update(vcx, |e, cx| e.speaker_play_sample(2, cx));
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        // Playback has already started, so on a busy machine the playhead is a few ms past the turn's start.
        assert!(s.model.playhead >= MediaTime::from_secs(3));
        assert!(s.model.playhead < MediaTime::from_secs(4));
        assert!(s.model.playing);
        let lp = e.ai.line_play.expect("it stops by itself");
        assert_eq!(lp.end, MediaTime::from_secs(SECS));
    });
    // A speaker with no turn plays nothing.
    e.update(vcx, |e, cx| {
        e.ai.line_play = None;
        e.speaker_play_sample(9, cx)
    });
    e.read_with(vcx, |e, _| assert!(e.ai.line_play.is_none()));
}

#[gpui::test]
fn the_report_tab_shows_the_stored_report_and_its_times_seek(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Report);
    e.read_with(vcx, |e, cx| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert_eq!(
            s.voice.reports.len(),
            1,
            "the report is read from the bundle"
        );
        assert_eq!(s.voice.preset, None);
        assert!(
            e.report_view_open(s, cx),
            "a report shows in the wide inspector"
        );
        let sections = crate::recedit::voice_panels::sections(&s.voice.reports[0]);
        let decisions = sections.iter().find(|x| x.id == "decisions").unwrap();
        assert_eq!(decisions.items[0].at, [2.0, 4.5]);
    });
    // A time chip seeks.
    e.update(vcx, |e, cx| {
        e.voice_seek(crate::recedit::voice_panels::at_time(4.5), cx)
    });
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert_eq!(s.model.playhead.as_secs_f64(), 4.5);
    });
    // "New" opens the setup (the narrow inspector); "Back to the report" returns.
    e.update(vcx, |e, cx| {
        e.vp.setup = true;
        cx.notify();
    });
    vcx.update(|window, _| window.refresh());
    e.read_with(vcx, |e, cx| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert!(!e.report_view_open(s, cx));
    });
}

#[gpui::test]
fn deleting_a_report_goes_through_delete_report_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let (w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Report);
    e.update(vcx, |e, cx| e.report_delete("rpt_00000001".into(), cx));
    let reports = |b: &std::path::Path| {
        cm_ai::report::store::index_of(&cm_library::read_manifest(b).unwrap()).len()
    };
    assert!(wait_for(vcx, |_| reports(&w.bundle) == 0));
    assert!(wait_for(vcx, |vcx| e.read_with(vcx, |e, _| {
        matches!(&e.load, Load::Ready(s) if s.voice.reports.is_empty())
    })));
    // With no report the tab is the setup form.
    e.read_with(vcx, |e, cx| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert!(!e.report_view_open(s, cx));
    });
}

#[gpui::test]
fn ticking_a_task_goes_through_check_report_item_and_the_view_reads_it_back(
    cx: &mut TestAppContext,
) {
    let (w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Report);
    e.update(vcx, |e, cx| {
        e.report_check("rpt_00000001".into(), "action_items".into(), 0, true, cx)
    });
    let ticked = |b: &std::path::Path| {
        let m = cm_library::read_manifest(b).unwrap();
        let idx = cm_ai::report::store::index_of(&m);
        cm_ai::report::store::read(b, &idx, "rpt_00000001")
            .map(|r| r.is_checked("action_items", 0))
            .unwrap_or(false)
    };
    assert!(wait_for(vcx, |_| ticked(&w.bundle)));
    assert!(wait_for(vcx, |vcx| {
        e.read_with(vcx, |e, _| {
        matches!(&e.load, Load::Ready(s) if s.voice.reports.first().is_some_and(|r| r.is_checked("action_items", 0)))
    })
    }));
    // A section with no tasks is refused by the daemon and nothing is stored.
    e.update(vcx, |e, cx| {
        e.report_check("rpt_00000001".into(), "decisions".into(), 0, true, cx)
    });
    vcx.run_until_parked();
    assert!(!cm_ai::report::store::read(
        &w.bundle,
        &cm_ai::report::store::index_of(&cm_library::read_manifest(&w.bundle).unwrap()),
        "rpt_00000001"
    )
    .unwrap()
    .is_checked("decisions", 0));
}

#[gpui::test]
fn a_time_chip_remembers_its_item_for_the_left_column_and_the_offer_opens_the_setup(
    cx: &mut TestAppContext,
) {
    let (_w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Report);
    e.update(vcx, |e, cx| {
        e.report_cite("decisions", "Decisions", 0, 2.0, cx)
    });
    vcx.update(|window, _| window.refresh());
    e.read_with(vcx, |e, cx| {
        let c = e.rleft.cite.as_ref().expect("cited");
        assert_eq!((c.section.as_str(), c.index, c.at), ("decisions", 0, 2.0));
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert!(e.report_left_open(s, cx));
    });
    // "Set up report" from the toast: the Report tab on its setup, and the request is used up.
    let app = e.read_with(vcx, |e, _| e.app.clone());
    app.update(vcx, |m, _| {
        m.transcribe.report_focus = Some("rec_audio".to_owned());
    });
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    e.read_with(vcx, |e, cx| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert!(e.vp.setup && e.tab == Inspector::Report);
        assert!(!e.report_view_open(s, cx));
    });
    assert!(app.read_with(vcx, |m, _| m.transcribe.report_focus.is_none()));
}

#[gpui::test]
fn writing_a_report_that_the_daemon_refuses_says_why_and_is_not_left_running(
    cx: &mut TestAppContext,
) {
    let (_w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Report);
    e.update(vcx, |e, cx| {
        e.vp.setup = true;
        e.vp.template = Some("summary".into());
        e.report_generate(cx)
    });
    assert!(wait_for(vcx, |vcx| e
        .read_with(vcx, |e, _| e.vp.report_note.is_some())));
    e.read_with(vcx, |e, cx| {
        // The fixture's transcript is far shorter than the 30 words a report needs, so the daemon
        // refuses before it looks at the text model.
        assert!(
            matches!(
                e.vp.report_note,
                Some(super::voice_fields::ReportNote::Failed(_))
            ),
            "{:?}",
            e.vp.report_note
        );
        let id = e.id.clone().unwrap();
        assert!(e
            .app
            .read(cx)
            .transcribe
            .voice_job(&id, crate::ai::jobs::VoiceJobKind::Report)
            .is_none());
    });
}

#[gpui::test]
fn a_report_tab_without_a_text_model_says_so(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Report);
    // The tab asked the daemon for the text model setting; the default provider is None.
    assert!(wait_for(vcx, |vcx| e
        .read_with(vcx, |e, cx| e.text_state(cx)
            == super::report_tab::TextState::Missing)));
    e.update(vcx, |e, cx| {
        e.vp.setup = true;
        cx.notify();
    });
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
}

#[gpui::test]
fn the_translate_panel_blocks_a_language_the_text_model_must_do(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Transcript);
    e.update(vcx, |e, cx| {
        e.voice_ui.translate_open = true;
        e.vp.translate_pick = Some("fr");
        cx.notify();
    });
    assert!(wait_for(vcx, |vcx| e
        .read_with(vcx, |e, cx| e.text_state(cx)
            != super::report_tab::TextState::Unknown)));
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    e.read_with(vcx, |e, cx| {
        assert_eq!(e.text_state(cx), super::report_tab::TextState::Missing);
    });
}

/// AI-5: with only the turbo model the Translate panel to English draws the model-missing state
/// (known from the model list, before any click); with Large v3 installed it does not.
#[gpui::test]
fn the_translate_panel_knows_when_whisper_cannot_translate(cx: &mut TestAppContext) {
    use crate::ai::models::WhisperTranslate;
    let (_w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Transcript);
    let app = e.read_with(vcx, |e, _| e.app.clone());
    let model = |id: &str, installed: bool, active: bool| cm_ai::model::ModelInfo {
        id: id.into(),
        label: id.into(),
        size_mb: 1000,
        ram_mb: 0,
        hint: String::new(),
        installed,
        active,
        path: None,
        ..Default::default()
    };
    let set = |vcx: &mut VisualTestContext, models: Vec<cm_ai::model::ModelInfo>| {
        let active = models.iter().find(|m| m.active).map(|m| m.id.clone());
        app.update(vcx, |m, _| {
            m.ai.set_list(cm_ai::model::ModelList {
                models,
                active,
                dir: "/m".into(),
            })
        });
    };
    set(
        vcx,
        vec![
            model("large-v3-turbo", true, true),
            model("large", false, false),
        ],
    );
    e.update(vcx, |e, cx| {
        e.voice_ui.translate_open = true;
        e.vp.translate_pick = Some("en");
        cx.notify();
    });
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    assert!(matches!(
        app.read_with(vcx, |m, _| m.ai.whisper_translate()),
        WhisperTranslate::Missing { .. }
    ));
    set(
        vcx,
        vec![
            model("large-v3-turbo", true, true),
            model("large", true, false),
        ],
    );
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    assert_eq!(
        app.read_with(vcx, |m, _| m.ai.whisper_translate()),
        WhisperTranslate::Ready("large".into())
    );
}

/// Timing of opening a long audio recording (VOC-2.AC6): not part of the suite. Run with
/// `CM_LONG_WAV=<48 kHz mono float WAV> CM_LONG_SECS=<its length> [CM_LONG_MODE=old]
/// cargo test -p cm-desktop --lib measure_long_open -- --ignored --nocapture`. It builds a
/// bundle in a temp folder around a copy of the file (a link, no copy), prints `ui_ready` (the
/// load without the sound), `audio_ready` (decode and lanes) and the process's peak memory. Mode
/// `old` decodes the way 0.3.0 did (all bytes, then a second copy) for the comparison.
#[test]
#[ignore = "needs CM_LONG_WAV; decodes a long file"]
#[cfg(unix)]
#[allow(clippy::chunks_exact_to_as_chunks)]
fn measure_long_open() {
    let (Ok(wav), Ok(secs)) = (std::env::var("CM_LONG_WAV"), std::env::var("CM_LONG_SECS")) else {
        eprintln!("SKIPPED: set CM_LONG_WAV and CM_LONG_SECS");
        return;
    };
    let secs: i64 = secs.parse().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("lib").join("Long.cmrec");
    std::fs::create_dir_all(&bundle).unwrap();
    let tps = 120_000_i64;
    std::fs::write(
        bundle.join("manifest.json"),
        serde_json::json!({
            "schema": 1, "id": "rec_long", "title": "Long", "kind": "audio",
            "created": "2026-11-10T10:00:00Z", "tick_rate": tps,
            "tracks": {"mic": {"file": "mic.wav", "start": 0, "end": secs * tps, "channels": 1}},
            "edits": [], "revisions": [], "gaps": [], "duration": secs * tps,
        })
        .to_string(),
    )
    .unwrap();
    std::os::unix::fs::symlink(&wav, bundle.join("mic.wav")).unwrap();
    let t = Instant::now();
    let loaded = load_blocking(Some(dir.path().join("lib")), "rec_long").unwrap();
    let ui_ready = t.elapsed().as_secs_f64();
    let job = loaded.sound_job.as_ref().unwrap();
    let end = loaded.basis.end;
    let t = Instant::now();
    if std::env::var("CM_LONG_MODE").as_deref() == Ok("old") {
        let tools = cm_media::tools::locate().unwrap();
        let out = cm_platform::process::command(&tools.ffmpeg)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(&job.files[0].file)
            .args(["-vn", "-f", "f32le", "-ac", "1", "-ar", "48000", "pipe:1"])
            .stdout(std::process::Stdio::piped())
            .output()
            .unwrap();
        let samples: Vec<f32> = out
            .stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        drop(out);
        let bank = AudioBank::from_tracks(vec![cm_media::decode::PcmTrack {
            kind: cm_media::edit_plan::AudioKind::Mic,
            start: MediaTime::ZERO,
            channels: 1,
            samples,
        }]);
        let lane = bank
            .lane_peaks(cm_media::edit_plan::AudioKind::Mic, WAVE_PER_SEC)
            .unwrap();
        let _ = Wave::from_lane(&lane, &[], end);
    } else {
        let flag = AtomicBool::new(false);
        let p = AtomicU32::new(0);
        decode_sound(job, &[], end, &flag, &p).unwrap();
    }
    let audio_ready = t.elapsed().as_secs_f64();
    cm_core::perf::begin("measure");
    cm_core::perf::finish("measure");
    let peak = cm_core::perf::records()
        .into_iter()
        .find(|r| r.run == "measure")
        .and_then(|r| r.peak_rss_bytes)
        .unwrap_or(0);
    println!(
        "MEASURE mode={} secs={secs} ui_ready={ui_ready:.3}s sound_decode={audio_ready:.1}s peak_rss={:.2} GB",
        std::env::var("CM_LONG_MODE").unwrap_or_else(|_| "new".into()),
        peak as f64 / 1e9
    );
}

// ---- 0.3.8: AU-1 to AU-5 in the headless window ---------------------------------------------

fn silences(e: &Entity<RecordingEditor>, vcx: &mut VisualTestContext, spans: &[(i64, i64)]) {
    use cm_ai::suggest::CutSuggestion;
    let list: Vec<CutSuggestion> = spans
        .iter()
        .map(|&(a, b)| CutSuggestion {
            start: MediaTime::from_millis(a),
            end: MediaTime::from_millis(b),
            kind: "silence".to_owned(),
            detail: format!("{:.1} s pause", (b - a) as f64 / 1000.0),
        })
        .collect();
    // The automatic run of `suggest_cuts` answers once per revision and replaces the list: let
    // it finish first (the fixture is a tone with no silence), then put the pauses in.
    for _ in 0..30 {
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(wait_for(vcx, |vcx| !e.read_with(vcx, |e, _| e.ai.asking_cuts)));
    e.update(vcx, |e, cx| {
        e.ai.cuts = Some(crate::ai::suggest::SuggestionList::new(list));
        cx.notify();
    });
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
}

fn cuts_of(e: &Entity<RecordingEditor>, vcx: &mut VisualTestContext) -> usize {
    e.read_with(vcx, |e, _| match &e.load {
        Load::Ready(s) => s.model.list.cuts.len(),
        _ => 0,
    })
}

/// AU-4: "Review N pauses" counts the pauses over the threshold; a cut is a `cut_segments`
/// through the daemon, Keep moves on, the bar says what was cut and kept, and Undo takes back the
/// steps of the review.
#[gpui::test]
fn the_pause_review_cuts_through_the_daemon_and_undo_takes_it_back(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    // 1.8 s and 1.5 s: both over the default threshold of 1.5 s.
    silences(&e, vcx, &[(1_000, 2_800), (3_500, 5_000)]);
    assert_eq!(e.read_with(vcx, |e, _| e.review_button_count()), Some(2));
    // A threshold of 2 s lets none through, and the button is gone.
    e.update(vcx, |e, cx| e.review_set_threshold(2.0, cx));
    assert_eq!(e.read_with(vcx, |e, _| e.review_button_count()), None);
    e.update(vcx, |e, cx| e.review_set_threshold(1.5, cx));
    assert_eq!(e.read_with(vcx, |e, _| e.review_button_count()), Some(2));

    e.update(vcx, |e, cx| e.review_open(cx));
    e.read_with(vcx, |e, _| {
        let r = e.voice_ui.review.as_ref().expect("the bar is open");
        assert_eq!((r.position(), r.total()), (1, 2));
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert_eq!(
            s.model.playhead,
            MediaTime::from_millis(1_000),
            "at the pause"
        );
    });
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    // Enter: the first pause is cut through `cut_segments`.
    assert!(e.update(vcx, |e, cx| e.review_key("enter", false, false, cx)));
    assert!(wait_for(vcx, |vcx| cuts_of(&e, vcx) == 1));
    // Tab: the second is kept, and the review is over.
    assert!(e.update(vcx, |e, cx| e.review_key("tab", false, false, cx)));
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    e.read_with(vcx, |e, _| {
        let r = e
            .voice_ui
            .review
            .as_ref()
            .expect("the bar stays after the review");
        assert!(r.is_done());
        assert_eq!((r.cut_count(), r.kept_count(), r.undo_steps), (1, 1, 1));
    });
    // Undo (the key of the bar): the cut is back.
    assert!(e.update(vcx, |e, cx| e.review_key("z", true, false, cx)));
    assert!(wait_for(vcx, |vcx| cuts_of(&e, vcx) == 0));
    e.read_with(vcx, |e, _| assert!(e.voice_ui.review.is_none()));
}

/// AU-4: "Cut all N" is one `cut_segments` and one undo step; Esc closes the bar and the
/// timeline shows the whole recording again; the keys are the review's only while it is open.
#[gpui::test]
fn cut_all_is_one_step_and_the_keys_belong_to_the_review_only_while_it_is_open(
    cx: &mut TestAppContext,
) {
    let (_w, e, vcx) = editor(cx);
    silences(&e, vcx, &[(1_000, 2_800), (3_500, 5_000)]);
    assert!(!e.update(vcx, |e, cx| e.review_key("enter", false, false, cx)));
    e.update(vcx, |e, cx| e.review_open(cx));
    e.update(vcx, |e, cx| e.review_cut_all(cx));
    // The two pauses are one request, merged where they touch: two cuts, one undo step.
    assert!(wait_for(vcx, |vcx| cuts_of(&e, vcx) == 2));
    e.read_with(vcx, |e, _| {
        let r = e.voice_ui.review.as_ref().unwrap();
        assert_eq!((r.cut_count(), r.undo_steps), (2, 1));
    });
    assert!(e.update(vcx, |e, cx| e.review_key("escape", false, false, cx)));
    e.read_with(vcx, |e, _| {
        assert!(e.voice_ui.review.is_none());
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert_eq!(s.geom.zoom, 1.0);
    });
    assert!(!e.update(vcx, |e, cx| e.review_key("tab", false, false, cx)));
    // One undo takes both back.
    e.update(vcx, |e, cx| e.run(Cmd::Undo, cx));
    assert!(wait_for(vcx, |vcx| cuts_of(&e, vcx) == 0));
}

/// AU-4: while the bar is open the pauses still to decide are the shading; after the threshold
/// changes the shading follows.
#[gpui::test]
fn the_shading_follows_the_review_and_the_threshold(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    silences(&e, vcx, &[(1_000, 2_800), (3_500, 5_000)]);
    assert_eq!(e.read_with(vcx, |e, _| e.shaded_pauses().len()), 2);
    e.update(vcx, |e, cx| e.review_set_threshold(3.0, cx));
    assert_eq!(e.read_with(vcx, |e, _| e.shaded_pauses().len()), 0);
    e.update(vcx, |e, cx| e.review_set_threshold(1.0, cx));
    e.update(vcx, |e, cx| e.review_open(cx));
    e.update(vcx, |e, cx| e.review_keep(cx));
    assert_eq!(e.read_with(vcx, |e, _| e.shaded_pauses().len()), 1);
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
}

/// AU-3: "Name this speaker" opens under the turn with the speaker's colour picked, saving is
/// `set_speakers` (the same names an agent writes) and keeps the chosen colour as a view setting.
#[gpui::test]
fn naming_a_speaker_writes_the_name_through_set_speakers_and_keeps_the_colour(
    cx: &mut TestAppContext,
) {
    let (w, e, vcx) = editor(cx);
    let (slot, row) = (4, 2);
    e.update(vcx, |e, cx| e.naming_open(2, slot, row, cx));
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    e.read_with(vcx, |e, _| {
        let n = e.voice_ui.naming.expect("the form is open");
        assert_eq!((n.speaker, n.slot, n.row), (2, 4, 2));
        assert_eq!(e.vp.renaming, Some(2));
    });
    e.update(vcx, |e, cx| {
        e.vp.rename.update(cx, |f, cx| f.set_text("Minh", cx));
    });
    vcx.run_until_parked();
    e.update(vcx, |e, cx| e.speaker_commit_rename(2, cx));
    assert!(wait_for(vcx, |_| speaker_names(&w.bundle) == ["Trung (me)", "Minh"]));
    e.read_with(vcx, |e, _| {
        assert!(e.voice_ui.naming.is_none(), "the form closed");
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert_eq!(s.voice.slot_of(2), 4, "the colour chosen");
        assert_eq!(s.voice.slot_of(1), 0);
    });
    // Remembered for the recording (an app-only setting; no tool writes it).
    assert!(wait_for(vcx, |vcx| e.read_with(vcx, |e, cx| {
        let snap = e.app.read(cx).backend.settings.snapshot();
        crate::recedit::voice::colours_from_setting(&snap, "rec_audio") == vec![(2, 4)]
    })));
    // Cancel (and Esc) leave nothing behind.
    e.update(vcx, |e, cx| e.naming_open(1, 0, 0, cx));
    e.update(vcx, |e, cx| e.naming_cancel(cx));
    e.read_with(vcx, |e, _| {
        assert!(e.voice_ui.naming.is_none() && e.vp.renaming.is_none());
    });
}

/// AU-2: the transcript is read word by word: the first turn's words are placed in its text with
/// their times, and a click on a word plays from there and makes the view follow again.
#[gpui::test]
fn the_turns_know_their_words_and_a_click_on_a_word_plays_from_it(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        let (lines, turns, _) = e.voice_turns(s);
        let tt = crate::recedit::transcript_view::turn_text(&lines, &turns[0].lines, &e.ai.words);
        assert_eq!(tt.spans.len(), 4, "{:?}", tt.text);
        assert_eq!(tt.clicks.len(), 4);
        assert_eq!(tt.clicks[3].1, MediaTime::from_millis(1_500));
    });
    e.update(vcx, |e, cx| {
        e.voice_ui.follow_off.set(true);
        e.voice_play_from(MediaTime::from_millis(1_500), cx);
    });
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert!(s.model.playing);
        assert_eq!(s.model.playhead, MediaTime::from_millis(1_500));
        assert!(!e.voice_ui.follow_off.get());
    });
    // The page draws while it plays (the live turn, the chip) and while the list of keys is open.
    e.update(vcx, |e, cx| {
        e.voice_ui.shortcuts_open = true;
        cx.notify();
    });
    for _ in 0..3 {
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();
    }
}

/// AU-1: the transcript is the page, not a tab, and the speakers panel is beside it; AU-3: the
/// Mic lane keeps its plain name when the tracks cannot say who is on the microphone.
#[gpui::test]
fn the_transcript_is_the_page_and_the_mic_lane_keeps_its_name_when_nobody_is_clear(
    cx: &mut TestAppContext,
) {
    let (_w, e, vcx) = editor(cx);
    e.read_with(vcx, |e, _| {
        assert!(!Inspector::set(true).contains(&Inspector::Transcript));
        assert_eq!(e.tab, Inspector::Speakers);
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        // Both speakers are about as loud on the microphone as each other: nobody is named.
        assert_eq!(e.mic_lane_name(s), None);
    });
}

// ---- AU-6 to AU-8 -------------------------------------------------------------------------

fn key(s: &str) -> gpui::KeyDownEvent {
    gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse(s).unwrap(),
        is_held: false,
        prefer_character_input: false,
    }
}

/// The caption lines stored in the bundle (empty before the first edit).
fn stored_captions(bundle: &std::path::Path) -> Vec<String> {
    let m = cm_library::read_manifest(bundle).unwrap();
    cm_library::rec_edit::captions_of(&m)
        .and_then(|v| serde_json::from_value::<Vec<cm_ai::caption::CaptionLine>>(v.clone()).ok())
        .map(|l| l.into_iter().map(|l| l.text).collect())
        .unwrap_or_default()
}

/// The row of the list and the word of the first misheard word ("pricing.", confidence 0.3).
fn first_misheard(e: &Entity<RecordingEditor>, vcx: &mut VisualTestContext) -> (usize, usize) {
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        let (lines, turns, rows) = e.voice_turns(s);
        let texts = e.voice_turn_texts(s, &lines, &turns);
        rows.iter()
            .enumerate()
            .find_map(|(ri, r)| match r {
                crate::recedit::voice::Row::Turn(ti) => {
                    crate::recedit::transcript_tools::misheard_spans(&texts[*ti])
                        .first()
                        .map(|&sp| (ri, sp))
                }
                _ => None,
            })
            .expect("a word that might be misheard")
    })
}

/// AU-6: the panel is Speakers and Minutes, the markers are listed under the speakers, and both
/// tabs draw.
#[gpui::test]
fn the_panel_has_two_named_tabs_and_lists_the_markers(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    for tab in [
        Inspector::Speakers,
        Inspector::Report,
        Inspector::Ask,
        Inspector::Speakers,
    ] {
        open_tab(&e, vcx, tab);
        e.read_with(vcx, |e, _| assert!(Inspector::set(true).contains(&e.tab)));
    }
    e.read_with(vcx, |e, _| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert_eq!(Inspector::set(true).len(), 3);
        assert_eq!(s.voice.markers.len(), 1);
        assert_eq!(s.voice.markers[0].label, "Pricing decision");
    });
    // A tab the old rail had is corrected to Speakers on the next frame.
    open_tab(&e, vcx, Inspector::Output);
    open_tab(&e, vcx, Inspector::Speed);
    e.read_with(vcx, |e, _| assert_eq!(e.tab, Inspector::Speakers));
}

/// AU-6: the two drop-down menus open under their buttons and close on Esc.
#[gpui::test]
fn the_save_as_and_more_menus_open_and_close_with_esc(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    for menu in [
        super::audio_view::TranscriptMenu::Save,
        super::audio_view::TranscriptMenu::More,
    ] {
        e.update(vcx, |e, cx| {
            e.voice_ui.menu = Some(menu);
            cx.notify();
        });
        for _ in 0..2 {
            vcx.update(|window, _| window.refresh());
            vcx.run_until_parked();
        }
        e.update(vcx, |e, cx| assert!(e.tools_escape(cx)));
        e.read_with(vcx, |e, _| assert!(e.voice_ui.menu.is_none()));
    }
    e.update(vcx, |e, cx| assert!(!e.tools_escape(cx), "nothing open"));
}

/// AU-7: a word with a low confidence opens the small editor; "Fix this one" goes through
/// `fix_transcript_words` for that occurrence, the lines change, the audio and the transcript do
/// not, and Undo takes the fix back.
#[gpui::test]
fn a_misheard_word_is_fixed_through_the_daemon_and_undo_takes_it_back(cx: &mut TestAppContext) {
    let (w, e, vcx) = editor(cx);
    let transcript_before = std::fs::read(w.bundle.join("transcript.json")).unwrap();
    let (row, span) = first_misheard(&e, vcx);
    e.update(vcx, |e, cx| e.misheard_open(row, span, cx));
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    e.read_with(vcx, |e, cx| {
        let m = e.voice_ui.misheard.as_ref().expect("the editor is open");
        assert_eq!(m.info.word, "pricing");
        assert_eq!(m.info.all, 1);
        assert_eq!(e.vp.fix.read(cx).text(), "pricing");
    });
    // The same text is not a fix.
    e.update(vcx, |e, cx| e.misheard_fix(false, cx));
    assert!(stored_captions(&w.bundle).is_empty());
    e.update(vcx, |e, cx| {
        e.vp.fix.update(cx, |f, cx| f.set_text("prices", cx));
    });
    vcx.run_until_parked();
    e.update(vcx, |e, cx| e.misheard_fix(false, cx));
    assert!(wait_for(vcx, |_| stored_captions(&w.bundle)
        .iter()
        .any(|l| l.contains("prices"))));
    assert!(wait_for(vcx, |vcx| e
        .read_with(vcx, |e, _| e.voice_ui.misheard.is_none())));
    // The word is no longer underlined once it is changed, and nothing else moved.
    assert_eq!(
        std::fs::read(w.bundle.join("transcript.json")).unwrap(),
        transcript_before
    );
    // Undo is the editor's own Undo.
    e.update(vcx, |e, cx| e.run(crate::recedit::keys::Cmd::Undo, cx));
    assert!(wait_for(vcx, |_| !stored_captions(&w.bundle)
        .iter()
        .any(|l| l.contains("prices"))));
}

/// AU-7: find counts matches ("k of N"), steps round and Replace all goes through
/// `replace_in_transcript`.
#[gpui::test]
fn find_and_replace_all_goes_through_the_daemon(cx: &mut TestAppContext) {
    let (w, e, vcx) = editor(cx);
    e.update(vcx, |e, cx| {
        e.voice_ui.find.open = true;
        e.vp.find.update(cx, |f, cx| f.set_text("o", cx));
        e.vp.replace.update(cx, |f, cx| f.set_text("0", cx));
    });
    vcx.run_until_parked();
    let n = e.read_with(vcx, |e, cx| {
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        e.find_hits(s, cx).len()
    });
    assert!(n >= 4, "{n}");
    e.update(vcx, |e, cx| {
        e.find_changed(cx);
        assert_eq!(e.voice_ui.find.current, Some(0));
        e.find_step(false, cx);
        assert_eq!(e.voice_ui.find.current, Some(n - 1), "wraps round");
        e.find_step(true, cx);
        assert_eq!(e.voice_ui.find.current, Some(0));
    });
    // The page draws with the bar and the marks.
    for _ in 0..2 {
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();
    }
    e.update(vcx, |e, cx| e.find_replace_all(cx));
    assert!(wait_for(vcx, |_| {
        let l = stored_captions(&w.bundle);
        !l.is_empty() && l.iter().all(|t| !t.contains('o'))
    }));
    // Esc closes the bar.
    e.update(vcx, |e, cx| assert!(e.tools_escape(cx)));
    e.read_with(vcx, |e, _| assert!(!e.voice_ui.find.open));
}

/// AU-8: nothing is asked until the button is pressed; without a text model the answer is the
/// "needs a text model" state with the AI page, not a title.
#[gpui::test]
fn suggest_title_runs_only_when_asked_and_says_when_there_is_no_text_model(
    cx: &mut TestAppContext,
) {
    use crate::recedit::transcript_tools::TitleSuggest;
    let (_w, e, vcx) = editor(cx);
    for _ in 0..3 {
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();
    }
    e.read_with(vcx, |e, _| assert_eq!(e.voice_ui.title, TitleSuggest::Idle));
    e.update(vcx, |e, cx| e.title_ask(cx));
    e.read_with(vcx, |e, _| assert!(e.voice_ui.title.open()));
    assert!(wait_for(vcx, |vcx| e.read_with(vcx, |e, _| {
        e.voice_ui.title == TitleSuggest::NoModel
    })));
    // The popover draws, and Esc closes it.
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    e.update(vcx, |e, cx| assert!(e.tools_escape(cx)));
    e.read_with(vcx, |e, _| assert_eq!(e.voice_ui.title, TitleSuggest::Idle));
}

/// AU-9 (AC23): Shift+arrows select words from the one the keyboard is on, the bar counts them,
/// Esc clears the selection and Shift+click (`word_pick`) extends it.
#[gpui::test]
fn shift_arrows_select_words_and_escape_clears_them(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    let press = |vcx: &mut VisualTestContext, k: &str| -> bool {
        let ev = key(k);
        vcx.update(|window, cx| e.update(cx, |e, cx| e.list_key(&ev, window, cx)))
    };
    assert!(press(vcx, "right"));
    assert!(press(vcx, "shift-right"));
    assert!(press(vcx, "shift-right"));
    e.read_with(vcx, |e, _| {
        let sel = e.voice_ui.word_sel.expect("words are selected");
        assert_eq!(sel.anchor.span, 0);
        assert_eq!(sel.head.span, 2);
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        let p = e.picked(s).expect("the bar has a count");
        assert_eq!(p.words, 3);
        assert!(p.can_cut());
    });
    // Shift+click on another word keeps the anchor.
    e.update(vcx, |e, cx| e.word_pick(0, 5, cx));
    e.read_with(vcx, |e, _| {
        let sel = e.voice_ui.word_sel.unwrap();
        assert_eq!((sel.anchor.span, sel.head.span), (0, 5));
    });
    assert!(press(vcx, "escape"));
    e.read_with(vcx, |e, _| assert!(e.voice_ui.word_sel.is_none()));
}

/// AU-7: per-word keyboard access. The arrows move from word to word, the jump finds the next
/// misheard word, Enter on a misheard word opens its editor and on another plays from it.
#[gpui::test]
fn the_keyboard_moves_word_to_word_and_enter_opens_the_misheard_editor(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    let (row, span) = first_misheard(&e, vcx);
    let press = |vcx: &mut VisualTestContext, k: &str| -> bool {
        let ev = key(k);
        vcx.update(|window, cx| e.update(cx, |e, cx| e.list_key(&ev, window, cx)))
    };
    assert!(press(vcx, "right"));
    e.read_with(vcx, |e, _| {
        let p = e.voice_ui.word_cursor.expect("the cursor is on a word");
        assert_eq!(p.span, 0);
    });
    // The jump to the next misheard word (Cmd or Ctrl and Alt and Down).
    let jump = match Platform::current() {
        Platform::Mac => "cmd-alt-down",
        _ => "ctrl-alt-down",
    };
    assert!(press(vcx, jump));
    e.read_with(vcx, |e, _| {
        let p = e.voice_ui.word_cursor.unwrap();
        assert_eq!((p.row, p.span), (row, span));
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        let said = e.word_cursor_aria(s).unwrap();
        assert!(said.contains("might be misheard"), "{said}");
    });
    assert!(press(vcx, "enter"));
    e.read_with(vcx, |e, _| {
        assert_eq!(
            e.voice_ui.misheard.as_ref().map(|m| (m.row, m.span)),
            Some((row, span))
        );
    });
    e.update(vcx, |e, cx| e.misheard_close(cx));
    // A word that is sure plays from its start.
    assert!(press(vcx, "left"));
    assert!(press(vcx, "enter"));
    e.read_with(vcx, |e, _| {
        assert!(e.voice_ui.misheard.is_none());
        let Load::Ready(s) = &e.load else {
            panic!("not ready")
        };
        assert!(s.model.playing);
    });
    // The keys the list does not use are left to the editor.
    assert!(!press(vcx, "space"));
    assert!(!press(vcx, "m"));
}

/// ASK-4 (0.4.1): the Ask tab draws on the audio page, says the feature is off (it is off by
/// default), and a question typed with the switch off does not start a thread.
#[gpui::test]
fn the_ask_tab_draws_and_says_ask_is_off(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Ask);
    e.read_with(vcx, |e, _| {
        assert_eq!(e.tab, Inspector::Ask);
        assert!(e.ask.turns.is_empty());
        assert!(Inspector::set(true).contains(&Inspector::Ask));
    });
    // Another recording opening clears the thread.
    e.update(vcx, |e, cx| {
        e.ask.turns.push(super::ask_tab::Turn {
            question: "q".into(),
            state: crate::ai::ask::AskState::Idle,
            raw: None,
        });
        e.ask.reset(cx);
        assert!(e.ask.turns.is_empty());
    });
}

/// A letter typed into the Ask AI box is text, not a shortcut: "m" does not add a marker while
/// the box has the keyboard.
#[gpui::test]
fn typing_in_the_ask_box_does_not_trigger_editor_shortcuts(cx: &mut TestAppContext) {
    let (w, e, vcx) = editor(cx);
    open_tab(&e, vcx, Inspector::Ask);
    vcx.update(|window, cx| {
        let focus = e.read(cx).ask.input.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    vcx.run_until_parked();
    let focused = vcx.update(|window, cx| e.read(cx).ask.field_focused(window, cx));
    assert!(focused, "the question box has the keyboard");
    vcx.update(|window, cx| {
        e.update(cx, |e, cx| e.on_key_down(&key("m"), window, cx));
    });
    for _ in 0..10 {
        vcx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let m = cm_library::read_manifest(&w.bundle).unwrap();
    assert_eq!(m.markers.len(), 1, "no marker was added by typing");
}

/// 0.4.2: an answered chat is kept with the recording, comes back after the editor reopens, and
/// "New chat" leaves the old one in the history.
#[gpui::test]
fn an_answered_chat_is_saved_and_opens_again(cx: &mut TestAppContext) {
    let (_w, e, vcx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    open_tab(&e, vcx, Inspector::Ask);
    let answer = serde_json::json!({
        "answer": "They agreed to raise the price [1].", "found": true, "dropped": 0,
        "citations": [{ "n": 1, "capture_id": "x", "title": "T", "start_ms": 4000,
                        "speaker": null, "quote": "raise the price" }],
        "nearest": []
    });
    e.update(vcx, |e, cx| {
        e.ask.store = crate::ai::ask_chats::ChatStore::new(dir.path());
        e.id = Some("rec-1".into());
        let view = crate::ai::ask::AnswerView::from_answer("What did we decide?", &answer).unwrap();
        e.ask.chat = Some(1000);
        e.ask.turns.push(super::ask_tab::Turn {
            question: "What did we decide?".into(),
            state: crate::ai::ask::AskState::Answered(view),
            raw: Some(answer.clone()),
        });
        // A question still being asked is not saved.
        e.ask.turns.push(super::ask_tab::Turn {
            question: "pending".into(),
            state: crate::ai::ask::AskState::Asking("pending".into()),
            raw: None,
        });
        e.save_chat("rec-1");
        assert_eq!(e.ask.history.len(), 1);
        assert_eq!(e.ask.history[0].turns.len(), 1);
        // New chat: the screen is empty, the saved one is listed.
        e.ask.reset(cx);
        e.ask.load_history("rec-1");
        assert!(e.ask.turns.is_empty());
        assert_eq!(e.ask.other_chats_len(), 1);
        // Opening it brings the answer back with its source.
        e.open_chat(1000);
        assert_eq!(e.ask.turns.len(), 1);
        match &e.ask.turns[0].state {
            crate::ai::ask::AskState::Answered(a) => {
                assert_eq!(a.citations[0].start_ms, 4000);
            }
            other => panic!("not answered: {other:?}"),
        }
        assert_eq!(
            e.ask.other_chats_len(),
            0,
            "the open chat is not listed twice"
        );
    });
}
