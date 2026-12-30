//! The recording editor (EDT-1 to EDT-3, DESIGN §5.5): a preview, a transport row, an inspector
//! for speed and background, and a timeline with trim handles, hatched cuts, split markers and
//! speed badges. This file holds the state and the events; `timeline` and `panels` draw.
//!
//! Every edit is a daemon action (`trim`, `cut_segments`, `restore_segments`, `split`,
//! `set_speed`, `set_background`, `undo`, `redo`), sent one at a time; the daemon's answer is the
//! new edit list, so the GUI shows exactly what the CLI and agents would. The logic is in
//! [`crate::recedit`] (unit tested); this is the thin GPUI shell and is **not** covered by tests
//! that look at the screen.

mod ai_cards;
mod ask_tab;
#[cfg(test)]
mod audio_states_tests;
#[cfg(test)]
mod audio_tests;
mod audio_tools;
mod audio_view;
mod caption_panel;
mod export_sheet;
mod panels;
mod pause_bar;
mod player_row;
mod report_left;
pub(crate) use report_tab::template_name as report_template_name;
mod report_tab;
mod speakers_tab;
pub(crate) mod tabs;
mod timeline;
mod transcript_tab;
mod view_cards;
mod voice_fields;

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

use cm_core::MediaTime;
use cm_i18n::{tr, tr_ctx};
use cm_media::decode::AudioBank;
use gpui::{
    div, prelude::*, px, Bounds, Context, Entity, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, Role, ScrollDelta,
    ScrollWheelEvent, SharedString, Window,
};

use crate::backend::Backend;
use crate::flows;
use crate::preview::{default_path, Presenter};
use crate::recedit::audio::AudioEngine;
use crate::recedit::audio_load::{CancelOnDrop, OpenTimes, SoundLoad};
use crate::recedit::captions::{build_track, PreviewCaptions};
use crate::recedit::geom::{self, Geom, Hit};
use crate::recedit::keys::{map_key, Cmd};
use crate::recedit::model::{Basis, EditRequest, EditorModel, Selection};
use crate::recedit::pacer::{Pacer, Tick};
use crate::recedit::render::{PreviewRenderer, RenderRequest, ViewContext, ViewSpec};
use crate::recedit::snap::{self, FrameGrid};
use crate::recedit::source;
use crate::recedit::voice::{VoiceData, Wave};
use crate::recedit::BgSpec;
use crate::recording::files;
use crate::ui::app::{self, AppModel};
use crate::ui::paint::rgba_of;
use crate::ui::studio::ThemeGlobal;
use cm_media::layout_plan::{FrameLayout, LayoutPlanner, Placement};

/// A key no earlier call used. The daemon replays the answer of a repeated `request_id`, so the
/// counter must not restart when the editor is reopened (or the app restarted): the process start
/// time is part of the key.
fn next_request_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static BOOT: OnceLock<u128> = OnceLock::new();
    let boot = *BOOT.get_or_init(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis())
    });
    format!("ui-edit-{boot}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// What a track row on the timeline shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowKind {
    Screen,
    Camera,
    Mic,
    /// The system audio track (audio recordings and screen recordings with system sound).
    System,
}

