//! The live transcript of an audio recording (VOC-3, 0.4.0 N1, setting `ai.live_text`, off by
//! default): one thread follows the microphone file, cuts it into phrases and reads them with a
//! small model. The lines live in memory only; after Stop the transcript of AI-1 replaces them.
//!
//! The recording comes first: the thread only reads the file the recorder writes, the model runs on
//! two threads, and while it reads nothing is queued behind it (the next look keeps the newest
//! phrase and counts the others, `cm_ai::live_text::Backlog`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use cm_ai::live_text::{read_piece_in, Backlog, Cutter, History, LanguageLock, LiveLine};
use cm_ai::live_tiny::{TinyModels, TinyReader};
use cm_ai::transcribe::Transcriber;
use cm_audio::resample::StreamResampler;
use serde_json::{json, Map, Value};

use super::*;

/// Setting: show the text of an audio recording while it runs. Off unless the user turns it on.
pub const SETTING_LIVE_TEXT: &str = "ai.live_text";

/// The models small enough to keep up beside a recording, the quicker one first.
const LIVE_MODELS: [&str; 2] = ["base", "small"];
/// How long the thread rests when there is nothing to read.
const REST: Duration = Duration::from_millis(200);
/// Failures in a row after which the thread gives up (the recording goes on).
const MAX_FAILURES: u32 = 3;

pub fn live_text_enabled(settings: &Map<String, Value>) -> bool {
    settings.get(SETTING_LIVE_TEXT).and_then(Value::as_bool) == Some(true)
}

/// What is happening to a recording whose user asked for the live transcript.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Reading,
    /// Neither `base` nor `small` is installed.
    NoModel,
    /// The user chose "Wait until Stop" for this recording (VOC-3.AC7).
    Waiting,
}

#[derive(Default)]
struct Text {
    state: State,
    lines: Vec<LiveLine>,
    /// The line being spoken, not final yet (the fast engine only).
    open: Option<LiveLine>,
    dropped: u32,
    /// Which engine reads: `"tinyasr"` or `"whisper"`.
    engine: &'static str,
    /// The fast engine could not keep up and Whisper reads from here on.
    fell_back: bool,
}

struct Session {
    text: Arc<Mutex<Text>>,
    stop: Arc<AtomicBool>,
}

fn sessions() -> &'static Mutex<HashMap<String, Session>> {
    static S: OnceLock<Mutex<HashMap<String, Session>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Stops the reading of `recording_id`; its lines are gone.
pub(super) fn end(recording_id: &str) {
    if let Some(s) = lock(sessions()).remove(recording_id) {
        s.stop.store(true, Ordering::SeqCst);
    }
}

/// `get_live_transcript`: the lines from `since` seconds on, or `{ enabled: false }` when nothing
/// reads this recording (VOC-3.AC10).
pub(crate) fn answer(recording_id: &str, since: Option<f64>) -> Value {
    let Some(text) = lock(sessions()).get(recording_id).map(|s| s.text.clone()) else {
        return json!({ "enabled": false });
    };
    let t = lock(&text);
    match t.state {
        State::Reading => {}
        State::NoModel => return json!({ "enabled": false, "reason": "no_model" }),
        State::Waiting => return json!({ "enabled": false, "reason": "waiting" }),
    }
    let since = since.unwrap_or(0.0);
    let mut lines: Vec<Value> = t
        .lines
        .iter()
        .filter(|l| l.start_s >= since)
        .map(|l| json!(l))
        .collect();
    if let Some(open) = t.open.as_ref().filter(|l| l.end_s >= since) {
        lines.push(json!({
            "start_s": open.start_s, "end_s": open.end_s, "text": open.text, "final": false,
        }));
    }
    json!({
        "enabled": true, "lines": lines, "dropped_pieces": t.dropped,
        "engine": t.engine, "fell_back": t.fell_back,
    })
}

/// "Wait until Stop": the reading of this recording ends and does not come back.
pub(crate) fn wait_until_stop(recording_id: &str) -> Value {
    if let Some(s) = lock(sessions()).get(recording_id) {
        s.stop.store(true, Ordering::SeqCst);
        let mut t = lock(&s.text);
        t.state = State::Waiting;
        t.lines.clear();
    }
    answer(recording_id, None)
}