impl RowKind {
    /// The name shown at the left of the track.
    pub fn label(self) -> String {
        match self {
            RowKind::Screen => tr_ctx!("track", "Screen"),
            RowKind::Camera => tr_ctx!("track", "Webcam"),
            RowKind::Mic => tr_ctx!("track", "Mic"),
            RowKind::System => tr_ctx!("track", "System"),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TrackRow {
    pub kind: RowKind,
    pub from: MediaTime,
    pub to: MediaTime,
}

/// A pointer drag on the timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Drag {
    Playhead,
    /// Moving the in (`true`) or out (`false`) handle; `t` is where it would land.
    Handle {
        is_in: bool,
        t: MediaTime,
    },
    /// Pressed on the ruler: a click seeks, a drag selects a range.
    Ruler {
        anchor: MediaTime,
        moved: bool,
    },
    Pan {
        last_x: f32,
    },
}

pub(crate) struct Session {
    pub model: EditorModel,
    pub geom: Geom,
    pub rows: Vec<TrackRow>,
    pub renderer: PreviewRenderer,
    pub title: String,
    /// `30 fps · hevc · 3024 × 1964`.
    pub stats: String,
    pub fps: f64,
    /// Why the preview is not the real picture, or what went wrong decoding it.
    pub source_note: Option<String>,
    pub preview_error: Option<String>,
    /// The picture on screen has no background or bubble (no GPU adapter).
    pub plain: bool,
    seq: u64,
    shown_seq: u64,
    wanted: Option<(MediaTime, BgSpec, FrameLayout, u64, u64)>,
    /// The recording's folder and id, to build the caption track from.
    bundle: PathBuf,
    capture_id: String,
    /// The captions the preview draws (switched on and a transcript exists).
    captions: PreviewCaptions,
    /// The zooms, cursor style, reframe and previewed aspect the renderer draws; replaced (new
    /// id) when an edit changes them.
    view: Arc<ViewSpec>,
    /// Whether the recording's cursor is drawn from the telemetry (it can be styled).
    pub cursor_separate: bool,
    pending: VecDeque<EditRequest>,
    running: bool,
    /// The playback clock (audio is the master while it runs).
    pacer: Pacer,
    /// The edited sound, when the recording has audio and an output device exists.
    audio: Option<AudioEngine>,
    /// Why there is no sound, for the status strip.
    pub audio_note: Option<String>,
    /// Where the background decode of the sound is (VOC-2.AC6 to AC10).
    pub sound: SoundLoad,
    /// Set when this session is dropped: the decode kills FFmpeg and frees what it read.
    cancel: CancelOnDrop,
    /// The decode's progress in thousandths, written by the worker, read by the ticker.
    sound_progress: Arc<AtomicU32>,
    /// Taken when the decode starts.
    sound_job: Option<SoundJob>,
    /// When the open began, and the two times the diagnostics get.
    opened: Instant,
    times: OpenTimes,
    /// Output time (seconds) of the picture last shown while playing.
    out_now: f64,
    pub drag: Option<Drag>,
    /// Markers, speakers and translations (VOC-2); `voice.audio` says the recording is audio.
    pub voice: VoiceData,
    /// The waveform of each audio track, on the session clock (audio recordings only).
    pub waves: Vec<(RowKind, Wave)>,
    /// Set for an imported capture: no camera or cursor, and the source line.
    pub imported: Option<Imported>,
}

enum Load {
    Idle,
    Loading,
    Ready(Box<Session>),
    Failed(files::FileError),
}

struct Loaded {
    bundle: PathBuf,
    title: String,
    stats: String,
    fps: f64,
    basis: Basis,
    list: cm_core::EditList,
    grid: FrameGrid,
    flags: (bool, bool),
    rows: Vec<TrackRow>,
    source: Box<dyn source::FrameSource>,
    view_ctx: ViewContext,
    note: Option<String>,
    /// The sound to decode after the window is open (VOC-2.AC6); `None` without sound tracks.
    sound_job: Option<SoundJob>,
    /// When the open began (the click), for `ui_ready` and `audio_ready`.
    t0: Instant,
    voice: VoiceData,
    waves: Vec<(RowKind, Wave)>,
    /// The manifest's last revision number (M2f: the automatic cut suggestions run once per revision).
    revision: u64,
    /// An imported file (IMP-5): the source line and where the original is.
    imported: Option<Imported>,
    /// How long each stage of the load took (logged when the whole open took over a second).
    stages: LoadStages,
}

/// What the background decode of the sound needs.
struct SoundJob {
    files: Vec<cm_media::decode::AudioFile>,
    /// The length the manifest promises, for one reservation and for the progress.
    expect_secs: f64,
    /// Build the waveform lanes (audio recordings only; a video shows none).
    lanes: bool,
}

/// The sound as the background hands it over: the bank for the engine and the real lanes.
struct SoundReady {
    bank: AudioBank,
    waves: Vec<(RowKind, Wave)>,
}

/// A load that takes longer than this is written to the log, with its slowest stage named.
const SLOW_LOAD: std::time::Duration = std::time::Duration::from_secs(1);

/// The time of each stage of opening a recording in the editor, so a hang on `Loading...` can be
/// diagnosed from the log. Every stage is also a `cm_core::perf` phase of the run `editor_load`
/// (Copy diagnostics).
#[derive(Default)]
pub(crate) struct LoadStages(Vec<(&'static str, f64)>);

impl LoadStages {
    /// The phase for the time until the window showed (the click to the editor on screen).
    pub(crate) const UI_READY: &'static str = "ui_ready";
    /// The phase for the time until the sound was decoded and the engine open.
    pub(crate) const AUDIO_READY: &'static str = "audio_ready";

    /// Records a time measured from the click (not a stage that adds to the total), as a phase of
    /// the run `editor_load`.
    pub(crate) fn mark(name: &'static str, secs: f64) {
        cm_core::perf::add_phase("editor_load", name, secs);
    }

    /// Runs `f` as the stage `name`.
    pub(crate) fn time<T>(&mut self, name: &'static str, f: impl FnOnce() -> T) -> T {
        let _span = cm_core::perf::span("editor_load", name);
        let start = std::time::Instant::now();
        let out = f();
        self.0.push((name, start.elapsed().as_secs_f64()));
        out
    }

    pub(crate) fn total(&self) -> f64 {
        self.0.iter().map(|(_, s)| s).sum()
    }

    /// The one line for a load that took over [`SLOW_LOAD`]: the total, the slowest stage first.
    pub(crate) fn slow_line(&self, id: &str) -> Option<String> {
        let total = self.total();
        if total <= SLOW_LOAD.as_secs_f64() {
            return None;
        }
        let mut by_time = self.0.clone();
        by_time.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (slowest, secs) = by_time.first().copied()?;
        let all: Vec<String> = by_time.iter().map(|(n, s)| format!("{n} {s:.2}")).collect();
        Some(format!(
            "editor load of {id} took {total:.1} s; slowest stage: {slowest} ({secs:.1} s); stages (s): {}",
            all.join(", ")
        ))
    }
}

/// What the editor shows about an imported capture (board I4).
#[derive(Debug, Clone)]
pub(crate) struct Imported {
    /// `Imported 2026-11-03 \u{b7} /path \u{b7} HEVC \u{b7} original kept in the bundle`.
    pub line: String,
    /// The original, inside the bundle.
    pub original: PathBuf,
}

pub struct RecordingEditor {
    app: Entity<AppModel>,
    id: Option<String>,
    /// A moment to move the playhead to once the recording has loaded (a citation of Ask your
    /// recordings opens the recording there), in milliseconds of recorded time.
    pending_seek_ms: Option<i64>,
    load: Load,
    focus: FocusHandle,
    /// The timeline's track area in window px, as painted last frame.
    area: Rc<Cell<Bounds<Pixels>>>,
    presenter: Presenter,
    /// The captions and suggestions (M5).
    ai: ai_cards::AiEditor,
    /// Scroll state of the captions list, which scrolls inside the inspector.
    captions_scroll: gpui::ScrollHandle,
    /// Scroll state of the Speakers tab's list (bug 5, 0.2.9).
    speakers_scroll: gpui::ScrollHandle,
    /// The inspector's tab rail scrolls when the window is too short for every tab; the tab that
    /// was last scrolled into view, so a manual scroll is not undone on every frame.
    tabs_scroll: gpui::ScrollHandle,
    tabs_shown: Cell<Option<tabs::Inspector>>,
    /// The open inspector tab.
    tab: tabs::Inspector,
    /// What the tabs last followed on the timeline (a changed pick opens its tab).
    last_selection: Option<Selection>,
    last_zoom: Option<MediaTime>,
    /// The audio editor's own state (VOC-2): language, translate chooser, scroll, the sheet.
    voice_ui: audio_view::VoiceUi,
    /// The Speakers and Report tabs' fields and choices (V5, V6).
    vp: voice_fields::VoicePanels,
    /// The Ask tab: the thread of questions about the open recording.
    ask: ask_tab::AskTab,
    /// The Report view's left column: the moment a time chip cited (V6).
    rleft: report_left::ReportLeft,
}

/// Buckets per second of a waveform (50 ms each: a pixel at the widest zoom out of an hour).
const WAVE_PER_SEC: u32 = 20;

fn load_blocking(root: Option<PathBuf>, id: &str) -> Result<Loaded, files::FileError> {
    let t0 = Instant::now();
    let mut st = LoadStages::default();
    cm_core::perf::begin("editor_load");
    let root = root.ok_or(files::FileError::NoLibrary)?;
    let dir = st
        .time("find_bundle", || files::find_bundle(&root, id))
        .ok_or_else(|| files::FileError::RecordingNotFound(id.to_owned()))?;
    let m = st
        .time("read_manifest", || cm_library::read_manifest(&dir))
        .map_err(|e| files::FileError::Detail(e.to_string()))?;
    let basis = Basis {
        end: cm_library::rec_edit::session_end(&m),
        live_at: cm_library::rec_edit::live_at(&m),
        gaps: m.gaps.clone(),
    };
    if basis.end <= MediaTime::ZERO {
        return Err(files::FileError::NoLength);
    }
    let list = cm_library::rec_edit::load_edits(&m);
    let tick = |t: &serde_json::Value, key: &str| {
        t.get(key)
            .and_then(serde_json::Value::as_i64)
            .map(MediaTime::from_ticks)
    };
    let present = |name: &str| {
        m.tracks
            .get(name)
            .filter(|t| t.get("missing").and_then(serde_json::Value::as_bool) != Some(true))
    };
    let screen = present("screen");
    let grid = FrameGrid::new(
        screen
            .and_then(|s| tick(s, "start"))
            .unwrap_or(MediaTime::ZERO),
        screen
            .and_then(|s| s.get("fps"))
            .and_then(serde_json::Value::as_f64),
    );
    let voice = st.time("voice_data", || VoiceData::read(&dir, &m));
    // An audio recording has no screen row: its lanes are drawn by the audio view.
    let mut rows = if voice.audio {
        Vec::new()
    } else {
        vec![TrackRow {
            kind: RowKind::Screen,
            from: screen
                .and_then(|s| tick(s, "start"))
                .unwrap_or(MediaTime::ZERO),
            to: basis.end,
        }]
    };
    for (name, kind) in [
        ("camera", RowKind::Camera),
        ("mic", RowKind::Mic),
        ("system", RowKind::System),
    ] {
        if kind == RowKind::System && !voice.audio {
            continue;
        }
        if let Some(t) = present(name) {
            rows.push(TrackRow {
                kind,
                from: tick(t, "start").unwrap_or(MediaTime::ZERO),
                to: tick(t, "end").unwrap_or(basis.end).min(basis.end),
            });
        }
    }
    let details = st.time("read_details", || files::read_details(&dir))?;
    // An audio recording shows no picture: the test pattern stands in and is never drawn.
    let (source, note) = if voice.audio {
        (
            Box::new(source::SyntheticFrames::default()) as Box<dyn source::FrameSource>,
            None,
        )
    } else {
        st.time("source_open", || source::open(&dir, &m))
    };
    // Where the cursor track is and how the recorded area maps to the picture (EDT-4, EDT-5).
    let screen_info = serde_json::to_value(&m)
        .ok()
        .and_then(|v| cm_media::spec::QuickSpec::from_manifest(&v).ok())
        .map(|q| q.screen);
    let view_ctx = ViewContext {
        bundle: dir.clone(),
        source_size: screen_info
            .as_ref()
            .map_or_else(|| source.size(), |s| s.source_size),
        display_scale: screen_info.as_ref().map_or(1.0, |s| s.scale),
        cursor_separate: screen_info.as_ref().is_some_and(|s| s.cursor_separate),
    };
    let files = source::audio_files(&dir, &m);
    // The sound decodes after the window is open (VOC-2.AC6). Until then an audio recording
    // draws its lanes from the cached overview of the library card, when there is one.
    let waves = st.time("waves", || {
        if !voice.audio || files.is_empty() {
            return Vec::new();
        }
        let bars = if basis.gaps.is_empty() {
            cm_library::audio::cached_bundle_peaks(&dir).unwrap_or_default()
        } else {
            Vec::new()
        };
        files
            .iter()
            .map(|f| match f.kind {
                cm_media::edit_plan::AudioKind::Mic => RowKind::Mic,
                cm_media::edit_plan::AudioKind::System => RowKind::System,
            })
            .map(|row| (row, Wave::from_overview(&bars, basis.end)))
            .collect()
    });
    let sound_job = (!files.is_empty()).then(|| SoundJob {
        files,
        expect_secs: basis.end.as_secs_f64(),
        lanes: voice.audio,
    });
    let imported = serde_json::to_value(&m).ok().and_then(|v| {
        let line = crate::import_flow::source_line(&v)?;
        let file = v["source"]["original_file"].as_str().unwrap_or_default();
        Some(Imported {
            line,
            original: dir.join(file),
        })
    });
    Ok(Loaded {
        imported,
        bundle: dir.clone(),
        voice,
        waves,
        revision: m.revisions.last().map_or(0, |r| r.rev),
        sound_job,
        t0,
        title: details.title,
        stats: details.video.unwrap_or_default(),
        fps: grid.fps,
        flags: cm_library::rec_edit::history_flags(&m),
        basis,
        list,
        grid,
        rows,
        source,
        view_ctx,
        note,
        stages: st,
    })
}

/// How often the sound's progress reaches the window.
const SOUND_TICK: std::time::Duration = std::time::Duration::from_millis(250);

/// Decodes the sound and builds the lanes; runs off the UI thread. Setting `cancel` kills FFmpeg.
fn decode_sound(
    job: &SoundJob,
    gaps: &[cm_core::PauseGap],
    end: MediaTime,
    cancel: &AtomicBool,
    progress: &AtomicU32,
) -> Result<SoundReady, String> {
    let tools = cm_media::tools::locate()
        .map_err(|_| tr!("No sound in the preview: FFmpeg is not installed."))?;
    let bank = {
        let _span = cm_core::perf::span("editor_load", "audio_bank");
        AudioBank::load_with(&tools.ffmpeg, &job.files, job.expect_secs, cancel, &|f| {
            progress.store((f * 1000.0) as u32, Ordering::Relaxed)
        })
        .map_err(|e| tr!("No sound in the preview: {e}", e = e))?
    };
    let waves = if !job.lanes {
        Vec::new()
    } else {
        let _span = cm_core::perf::span("editor_load", "audio_waves");
        [
            (RowKind::Mic, cm_media::edit_plan::AudioKind::Mic),
            (RowKind::System, cm_media::edit_plan::AudioKind::System),
        ]
        .into_iter()
        .filter_map(|(row, kind)| {
            let lane = bank.lane_peaks(kind, WAVE_PER_SEC)?;
            Some((row, Wave::from_lane(&lane, gaps, end)))
        })
        .collect()
    };
    Ok(SoundReady { bank, waves })
}

impl RecordingEditor {
    pub fn new(app: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        RecordingEditor {
            app,
            id: None,
            load: Load::Idle,
            focus: cx.focus_handle(),
            area: Rc::new(Cell::new(Bounds::default())),
            presenter: Presenter::new(default_path()),
            ai: ai_cards::AiEditor::new(cx),
            captions_scroll: gpui::ScrollHandle::new(),
            speakers_scroll: gpui::ScrollHandle::new(),
            tabs_scroll: gpui::ScrollHandle::new(),
            tabs_shown: Cell::new(None),
            tab: tabs::Inspector::Speed,
            last_selection: None,
            last_zoom: None,
            pending_seek_ms: None,
            voice_ui: audio_view::VoiceUi::new(),
            vp: voice_fields::VoicePanels::new(cx),
            ask: ask_tab::AskTab::new(cx),
            rleft: report_left::ReportLeft::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.id.is_some()
    }

    /// The open recording is an audio recording (the sidebar then highlights Audio, not
    /// Recordings). While it still loads the page the user came from decides.
    pub fn audio_open(&self, came_from: &crate::ui::app::Route) -> bool {
        match &self.load {
            Load::Ready(s) => s.voice.audio,
            Load::Loading => *came_from == crate::ui::app::Route::Audio,
            Load::Idle | Load::Failed(_) => false,
        }
    }

    /// Moves the playhead to `ms` (recorded time): at once when the recording is open, else when
    /// it has loaded.
    pub fn seek_ms(&mut self, ms: i64, cx: &mut Context<Self>) {
        let t = MediaTime::from_ticks(ms.saturating_mul(cm_core::TICKS_PER_SECOND) / 1000);
        match self.session() {
            Some(s) => {
                s.model.seek(t);
                cx.notify();
            }
            None => self.pending_seek_ms = Some(ms),
        }
    }

    /// Opens recording `id` (a no-op while it is open).
    pub fn set_capture(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.id.as_deref() == Some(id) {
            return;
        }
        self.close(cx);
        self.id = Some(id.to_owned());
        self.pending_seek_ms = None;
        self.tab = tabs::Inspector::Speed;
        self.last_selection = None;
        self.last_zoom = None;
        self.voice_ui = audio_view::VoiceUi::new();
        self.vp.reset(cx);
        self.ask.reset(cx);
        self.ask.load_history(id);
        self.rleft = report_left::ReportLeft::default();
        self.load = Load::Loading;
        // The daemon may be working on this recording already (an automatic or resumed run).
        let app = self.app.clone();
        cx.defer(move |cx| crate::ui::ai::sync_running_jobs(&app, cx));
        let root = self.app.read(cx).backend.library_root.clone();
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let key = id.clone();
            let loaded = cx
                .background_executor()
                .spawn(async move { load_blocking(root, &id) })
                .await;
            this.update(cx, |this, cx| {
                if this.id.as_deref() != Some(key.as_str()) {
                    return;
                }
                this.load = match loaded {
                    Ok(l) => {
                        this.ai.revision = Some(l.revision);
                        let mut session = Session::new(&key, l);
                        if let Some(ms) = this.pending_seek_ms.take() {
                            session.model.seek(MediaTime::from_ticks(
                                ms.saturating_mul(cm_core::TICKS_PER_SECOND) / 1000,
                            ));
                        }
                        Load::Ready(Box::new(session))
                    }
                    Err(e) => {
                        app::note_open_failed(&e.to_string(), cx);
                        Load::Failed(e)
                    }
                };
                this.start_sound(&key, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Starts decoding the sound in the background now that the window is open (VOC-2.AC6): one
    /// task decodes and builds the lanes off the UI thread, one ticker copies the progress into
    /// the state a few times a second.
    fn start_sound(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(job) = s.sound_job.take() else {
            return;
        };
        let (cancel, progress) = (s.cancel.flag(), s.sound_progress.clone());
        let (gaps, end) = (s.model.basis.gaps.clone(), s.model.basis.end);
        let key = id.to_owned();
        let ticker_key = key.clone();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(SOUND_TICK).await;
            let go = this
                .update(cx, |this, cx| {
                    let id_ok = this.id.as_deref() == Some(ticker_key.as_str());
                    match this.session() {
                        Some(s) if id_ok && s.sound.is_preparing() => {
                            s.sound.progress(
                                f64::from(s.sound_progress.load(Ordering::Relaxed)) / 1000.0,
                            );
                            cx.notify();
                            true
                        }
                        _ => false,
                    }
                })
                .unwrap_or(false);
            if !go {
                break;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let flag = cancel.clone();
            let res = cx
                .background_executor()
                .spawn(async move { decode_sound(&job, &gaps, end, &flag, &progress) })
                .await;
            this.update(cx, |this, cx| {
                if this.id.as_deref() != Some(key.as_str()) || cancel.load(Ordering::Relaxed) {
                    return;
                }
                this.sound_done(res, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The sound is decoded (or could not be): open the engine on the UI thread (it is quick),
    /// put the real lanes in, and let a waiting Play start.
    fn sound_done(&mut self, res: Result<SoundReady, String>, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        match res {
            Ok(ready) => {
                let _span = cm_core::perf::span("editor_load", "audio_engine_open");
                match AudioEngine::open(ready.bank, s.model.basis.gaps.clone()) {
                    Ok(a) => {
                        s.audio = Some(a);
                        s.sound.ready();
                    }
                    Err(e) => {
                        let why = tr!("No sound in the preview: {e}", e = e);
                        s.audio_note = Some(why.clone());
                        s.sound.failed(why);
                    }
                }
                if !ready.waves.is_empty() {
                    s.waves = ready.waves;
                }
            }
            Err(why) => {
                s.audio_note = Some(why.clone());
                s.sound.failed(why);
            }
        }
        let secs = s.opened.elapsed().as_secs_f64();
        s.times.audio(secs);
        LoadStages::mark(LoadStages::AUDIO_READY, secs);
        cm_core::perf::refresh_peak("editor_load");
        // A search for silences (the suggested cuts) and Play both wait for nothing else.
        cx.notify();
    }

    /// Leaves the recording: stops the renderer thread and releases the picture.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.ai.cancel_auto();
        self.id = None;
        self.load = Load::Idle;
        self.presenter = Presenter::new(default_path());
        cx.notify();
    }

    fn session(&mut self) -> Option<&mut Session> {
        match &mut self.load {
            Load::Ready(s) => Some(s),
            _ => None,
        }
    }

    // ---- edits ---------------------------------------------------------------------------

    /// Queues daemon calls; they run one at a time, in order.
    fn send(&mut self, reqs: Vec<EditRequest>, cx: &mut Context<Self>) {
        if reqs.is_empty() {
            cx.notify();
            return;
        }
        if let Some(s) = self.session() {
            s.pending.extend(reqs);
        }
        self.pump(cx);
    }

    fn pump(&mut self, cx: &mut Context<Self>) {
        let backend = self.app.read(cx).backend.clone();
        let Some(daemon) = backend.daemon.clone() else {
            return;
        };
        let Some(s) = self.session() else { return };
        if s.running {
            return;
        }
        let Some(mut req) = s.pending.pop_front() else {
            cx.notify();
            return;
        };
        s.running = true;
        req.params["request_id"] = serde_json::json!(next_request_id());
        let method = req.method;
        let rt = backend.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move { Backend::call(&daemon, req.method, req.params).await })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            this.update(cx, |this, cx| this.edit_done(method, res, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn edit_done(
        &mut self,
        method: &'static str,
        res: Result<serde_json::Value, String>,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.clone();
        // An undo or redo may have changed the caption lines or switches: read them again.
        if matches!(method, "undo" | "redo") {
            self.ai.reload = true;
        }
        // A marker or an undo changes what the audio view reads from the bundle.
        if matches!(method, "undo" | "redo" | "add_marker") {
            self.voice_ui.stale = true;
        }
        if let Some(s) = self.session() {
            s.running = false;
            match res {
                Ok(v) => {
                    // An undo with nothing to undo answers `changed: false` and no edit list.
                    s.model.adopt(&v);
                    if method == "add_marker" {
                        s.model.can_undo = true;
                    }
                    // The timeline under the playhead may have changed: restart the clock.
                    s.pacer.stop();
                }
                Err(e) => {
                    // Later queued edits were meant for a state that did not happen.
                    s.pending.clear();
                    app::push_toast(
                        &app,
                        flows::error_toast_live(|| tr!("Couldn\u{2019}t apply the edit"), e),
                        cx,
                    );
                }
            }
        }
        self.pump(cx);
        cx.notify();
    }

    fn run(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        // Play: the transcript follows the playhead again (AU-2).
        if cmd == Cmd::PlayPause {
            self.voice_ui.follow_off.set(false);
        }
        let Some(s) = self.session() else { return };
        if cmd == Cmd::PlayPause && !s.model.playing && s.model.playhead >= s.model.list.end {
            s.model.seek(s.model.list.start);
        }
        let reqs = s.model.command(cmd);
        // Any command may move the playhead: the clock restarts from where it is now.
        s.pacer.stop();
        if matches!(
            cmd,
            Cmd::Step { .. } | Cmd::StepSecs { .. } | Cmd::Home | Cmd::End
        ) {
            s.geom.reveal(s.model.playhead);
        }
        self.send(reqs, cx);
    }

    // ---- pointer -------------------------------------------------------------------------

    fn local(&self, p: gpui::Point<Pixels>) -> (f32, f32) {
        let b = self.area.get();
        (f32::from(p.x - b.origin.x), f32::from(p.y - b.origin.y))
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (x, y) = self.local(ev.position);
        let Some(s) = self.session() else { return };
        if ev.button == MouseButton::Middle {
            s.drag = Some(Drag::Pan { last_x: x });
            return;
        }
        if ev.button != MouseButton::Left {
            return;
        }
        let segs = s.model.segments();
        let hit = geom::hit_test(
            &s.geom,
            &s.model.list,
            &segs,
            s.model.playhead,
            s.rows.len(),
            x,
            y,
        );
        let t = s.geom.t_of(x);
        s.model.playing = false;
        match hit {
            Hit::Ruler(t) => {
                if ev.modifiers.shift {
                    s.model.shift_click(t);
                } else {
                    s.drag = Some(Drag::Ruler {
                        anchor: t,
                        moved: false,
                    });
                }
            }
            Hit::Playhead => s.drag = Some(Drag::Playhead),
            Hit::InHandle => {
                s.drag = Some(Drag::Handle {
                    is_in: true,
                    t: s.model.list.start,
                })
            }
            Hit::OutHandle => {
                s.drag = Some(Drag::Handle {
                    is_in: false,
                    t: s.model.list.end,
                })
            }
            Hit::Split(i) => {
                if let Some(at) = s.model.list.splits.get(i).copied() {
                    s.model.click_time(at);
                }
            }
            Hit::Cut(i) => {
                s.model.selection = Selection::Cut(i);
                s.model.click_time(t);
            }
            Hit::Segment(i) => {
                if ev.modifiers.shift {
                    s.model.shift_click(t);
                } else {
                    s.model.selection = Selection::Segment(i);
                    s.model.click_time(s.model.grid.round(t));
                    s.drag = Some(Drag::Playhead);
                }
            }
            Hit::Trimmed | Hit::Nothing => {
                s.model.selection = Selection::None;
                s.model.click_time(s.model.grid.round(t));
            }
        }
        cx.notify();
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _w: &mut Window, cx: &mut Context<Self>) {
        let (x, _) = self.local(ev.position);
        let Some(s) = self.session() else { return };
        let Some(drag) = s.drag else { return };
        let points = snap::candidates(&s.model.list, s.model.playhead, s.model.end());
        let th = snap::threshold(s.geom.ticks_per_px());
        let at = |s: &Session, x: f32| {
            snap::snap(s.geom.t_of(x), &points, th, s.model.snapping, &s.model.grid)
        };
        match drag {
            Drag::Playhead => {
                let t = at(s, x);
                s.model.seek(t);
            }
            Drag::Handle { is_in, .. } => {
                let t = at(s, x);
                s.drag = Some(Drag::Handle { is_in, t });
            }
            Drag::Ruler { anchor, moved } => {
                let t = at(s, x);
                let far = (s.geom.x_of(anchor) - x).abs() > 3.0;
                if moved || far {
                    s.model.select_range(anchor, t);
                    s.drag = Some(Drag::Ruler {
                        anchor,
                        moved: true,
                    });
                }
            }
            Drag::Pan { last_x } => {
                s.geom.pan(last_x - x);
                s.drag = Some(Drag::Pan { last_x: x });
            }
        }
        cx.notify();
    }

    fn on_mouse_up(&mut self, _ev: &MouseUpEvent, _w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(drag) = s.drag.take() else { return };
        let mut reqs = Vec::new();
        match drag {
            Drag::Handle { is_in: true, t } => {
                let end = s.model.list.end;
                if t < end {
                    reqs = s.model.trim_to(t, end);
                }
            }
            Drag::Handle { is_in: false, t } => {
                let start = s.model.list.start;
                if t > start {
                    reqs = s.model.trim_to(start, t);
                }
            }
            Drag::Ruler {
                anchor,
                moved: false,
            } => {
                s.model.click_time(s.model.grid.round(anchor));
            }
            Drag::Ruler { .. } | Drag::Playhead | Drag::Pan { .. } => {}
        }
        self.send(reqs, cx);
    }

    fn on_scroll(&mut self, ev: &ScrollWheelEvent, _w: &mut Window, cx: &mut Context<Self>) {
        let (x, _) = self.local(ev.position);
        let Some(s) = self.session() else { return };
        let (dx, dy) = match ev.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
            ScrollDelta::Lines(l) => (l.x * 20.0, l.y * 20.0),
        };
        let secondary = if cfg!(target_os = "macos") {
            ev.modifiers.platform
        } else {
            ev.modifiers.control
        };
        if secondary || ev.modifiers.control {
            s.geom.zoom_at((f64::from(dy) * 0.01).exp(), x);
        } else {
            s.geom.pan(-(dx + if dx == 0.0 { dy } else { 0.0 }));
        }
        cx.notify();
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Typed text is no longer stopped by the caption field (it goes to the input method), so
        // the shortcuts below must leave the keys of a focused field alone.
        let k = &ev.keystroke;
        let secondary = if cfg!(target_os = "macos") {
            k.modifiers.platform
        } else {
            k.modifiers.control
        };
        // Cmd/Ctrl+F opens find and replace on the Captions tab, from inside a field as well.
        if self.tab == tabs::Inspector::Captions && secondary && k.key == "f" {
            self.ai_open_find(window, cx);
            cx.stop_propagation();
            return;
        }
        // Cmd/Ctrl+F opens find and replace in the audio editor's transcript (AU-7).
        if secondary
            && k.key == "f"
            && self.session().is_some_and(|s| s.voice.audio)
            && !self.voice_ui.sheet.is_some()
        {
            self.find_open(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.ai.field_focused(window, cx)
            || self.vp.field_focused(window, cx)
            || self.ask.field_focused(window, cx)
        {
            return;
        }
        // Esc stops "play this line" (Space already pauses, and that forgets the line).
        if k.key == "escape" && self.ai.line_play.is_some() {
            self.ai_stop_line_play(cx);
            cx.stop_propagation();
            return;
        }
        // The sheet has the keyboard while it is open (Esc closes it).
        if self.voice_ui.sheet.is_some() {
            if k.key == "escape" {
                self.voice_ui.sheet = None;
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if self.session().is_some_and(|s| s.voice.audio) {
            // AU-6, AU-7, AU-8: Esc closes the menu, popover or bar that is open, the last first.
            if k.key == "escape" && self.tools_escape(cx) {
                cx.stop_propagation();
                return;
            }
            // AU-4: while the pause review is open it has Space, Tab, Enter and Esc, and after
            // it Undo takes back what the review cut.
            if self.review_key(&k.key, secondary, k.modifiers.shift, cx) {
                cx.stop_propagation();
                return;
            }
            // AU-5: Esc closes the list of keys, "?" opens and closes it.
            if k.key == "escape" && self.voice_ui.shortcuts_open {
                self.voice_ui.shortcuts_open = false;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if k.key == "?" || (k.key == "/" && k.modifiers.shift) {
                self.voice_ui.shortcuts_open = !self.voice_ui.shortcuts_open;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            let playing = self.session().is_some_and(|s| s.model.playing);
            match crate::recedit::voice::audio_key(
                &k.key,
                k.modifiers.shift,
                secondary,
                k.modifiers.alt,
                playing,
            ) {
                Some(crate::recedit::voice::AudioKey::Cmd(cmd)) => {
                    cx.stop_propagation();
                    self.run(cmd, cx);
                }
                Some(crate::recedit::voice::AudioKey::Marker) => {
                    cx.stop_propagation();
                    self.add_marker_here(cx);
                }
                None => {}
            }
            return;
        }
        if let Some(cmd) = map_key(&k.key, k.modifiers.shift, secondary, k.modifiers.alt) {
            cx.stop_propagation();
            self.run(cmd, cx);
        }
    }
}

impl Session {
    fn new(id: &str, l: Loaded) -> Session {
        let end = l.basis.end;
        let cursor_separate = l.view_ctx.cursor_separate;
        let view = Arc::new(ViewSpec {
            id: 1,
            list: l.list.clone(),
            aspect: crate::recedit::PreviewAspect::default(),
        });
        let stages = l.stages;
        cm_core::perf::finish("editor_load");
        let mut times = OpenTimes::default();
        let ui_secs = l.t0.elapsed().as_secs_f64();
        times.ui(ui_secs);
        LoadStages::mark(LoadStages::UI_READY, ui_secs);
        if let Some(line) = stages.slow_line(id) {
            log::info!("{line}");
        }
        let sound = if l.sound_job.is_some() {
            SoundLoad::preparing()
        } else {
            SoundLoad::none()
        };
        Session {
            sound,
            cancel: CancelOnDrop::default(),
            sound_progress: Arc::new(AtomicU32::new(0)),
            sound_job: l.sound_job,
            opened: l.t0,
            times,
            imported: l.imported,
            voice: l.voice,
            waves: l.waves,
            model: EditorModel::new(id, l.basis, l.list, l.grid, l.flags),
            audio: None,
            audio_note: None,
            pacer: Pacer::default(),
            out_now: 0.0,
            geom: Geom::new(800.0, end),
            rows: l.rows,
            renderer: PreviewRenderer::spawn_with(l.source, Some(l.view_ctx)),
            view,
            cursor_separate,
            title: l.title,
            stats: l.stats,
            fps: l.fps,
            source_note: l.note,
            preview_error: None,
            plain: false,
            seq: 0,
            shown_seq: 0,
            wanted: None,
            bundle: l.bundle,
            capture_id: id.to_owned(),
            captions: PreviewCaptions::default(),
            pending: VecDeque::new(),
            running: false,
            drag: None,
        }
    }

    /// The transport's note about the sound: how far it is while it prepares, else why there is
    /// none.
    pub(crate) fn sound_line(&self) -> Option<String> {
        self.sound.label().or_else(|| self.audio_note.clone())
    }

    /// Advances playback to the output time the clock says: the audio device while it plays, the
    /// wall clock otherwise (no audio, no device, or the mix is still being rendered).
    fn tick(&mut self) {
        let now = Instant::now();
        if let Some(a) = &mut self.audio {
            // What is heard follows the edit list; a finished mix replaces the old one.
            a.sync(&self.model.list);
            a.poll();
        }
        if self.model.playing && self.sound.holds_playback() {
            // Play was pressed before the sound is ready: nothing moves, and it starts by
            // itself when the sound is ready (VOC-2.AC7).
            self.pacer.stop();
            return;
        }
        if !self.model.playing {
            if self.pacer.is_running() {
                self.pacer.stop();
            }
            if let Some(a) = &self.audio {
                if a.is_playing() {
                    a.pause();
                }
            }
            return;
        }
        if !self.pacer.is_running() {
            // Playback starts (or restarts after a seek or an edit) at the playhead.
            self.out_now = self.model.output_position().as_secs_f64();
            self.pacer.start(self.out_now, now);
            if let Some(a) = &self.audio {
                a.pause();
            }
        }
        if let Some(a) = &self.audio {
            if a.is_current() && !a.is_playing() {
                a.play_from(self.out_now);
            }
        }
        let duration = self.model.output_duration().as_secs_f64();
        let audio_pos = self.audio.as_ref().and_then(AudioEngine::position);
        match self
            .pacer
            .tick(now, audio_pos, duration, self.model.looping)
        {
            Tick::Play { out, resync } => {
                if resync {
                    if let Some(a) = &self.audio {
                        a.play_from(out);
                    }
                }
                self.out_now = out;
                self.model.set_output_time(out);
                self.geom.reveal(self.model.playhead);
            }
            Tick::Looped => {
                self.out_now = 0.0;
                self.model.set_output_time(0.0);
                if let Some(a) = &self.audio {
                    a.play_from(0.0);
                }
                self.geom.reveal(self.model.playhead);
            }
            Tick::Ended => {
                self.model.playing = false;
                if let Some(a) = &self.audio {
                    a.pause();
                }
                self.model.seek(self.model.list.end);
            }
        }
    }

    /// Asks the renderer for the picture at the playhead when it changed.
    fn request_picture(&mut self) {
        // The camera layout at the playhead (CAM-3), on the preview's own frame size.
        let planner = LayoutPlanner::new(
            &self.model.list,
            self.model.camera_base(),
            self.renderer.size(),
            Placement::Whole,
        );
        // A changed edit list or previewed aspect is a new view for the renderer.
        if self.view.list != self.model.list || self.view.aspect != self.model.preview_aspect {
            self.view = Arc::new(ViewSpec {
                id: self.view.id + 1,
                list: self.model.list.clone(),
                aspect: self.model.preview_aspect,
            });
        }
        let want = (
            self.model.playhead,
            self.model.background(),
            planner.at(self.model.playhead),
            self.view.id,
            self.captions.id(),
        );
        if self.wanted.as_ref() == Some(&want) {
            return;
        }
        self.seq += 1;
        self.renderer.request(RenderRequest {
            seq: self.seq,
            session: want.0,
            background: want.1.clone(),
            layout: want.2,
            view: Some(self.view.clone()),
            // The captions of the recording when they are switched on and a transcript exists;
            // `None` draws none. The renderer and the export share the drawing (AI-1).
            captions: self.captions.track(),
        });
        self.wanted = Some(want);
    }

    /// Brings the preview's caption track up to date (`on`: captions are switched on and a
    /// transcript exists; `rev`: the editor's counter of caption line and switch changes). A
    /// changed track makes the next picture be drawn again.
    fn sync_captions(&mut self, on: bool, rev: u64) {
        let played = self.model.played();
        let (bundle, id) = (&self.bundle, &self.capture_id);
        if self.captions.sync(on, rev, &self.model.list, || {
            build_track(bundle, id, &played)
        }) {
            self.wanted = None;
        }
    }

    /// Whether a picture is on its way (the view keeps redrawing until it arrives).
    fn waiting(&self) -> bool {
        self.shown_seq < self.seq
    }
}

impl Render for RecordingEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.global::<ThemeGlobal>().0;
        // Captions: read the transcript when the recording changed or a new one arrived.
        self.ai_sync(cx);
        // The open tab follows the timeline selection and "Open captions".
        self.voice_sync(cx);
        self.sync_tab(cx);
        // The caption list: what has the keyboard, how wide the window is, and any move that
        // waited for a window (Enter to the next line, back from the find bar).
        self.ai.view.typing.set(
            self.ai.field_focused(window, cx)
                || self.vp.field_focused(window, cx)
                || self.ask.field_focused(window, cx),
        );
        self.ai
            .view
            .window_w
            .set(f32::from(window.viewport_size().width));
        if self.tab != tabs::Inspector::Captions {
            self.ai_leave_captions(window, cx);
        }
        self.ai_apply_pending(window, cx);
        // The preview's captions follow the switch, the lines and the edit list.
        let (captions_on, captions_rev) = (self.ai.shows_captions(), self.ai.rev);
        // Frame work first: playback, the request for a new picture, the picture that arrived.
        let mut redraw = false;
        if let Load::Ready(s) = &mut self.load {
            let audio = s.voice.audio;
            if !audio {
                s.sync_captions(captions_on, captions_rev);
            }
            s.tick();
            // "Play this line" pauses at the end of the line, or is forgotten when playback was
            // stopped some other way.
            if let Some(lp) = self.ai.line_play {
                if lp.finished(s.model.playhead, s.model.playing) {
                    s.model.playing = false;
                    self.ai.line_play = None;
                }
            }
            if !audio {
                s.request_picture();
            }
            if let Some(done) = s.renderer.take() {
                s.shown_seq = done.seq;
                s.plain = done.plain;
                s.preview_error = done.error;
                self.presenter.set(&done.image, window, cx);
            }
            redraw = s.model.playing || (!audio && s.waiting());
        }
        if redraw {
            window.request_animation_frame();
        }

        let body = match &self.load {
            Load::Idle | Load::Loading => div()
                .p(px(24.))
                .text_color(rgba_of(t.text_3))
                .child(tr!("Loading\u{2026}"))
                .into_any_element(),
            Load::Failed(e) => div()
                .p(px(24.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .text_color(rgba_of(t.text_2))
                        .child(SharedString::from(e.to_string())),
                )
                .child(self.back_button(&t, cx))
                .into_any_element(),
            Load::Ready(_) => self.ready(&t, cx),
        };
        div()
            .id("recording-editor")
            .role(Role::Group)
            .aria_label(tr!("Recording editor"))
            .key_context("RecordingEditor")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgba_of(t.ground))
            .text_color(rgba_of(t.text))
            .child(body)
            .children(self.export_sheet_overlay(&t, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::next_request_id;

    /// A reopened editor must not reuse a key: the daemon would replay the old answer.
    #[test]
    fn request_ids_never_repeat() {
        let a: Vec<String> = (0..50).map(|_| next_request_id()).collect();
        let mut sorted = a.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), a.len());
        assert!(a[0].starts_with("ui-edit-"));
    }
}

#[cfg(test)]
mod load_stage_tests {
    use super::LoadStages;

    #[test]
    fn a_fast_load_writes_no_line() {
        let mut st = LoadStages::default();
        assert_eq!(st.time("find_bundle", || 7), 7);
        st.time("waves", || ());
        assert!(st.slow_line("rec_1").is_none());
    }

    /// A load over a second is one line that names the slowest stage first.
    #[test]
    fn a_slow_load_names_the_slowest_stage() {
        let st = LoadStages(vec![
            ("find_bundle", 0.2),
            ("audio_bank", 2.5),
            ("audio_engine_open", 0.4),
        ]);
        let line = st.slow_line("rec_9").unwrap();
        assert!(
            line.contains("rec_9") && line.contains("took 3.1 s"),
            "{line}"
        );
        assert!(line.contains("slowest stage: audio_bank (2.5 s)"), "{line}");
        assert!(
            line.find("audio_bank 2.50").unwrap() < line.find("find_bundle 0.20").unwrap(),
            "{line}"
        );
    }

    /// Each stage is also a phase of the `editor_load` run for the diagnostics report.
    #[test]
    fn stages_are_perf_phases() {
        cm_core::perf::begin("editor_load");
        let mut st = LoadStages::default();
        st.time("read_manifest", || ());
        let r = cm_core::perf::records()
            .into_iter()
            .find(|r| r.run == "editor_load")
            .unwrap();
        assert!(r.phases.iter().any(|p| p.name == "read_manifest"));
        // The two times from the click are phases too, and do not count as stages (VOC-2.AC6).
        LoadStages::mark(LoadStages::UI_READY, 0.3);
        LoadStages::mark(LoadStages::AUDIO_READY, 21.0);
        let r = cm_core::perf::records()
            .into_iter()
            .find(|r| r.run == "editor_load")
            .unwrap();
        assert!(r
            .phases
            .iter()
            .any(|p| p.name == "ui_ready" && p.secs == 0.3));
        assert!(r.phases.iter().any(|p| p.name == "audio_ready"));
        assert!(st.slow_line("x").is_none());
    }
}