/// Keeps a session that reads nothing, so that the panel can say why.
fn no_model(recording_id: &str) {
    let text = Text {
        state: State::NoModel,
        ..Text::default()
    };
    lock(sessions()).insert(
        recording_id.to_owned(),
        Session {
            text: Arc::new(Mutex::new(text)),
            stop: Arc::new(AtomicBool::new(true)),
        },
    );
}

/// The phrases dropped so far, for `get_recording_status`; `None` when nothing is read.
pub(crate) fn dropped_pieces(recording_id: &str) -> Option<u32> {
    let text = lock(sessions()).get(recording_id).map(|s| s.text.clone())?;
    let dropped = lock(&text).dropped;
    Some(dropped)
}

/// Reads the new audio of a growing microphone file.
struct Follower {
    track: PathBuf,
    /// Recording time of the file's first sample, in seconds.
    offset_s: f64,
    next_frame: u64,
    resampler: Option<StreamResampler>,
    cutter: Cutter,
    history: History,
    backlog: Backlog,
    /// The language found for the phrases so far (see [`LanguageLock`]).
    language: LanguageLock,
}

impl Follower {
    /// `None` while the recorder has not placed the microphone yet.
    fn open(bundle: &Path, original_audio: bool) -> Option<Follower> {
        let (track, base) = cm_ai::recording::live::mic_of_lock(bundle, original_audio)?;
        Some(Follower {
            track,
            offset_s: base.as_secs_f64(),
            next_frame: 0,
            resampler: None,
            cutter: Cutter::new(),
            history: History::default(),
            backlog: Backlog::default(),
            language: LanguageLock::default(),
        })
    }

    /// The next second of the file at 16 kHz, `None` when nothing new has been written.
    fn next_block(&mut self) -> Result<Option<Vec<f32>>, CmError> {
        // A second at a time, so that memory stays flat however far behind this is.
        let (info, samples) = cm_core::wav::read_frames_from(&self.track, self.next_frame, 48_000)
            .map_err(|e| CmError::internal(format!("reading the microphone file: {e}")))?;
        let channels = usize::from(info.channels.max(1));
        let frames = samples.len() / channels;
        if frames == 0 {
            return Ok(None);
        }
        self.next_frame += frames as u64;
        let mono: Vec<f32> = samples
            .chunks(channels)
            .map(|f| f.iter().sum::<f32>() / channels as f32)
            .collect();
        if self.resampler.is_none() {
            self.resampler = Some(StreamResampler::new(
                info.sample_rate,
                cm_ai::audio::SAMPLE_RATE,
                1,
            )?);
        }
        let mut at_16k = Vec::new();
        if let Some(r) = self.resampler.as_mut() {
            r.process(&mono, &mut at_16k)?;
        }
        Ok(Some(at_16k))
    }

    /// Takes what has been written since the last call.
    fn catch_up(&mut self) -> Result<(), CmError> {
        while let Some(at_16k) = self.next_block()? {
            self.history.push(&at_16k);
            for piece in self.cutter.push(&at_16k) {
                self.backlog.offer(piece);
            }
        }
        Ok(())
    }

    /// The fast engine: hands everything new to the reader.
    fn pump_tiny(&mut self, reader: &mut TinyReader<'_>) -> Result<(), CmError> {
        while let Some(at_16k) = self.next_block()? {
            reader.push(&at_16k);
        }
        Ok(())
    }

    /// Catches up and reads the waiting phrase, if any. `true` when one was read.
    fn step(
        &mut self,
        transcriber: &dyn Transcriber,
        language: Option<&str>,
        prompt: Option<&str>,
        text: &Mutex<Text>,
        stop: &AtomicBool,
    ) -> Result<bool, CmError> {
        self.catch_up()?;
        lock(text).dropped = self.backlog.dropped();
        let Some(piece) = self.backlog.take() else {
            return Ok(false);
        };
        let used = self.language.for_next(language).map(str::to_owned);
        let (lines, found) = read_piece_in(
            transcriber,
            &piece,
            &mut self.history,
            used.as_deref(),
            prompt,
            &mut |_| !stop.load(Ordering::SeqCst),
        )?;
        self.language.saw(language, used.as_deref(), &found);
        let offset = self.offset_s;
        lock(text).lines.extend(lines.into_iter().map(|l| LiveLine {
            start_s: l.start_s + offset,
            end_s: l.end_s + offset,
            ..l
        }));
        Ok(true)
    }
}

/// Setting: which engine reads the live transcript. `"whisper"` never uses the fast engine; any
/// other value (and no value) uses it when its files are installed for every language the user
/// speaks, or for any installed language when none is named.
pub const SETTING_LIVE_ENGINE: &str = "ai.live_engine";

/// Whether the fast engine reads, from the setting, the languages and what is installed.
fn use_fast_engine(settings: &Map<String, Value>, languages: &[String], dir: &Path) -> bool {
    match settings.get(SETTING_LIVE_ENGINE).and_then(Value::as_str) {
        Some("whisper") => false,
        _ => cm_ai::live_tiny::can_read(dir, languages),
    }
}

/// How the fast engine's reading ended.
enum FastEnd {
    /// The recording ended or the reading was stopped.
    Done,
    /// The machine could not keep up: Whisper reads from here on.
    Behind,
}

/// Reads the recording with the fast engine until it ends. `fall_back`: whether Whisper can take
/// over when the machine cannot keep up (the load stays above real time for two windows).
fn run_fast(
    set: &TinyModels,
    find: &dyn Fn() -> Option<Follower>,
    text: &Mutex<Text>,
    stop: &AtomicBool,
    fall_back: bool,
    follower: &mut Option<Follower>,
) -> FastEnd {
    let mut reader = TinyReader::new(set);
    let (mut failures, mut behind) = (0, 0);
    lock(text).engine = "tinyasr";
    while !stop.load(Ordering::SeqCst) {
        if follower.is_none() {
            *follower = find();
        }
        if let Some(f) = follower.as_mut() {
            match f.pump_tiny(&mut reader) {
                Ok(()) => failures = 0,
                Err(e) if !stop.load(Ordering::SeqCst) => {
                    log::warn!("live transcript: {e}");
                    failures += 1;
                    if failures >= MAX_FAILURES {
                        return FastEnd::Done;
                    }
                }
                Err(_) => {}
            }
            let offset = f.offset_s;
            let shift = |l: &LiveLine| LiveLine {
                start_s: l.start_s + offset,
                end_s: l.end_s + offset,
                text: l.text.clone(),
            };
            let mut t = lock(text);
            t.lines = reader.finals().iter().map(shift).collect();
            t.open = reader.open_line().as_ref().map(shift);
        }
        if let Some(load) = reader.load() {
            behind = if load > 0.9 { behind + 1 } else { 0 };
            if behind >= 2 && fall_back {
                log::warn!("live transcript: the fast engine reads at {load:.2} of real time; Whisper takes over");
                let mut t = lock(text);
                t.open = None;
                t.fell_back = true;
                t.engine = "whisper";
                return FastEnd::Behind;
            }
        }
        std::thread::sleep(REST);
    }
    FastEnd::Done
}

impl Inner {
    /// An audio recording started: reads it live when the setting is on and a small model is
    /// installed. Nothing is loaded or downloaded otherwise (VOC-3.AC6).
    /// The session is kept under `recording_id` (what the HUD and the tools ask with);
    /// `capture_id` names the folder being written.
    pub(super) async fn live_text_begin(
        &self,
        recording_id: &str,
        capture_id: &str,
    ) -> Result<(), DaemonError> {
        let settings = self.settings.all().unwrap_or_default();
        if !live_text_enabled(&settings) {
            return Ok(());
        }
        let list = self.model_list().await?;
        let whisper = LIVE_MODELS
            .iter()
            .find_map(|m| Self::pick_model(&list, Some(m)).ok());
        let language = super::jobs::languages_setting(Some(&settings));
        let languages: Vec<String> = language
            .as_deref()
            .map(|l| {
                l.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && *s != "auto")
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let live_dir = cm_ai::live_tiny::live_dir();
        let fast = use_fast_engine(&settings, &languages, &live_dir);
        if !fast && whisper.is_none() {
            no_model(recording_id);
            return Ok(());
        }
        let prompt = cm_ai::glossary::initial_prompt(&cm_ai::glossary::from_value(
            settings.get(cm_ai::glossary::SETTING_GLOSSARY),
        ));
        let original =
            cm_ai::pipeline::PipelineSettings::from_settings(&settings).transcribe_raw_mic;
        let (library, service, id, capture) = (
            self.library.clone(),
            self.ai.transcribe.clone(),
            recording_id.to_owned(),
            capture_id.to_owned(),
        );
        let text = Arc::new(Mutex::new(Text {
            engine: if fast { "tinyasr" } else { "whisper" },
            ..Text::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        if let Some(old) = lock(sessions()).insert(
            recording_id.to_owned(),
            Session {
                text: text.clone(),
                stop: stop.clone(),
            },
        ) {
            old.stop.store(true, Ordering::SeqCst);
        }
        let spawned = std::thread::Builder::new()
            .name("live-text".into())
            .spawn(move || {
                let mut follower: Option<Follower> = None;
                let find = || {
                    super::live::find_bundle(&library, &capture)
                        .and_then(|dir| Follower::open(&dir, original))
                };
                if fast {
                    match TinyModels::load(&live_dir, &languages) {
                        Ok(set) => {
                            if matches!(
                                run_fast(
                                    &set,
                                    &find,
                                    &text,
                                    &stop,
                                    whisper.is_some(),
                                    &mut follower
                                ),
                                FastEnd::Done
                            ) {
                                return;
                            }
                        }
                        Err(e) => {
                            log::warn!("no fast live transcript: {e}");
                            lock(&text).engine = "whisper";
                        }
                    }
                }
                let Some(model) = whisper else {
                    end(&id);
                    return;
                };
                let transcriber = match service.open_live(&model) {
                    Ok(t) => t,
                    Err(e) => {
                        log::warn!("no live transcript: {e}");
                        end(&id);
                        return;
                    }
                };
                let mut failures = 0;
                while !stop.load(Ordering::SeqCst) {
                    if follower.is_none() {
                        follower = find();
                    }
                    let read = follower.as_mut().map(|f| {
                        f.step(
                            transcriber.as_ref(),
                            language.as_deref(),
                            prompt.as_deref(),
                            &text,
                            &stop,
                        )
                    });
                    match read {
                        Some(Ok(true)) => failures = 0,
                        Some(Err(e)) if !stop.load(Ordering::SeqCst) => {
                            log::warn!("live transcript: {e}");
                            failures += 1;
                            if failures >= MAX_FAILURES {
                                break;
                            }
                            std::thread::sleep(REST);
                        }
                        _ => std::thread::sleep(REST),
                    }
                }
            });
        if let Err(e) = spawned {
            end(recording_id);
            return Err(DaemonError::Internal(e.to_string()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cm_ai::transcribe::{Pcm16k, Transcript, Word, TRANSCRIPT_VERSION};

    /// One word per phrase, over its whole length.
    struct OneWord;

    impl Transcriber for OneWord {
        fn transcribe(
            &self,
            audio: Pcm16k<'_>,
            _language: Option<&str>,
            _progress: &mut dyn FnMut(f32) -> bool,
        ) -> Result<Transcript, CmError> {
            let secs = audio.samples.len() as f64 / f64::from(cm_ai::audio::SAMPLE_RATE);
            Ok(Transcript {
                version: TRANSCRIPT_VERSION,
                language: "en".into(),
                model: "fake".into(),
                words: vec![Word {
                    text: "hello".into(),
                    start: audio.start + cm_ai::transcribe::media_secs(0.3),
                    end: audio.start + cm_ai::transcribe::media_secs(secs - 1.3),
                    confidence: 0.9,
                }],
                note: None,
                sounds: Vec::new(),
                segments: Vec::new(),
                dropped: Vec::new(),
            })
        }
    }

    fn tone(secs: f64, amp: f32) -> Vec<f32> {
        (0..(secs * 48_000.0) as usize)
            .map(|i| amp * (i as f32 * 0.1).sin())
            .collect()
    }

    /// VOC-3.AC3 and AC10: the file is followed as it grows, phrases that piled up are dropped and
    /// counted, and the recording's file is only read.
    #[test]
    fn voc_3_the_microphone_file_is_followed_as_it_grows() {
        let dir = std::env::temp_dir().join(format!("cm-live-text-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mic.wav");
        let mut writer = cm_core::wav::WavWriter::create(&path, 1, 48_000).unwrap();
        std::fs::write(
            dir.join("recording.lock"),
            r#"{"id":"rec_live","tracks":{"mic":{"file":"mic.wav","start":0}}}"#,
        )
        .unwrap();
        let mut follower = Follower::open(&dir, true).unwrap();
        let text = Mutex::new(Text::default());
        let stop = AtomicBool::new(false);
        let step = |f: &mut Follower| f.step(&OneWord, None, None, &text, &stop).unwrap();

        // Nothing but room yet.
        writer.write(&tone(2.0, 0.001)).unwrap();
        writer.patch().unwrap();
        assert!(!step(&mut follower));

        writer.write(&tone(2.0, 0.2)).unwrap();
        writer.write(&tone(2.0, 0.001)).unwrap();
        writer.patch().unwrap();
        assert!(step(&mut follower));
        {
            let t = lock(&text);
            assert_eq!(t.lines.len(), 1);
            assert!((t.lines[0].start_s - 2.1).abs() < 0.2, "{:?}", t.lines);
            assert_eq!(t.dropped, 0);
        }

        // Three phrases arrived while the reader was away: the newest is read.
        for _ in 0..3 {
            writer.write(&tone(2.0, 0.2)).unwrap();
            writer.write(&tone(2.0, 0.001)).unwrap();
        }
        writer.patch().unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(step(&mut follower));
        assert!(!step(&mut follower));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        {
            let t = lock(&text);
            assert_eq!(t.lines.len(), 2);
            assert_eq!(t.dropped, 2);
            assert!(t.lines[1].start_s > 13.0, "{:?}", t.lines);
        }
        drop(writer);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn voc_3_ac6_off_unless_turned_on_and_ac10_off_answers_so() {
        assert!(!live_text_enabled(&Map::new()));
        let mut on = Map::new();
        on.insert(SETTING_LIVE_TEXT.into(), Value::Bool(true));
        assert!(live_text_enabled(&on));
        assert_eq!(answer("rec_nothing", None), json!({ "enabled": false }));
        assert_eq!(dropped_pieces("rec_nothing"), None);

        no_model("rec_no_model");
        let why = |r| json!({ "enabled": false, "reason": r });
        assert_eq!(answer("rec_no_model", None), why("no_model"));
        // VOC-3.AC7: waiting is for this recording only.
        assert_eq!(wait_until_stop("rec_no_model"), why("waiting"));
        assert_eq!(wait_until_stop("rec_nothing"), json!({ "enabled": false }));
        end("rec_no_model");
        assert_eq!(answer("rec_no_model", None), json!({ "enabled": false }));
    }

    /// 0.4.2 N1: the fast engine reads when the setting and what is installed say so.
    #[test]
    fn the_fast_engine_is_chosen_by_the_setting_and_the_installed_files() {
        let dir = std::env::temp_dir().join(format!("cm-live-fast-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["vi.tzf", "en-es-it-pt.tzf", cm_ai::live_tiny::VAD_FILE] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let set = |v: Value| match v {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        let l = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // By default: when every named language is installed, or any is when none is named.
        assert!(use_fast_engine(&set(json!({})), &l(&["en", "vi"]), &dir));
        assert!(!use_fast_engine(&set(json!({})), &l(&["en", "ja"]), &dir));
        assert!(use_fast_engine(&set(json!({})), &[], &dir));
        assert!(use_fast_engine(
            &set(json!({"ai.live_engine": "auto"})),
            &[],
            &dir
        ));
        // Never.
        let off = set(json!({"ai.live_engine": "whisper"}));
        assert!(!use_fast_engine(&off, &l(&["vi"]), &dir));
        std::fs::remove_dir_all(&dir).ok();
    }
}
