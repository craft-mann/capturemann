//! The fast live engine (0.4.2 N1): tinyasr reads the microphone while it is recorded and shows a
//! word about 0.4 s after it is spoken, where the Whisper live reader shows a phrase after a pause.
//!
//! The recognizer is the vendored crate `vendor/tinyasr` (Apache-2.0, no dependencies, INT4
//! Zipformer models of 30 to 40 MB, one language per session). Its files live in
//! `<config dir>/ai/live/`:
//!
//! * `<codes>.tzf`, one recognizer per language group, named by the codes it reads (`vi.tzf`,
//!   `en-es-it-pt.tzf`),
//! * `silero_vad.onnx` (MIT), the speech detector the recognizer needs,
//! * `tinylid.bin` (optional), which tells the languages apart when the user speaks more than one.
//!
//! One language is read at a time. With several to choose from, the language is found on the first
//! seconds of speech and looked for again every six seconds; two answers in a row for another
//! language switch the reading, and the seconds read in the wrong language are read again.
//!
//! The lines have the shape of the Whisper reader's ([`LiveLine`]): final ones, and one open line
//! that grows while the sentence is spoken.

use std::path::{Path, PathBuf};
use std::time::Instant;

use cm_core::CmError;
use tinyasr::{Event, Models, Options, Session, Word};

use crate::live_text::LiveLine;

/// The speech detector.
pub const VAD_FILE: &str = "silero_vad.onnx";
/// The language detector (optional).
pub const LID_FILE: &str = "tinylid.bin";

/// How much recent sound is kept for finding the language again.
const RECENT_SECS: usize = 16;
/// The sound the language is looked for in.
const LOOK_SECS: usize = 8;
/// Speech needed before the first language is chosen.
const FIRST_LANGUAGE_SECS: usize = 4;
/// The audio kept while no language is chosen yet.
const PENDING_MAX_SECS: usize = 30;
/// How often the language is looked for again.
const RECHECK_SECS: f64 = 6.0;
/// The detector always names the likeliest of the languages; below this it is not trusted at all.
const MIN_CONFIDENCE: f32 = 0.25;
/// From this on one answer for another language switches the reading at once; below it two in a
/// row are needed.
const SURE_CONFIDENCE: f32 = 0.75;
/// Sound before the first answer for another language that is read again in it.
const SWITCH_MARGIN_SECS: f64 = 2.0;
/// A pause after which the next word starts a new line.
const LINE_GAP_SECS: f64 = 1.0;
/// A line is cut after this many words even when the speaker does not pause.
const LINE_MAX_WORDS: usize = 24;
/// An open (not final) stretch longer than this is cut: a signal with no pause in it (a clipped or
/// very noisy microphone) would otherwise keep one line open for ever and show nothing final.
const OPEN_MAX_SECS: f64 = 20.0;
/// What stays open when it is cut: the newest words, which the recognizer may still change.
const OPEN_KEEP_SECS: f64 = 8.0;
/// Seconds of sound over which the load is measured.
const LOAD_WINDOW_SECS: f64 = 20.0;

const RATE: usize = crate::audio::SAMPLE_RATE as usize;

/// `<config dir>/ai/live`.
pub fn live_dir() -> PathBuf {
    crate::model::ModelStore::default_root().join("live")
}

/// The base subtag of a language code, lower case: `"en-US"` is `"en"`.
fn base(lang: &str) -> String {
    lang.trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// The language codes a model file reads, from its name (`en-es-it-pt.tzf`).
pub fn codes_of(file: &Path) -> Vec<String> {
    file.file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.split('-').map(str::to_ascii_lowercase).collect())
        .unwrap_or_default()
}

/// The recognizer files in `dir`, by name.
pub fn model_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("tzf"))
        .collect();
    files.sort();
    files
}

/// The installed recognizer that reads `lang`.
pub fn model_for(dir: &Path, lang: &str) -> Option<PathBuf> {
    let want = base(lang);
    model_files(dir)
        .into_iter()
        .find(|f| codes_of(f).contains(&want))
}

/// Whether the live reader can read `languages` with this engine: the speech detector and a
/// recognizer for each language (any recognizer when no language is named).
pub fn can_read(dir: &Path, languages: &[String]) -> bool {
    if !dir.join(VAD_FILE).is_file() {
        return false;
    }
    if languages.is_empty() {
        return !model_files(dir).is_empty();
    }
    languages.iter().all(|l| model_for(dir, l).is_some())
}

/// A recognizer loaded into memory.
struct Loaded {
    codes: Vec<String>,
    models: Models,
}

/// The loaded files of one recording's reading. Loading takes a moment and about 120 MB per
/// recognizer; it is done once, on the reading thread.
pub struct TinyModels {
    loaded: Vec<Loaded>,
    lid: Option<tinyasr::lid::Model>,
    /// The languages that may be heard, as the recognizers take them.
    candidates: Vec<String>,
}

impl TinyModels {
    /// Loads the recognizers of `languages` (all installed ones when none is named).
    pub fn load(dir: &Path, languages: &[String]) -> Result<TinyModels, CmError> {
        let vad = dir.join(VAD_FILE);
        let files: Vec<PathBuf> = if languages.is_empty() {
            model_files(dir)
        } else {
            let mut v: Vec<PathBuf> = Vec::new();
            for l in languages {
                if let Some(f) = model_for(dir, l) {
                    if !v.contains(&f) {
                        v.push(f);
                    }
                }
            }
            v
        };
        if files.is_empty() {
            return Err(CmError::internal("no live recognizer is installed"));
        }
        let threads = std::thread::available_parallelism()
            .map(|n| n.get() / 2)
            .unwrap_or(1)
            .clamp(1, 4);
        let mut loaded = Vec::new();
        for f in &files {
            let mut m = Models::load_file(f, &vad)
                .map_err(|e| CmError::internal(format!("loading {}: {e}", f.display())))?;
            m.set_threads(threads);
            loaded.push(Loaded {
                codes: codes_of(f),
                models: m,
            });
        }
        let candidates: Vec<String> = if languages.is_empty() {
            loaded.iter().flat_map(|l| l.codes.clone()).collect()
        } else {
            languages.iter().map(|l| base(l)).collect()
        };
        let lid = if candidates.len() > 1 {
            std::fs::read(dir.join(LID_FILE))
                .ok()
                .and_then(|b| tinyasr::lid::Model::from_bytes(&b).ok())
                .map(|mut m| {
                    if let Ok(v) = std::fs::read(&vad) {
                        let _ = m.set_vad(&v);
                    }
                    m
                })
        } else {
            None
        };
        Ok(TinyModels {
            loaded,
            lid,
            candidates,
        })
    }

    /// Which of the languages is spoken in `audio` (16 kHz mono) and how sure that is; `None`
    /// without a detector or without speech.
    pub fn detect(&self, audio: &[f32]) -> Option<(String, f32)> {
        let lid = self.lid.as_ref()?;
        let cands: Vec<&str> = self.candidates.iter().map(String::as_str).collect();
        lid.detect(audio, &cands)
    }

    fn model_of(&self, lang: &str) -> Option<&Loaded> {
        let want = base(lang);
        self.loaded.iter().find(|l| l.codes.contains(&want))
    }
}

/// One word, in seconds of the recording.
#[derive(Debug, Clone, PartialEq)]
struct W {
    text: String,
    start: f64,
    end: f64,
    join: bool,
}

fn line_of(words: &[W]) -> Option<LiveLine> {
    let first = words.first()?;
    let mut text = String::new();
    for (i, w) in words.iter().enumerate() {
        if i > 0 && !w.join {
            text.push(' ');
        }
        text.push_str(&w.text);
    }
    let text = text.trim().to_owned();
    (!text.is_empty()).then(|| LiveLine {
        start_s: first.start,
        end_s: words.last().map_or(first.end, |w| w.end),
        text,
    })
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end()
        .ends_with(['.', '?', '!', '…', '。', '？', '！'])
}

/// The lines that grow out of the recognizer's events.
#[derive(Debug, Default)]
struct Lines {
    finals: Vec<LiveLine>,
    /// Final words of the line being spoken.
    cur: Vec<W>,
    /// Words not final yet.
    open: Vec<W>,
    /// Words that ended before this were made final by the cut of a long open stretch; the
    /// recognizer's own commit of them is skipped.
    forced_until: f64,
}

impl Lines {
    fn flush(&mut self) {
        if let Some(l) = line_of(&self.cur) {
            self.finals.push(l);
        }
        self.cur.clear();
    }

    fn add_final(&mut self, w: W) {
        if w.end <= self.forced_until + 0.05 {
            return;
        }
        let gap = self.cur.last().map(|p| w.start - p.end);
        if !self.cur.is_empty()
            && (gap.is_some_and(|g| g > LINE_GAP_SECS) || self.cur.len() >= LINE_MAX_WORDS)
        {
            self.flush();
        }
        let stop = ends_sentence(&w.text);
        self.cur.push(w);
        if stop {
            self.flush();
        }
    }

    /// `at`: the recording time of the session's first sample.
    fn on_event(&mut self, ev: Event, at: f64) {
        let conv = |w: &Word| W {
            text: w.text.clone(),
            start: at + f64::from(w.start),
            end: at + f64::from(w.end),
            join: w.join,
        };
        match ev {
            Event::Commit(words) => {
                for w in &words {
                    self.add_final(conv(w));
                }
            }
            Event::Replace(_) => {}
            Event::Partial { open, tail } => {
                self.open = open.iter().chain(tail.iter()).map(conv).collect();
                self.cut_long_open();
            }
            Event::Eou { p, .. } => {
                if p >= 0.5 {
                    self.flush();
                }
            }
        }
    }

    /// Makes the older part of a very long open stretch final, so a signal without pauses still
    /// gives finished lines (the newest [`OPEN_KEEP_SECS`] stay open).
    fn cut_long_open(&mut self) {
        let (Some(first), Some(last)) = (self.open.first(), self.open.last()) else {
            return;
        };
        if last.end - first.start <= OPEN_MAX_SECS {
            return;
        }
        let edge = last.end - OPEN_KEEP_SECS;
        let n = self.open.iter().take_while(|w| w.end <= edge).count();
        if n == 0 {
            return;
        }
        let old: Vec<W> = self.open.drain(..n).collect();
        let until = old.last().map_or(0.0, |w| w.end);
        for w in old {
            self.add_final(w);
        }
        self.flush();
        self.forced_until = self.forced_until.max(until);
    }

    /// Drops what was read at or after `t` (it is read again in another language).
    fn forget_from(&mut self, t: f64) {
        self.finals.retain(|l| l.start_s < t);
        self.cur.retain(|w| w.start < t);
        self.open.clear();
        self.forced_until = self.forced_until.min(t);
    }

    /// The line being spoken: its final words and the open ones.
    fn open_line(&self) -> Option<LiveLine> {
        let all: Vec<W> = self.cur.iter().chain(self.open.iter()).cloned().collect();
        line_of(&all)
    }
}

struct Active<'m> {
    lang: String,
    session: Session<'m>,
    /// Recording time of the session's first sample.
    start_s: f64,
}

/// Reads sound as it comes. Feed it 16 kHz mono; ask it for lines.
pub struct TinyReader<'m> {
    set: &'m TinyModels,
    active: Option<Active<'m>>,
    lines: Lines,
    /// Seconds of sound fed so far.
    fed: f64,
    recent: Vec<f32>,
    /// Sound before a language was chosen, and where it starts.
    pending: Vec<f32>,
    pending_start: f64,
    next_check: f64,
    strike: Option<(String, f64)>,
    spent: f64,
    window_audio: f64,
    window_spent: f64,
}

impl<'m> TinyReader<'m> {
    pub fn new(set: &'m TinyModels) -> Self {
        TinyReader {
            set,
            active: None,
            lines: Lines::default(),
            fed: 0.0,
            recent: Vec::new(),
            pending: Vec::new(),
            pending_start: 0.0,
            next_check: RECHECK_SECS,
            strike: None,
            spent: 0.0,
            window_audio: 0.0,
            window_spent: 0.0,
        }
    }

    /// The language being read, once one is chosen.
    pub fn language(&self) -> Option<&str> {
        self.active.as_ref().map(|a| a.lang.as_str())
    }

    /// Adds sound (16 kHz, mono).
    pub fn push(&mut self, x: &[f32]) {
        if x.is_empty() {
            return;
        }
        let started = Instant::now();
        let secs = x.len() as f64 / RATE as f64;
        self.recent.extend_from_slice(x);
        if self.recent.len() > RECENT_SECS * RATE {
            let cut = self.recent.len() - RECENT_SECS * RATE;
            self.recent.drain(..cut);
        }
        if self.active.is_some() {
            self.feed(x);
            self.fed += secs;
            self.look_again();
        } else {
            if self.pending.is_empty() {
                self.pending_start = self.fed;
            }
            self.pending.extend_from_slice(x);
            if self.pending.len() > PENDING_MAX_SECS * RATE {
                let cut = self.pending.len() - PENDING_MAX_SECS * RATE;
                self.pending.drain(..cut);
                self.pending_start += cut as f64 / RATE as f64;
            }
            self.fed += secs;
            self.start();
        }
        let took = started.elapsed().as_secs_f64();
        self.spent += took;
        self.window_audio += secs;
        self.window_spent += took;
    }

    fn feed(&mut self, x: &[f32]) {
        let Some(a) = self.active.as_mut() else {
            return;
        };
        for ev in a.session.push(x) {
            self.lines.on_event(ev, a.start_s);
        }
    }

    fn open_session(&mut self, lang: &str, start_s: f64) -> bool {
        let Some(model) = self.set.model_of(lang) else {
            return false;
        };
        match Session::new(&model.models, lang, Options::default()) {
            Ok(session) => {
                self.active = Some(Active {
                    lang: lang.to_owned(),
                    session,
                    start_s,
                });
                true
            }
            Err(e) => {
                log::warn!("live reader: {e}");
                false
            }
        }
    }

    /// Chooses the first language and starts reading what was kept.
    fn start(&mut self) {
        let lang = match (&self.set.lid, self.set.candidates.len()) {
            (_, 0) => return,
            (_, 1) | (None, _) => self.set.candidates[0].clone(),
            (Some(lid), _) => {
                if self.pending.len() < FIRST_LANGUAGE_SECS * RATE {
                    return;
                }
                let cands: Vec<&str> = self.set.candidates.iter().map(String::as_str).collect();
                match lid.detect(&self.pending, &cands) {
                    Some((l, _)) => l,
                    None => return,
                }
            }
        };
        let start = self.pending_start;
        if self.open_session(&lang, start) {
            let pending = std::mem::take(&mut self.pending);
            self.feed(&pending);
        }
    }

    /// Every few seconds: is another language being spoken?
    fn look_again(&mut self) {
        let Some(lid) = self.set.lid.as_ref() else {
            return;
        };
        if self.fed < self.next_check {
            return;
        }
        self.next_check = self.fed + RECHECK_SECS;
        if self.recent.len() < 5 * RATE {
            return;
        }
        let cands: Vec<&str> = self.set.candidates.iter().map(String::as_str).collect();
        let window = &self.recent[self.recent.len().saturating_sub(LOOK_SECS * RATE)..];
        let heard = lid.detect(window, &cands);
        if std::env::var_os("LIVE_TINY_DEBUG").is_some() {
            eprintln!("lid at {:.1}s: {heard:?}", self.fed);
        }
        let current = self.active.as_ref().map(|a| base(&a.lang));
        let window_start = self.fed - window.len() as f64 / RATE as f64;
        match heard {
            Some((l, p)) if p >= MIN_CONFIDENCE && Some(base(&l)) != current => {
                let first = match self.strike.take() {
                    Some((s, at)) if s == l => Some(at),
                    _ => None,
                };
                if let Some(at) = first {
                    self.switch_to(&l, at - SWITCH_MARGIN_SECS);
                } else if p >= SURE_CONFIDENCE {
                    self.switch_to(&l, window_start - SWITCH_MARGIN_SECS);
                } else {
                    self.strike = Some((l, window_start));
                }
            }
            _ => self.strike = None,
        }
    }

    /// Reads again in `lang` from `from` (recording time, as far back as the kept sound goes).
    fn switch_to(&mut self, lang: &str, from: f64) {
        if self.set.model_of(lang).is_none() {
            return;
        }
        let kept_from = self.fed - self.recent.len() as f64 / RATE as f64;
        let from = from.max(kept_from);
        let skip = (((from - kept_from) * RATE as f64) as usize).min(self.recent.len());
        let audio = self.recent[skip..].to_vec();
        self.lines.forget_from(from);
        self.active = None;
        if self.open_session(lang, from) {
            self.feed(&audio);
        }
    }

    /// The final lines, in recording time.
    pub fn finals(&self) -> &[LiveLine] {
        &self.lines.finals
    }

    /// The line being spoken, not final yet.
    pub fn open_line(&self) -> Option<LiveLine> {
        self.lines.open_line()
    }

    /// Time spent reading and sound read, in seconds, since the start.
    pub fn totals(&self) -> (f64, f64) {
        (self.spent, self.fed)
    }

    /// How much of real time the reading takes over the last [`LOAD_WINDOW_SECS`] of sound, once
    /// that much has come (then the window starts again). Above 1 the reader falls behind.
    pub fn load(&mut self) -> Option<f64> {
        if self.window_audio < LOAD_WINDOW_SECS {
            return None;
        }
        let load = self.window_spent / self.window_audio;
        self.window_audio = 0.0;
        self.window_spent = 0.0;
        Some(load)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str, start: f32, end: f32) -> Word {
        Word {
            text: text.into(),
            start,
            end,
            join: false,
        }
    }

    #[test]
    fn codes_come_from_the_file_name() {
        assert_eq!(
            codes_of(Path::new("/x/en-es-it-pt.tzf")),
            ["en", "es", "it", "pt"]
        );
        assert_eq!(codes_of(Path::new("vi.tzf")), ["vi"]);
    }

    #[test]
    fn a_model_is_found_by_the_base_language() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["vi.tzf", "en-es-it-pt.tzf", "readme.txt"] {
            std::fs::write(dir.path().join(f), b"x").unwrap();
        }
        assert!(model_for(dir.path(), "vi").is_some());
        assert!(model_for(dir.path(), "en-US").is_some());
        assert!(model_for(dir.path(), "pt").is_some());
        assert!(model_for(dir.path(), "ja").is_none());
        let l = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(!can_read(dir.path(), &l(&["vi"])), "no speech detector yet");
        std::fs::write(dir.path().join(VAD_FILE), b"x").unwrap();
        assert!(can_read(dir.path(), &l(&["vi", "en"])));
        assert!(!can_read(dir.path(), &l(&["vi", "ja"])));
        assert!(can_read(dir.path(), &[]));
    }

    #[test]
    fn final_words_make_a_line_at_a_full_stop_or_a_pause() {
        let mut l = Lines::default();
        l.on_event(
            Event::Commit(vec![w("Hello", 0.0, 0.4), w("there.", 0.5, 0.9)]),
            10.0,
        );
        assert_eq!(l.finals.len(), 1);
        assert_eq!(l.finals[0].text, "Hello there.");
        assert!((l.finals[0].start_s - 10.0).abs() < 1e-6);
        assert!((l.finals[0].end_s - 10.9).abs() < 1e-6);
        // No full stop, but a pause of two seconds before the next word.
        l.on_event(
            Event::Commit(vec![w("Xin", 2.0, 2.3), w("chào", 2.4, 2.7)]),
            10.0,
        );
        assert_eq!(l.finals.len(), 1);
        assert_eq!(l.open_line().unwrap().text, "Xin chào");
        l.on_event(Event::Commit(vec![w("bạn", 5.0, 5.3)]), 10.0);
        assert_eq!(l.finals.len(), 2);
        assert_eq!(l.finals[1].text, "Xin chào");
    }

    #[test]
    fn a_stretch_without_a_pause_is_cut_into_finished_lines() {
        // A signal with no pause (clipped microphone): the recognizer keeps everything open.
        let mut l = Lines::default();
        let words = |from: usize, to: usize| -> Vec<Word> {
            (from..to)
                .map(|i| w(&format!("w{i}"), i as f32, i as f32 + 0.5))
                .collect()
        };
        for n in [10usize, 21, 30, 40] {
            l.on_event(
                Event::Partial {
                    open: words(0, n - 2),
                    tail: words(n - 2, n),
                },
                0.0,
            );
        }
        assert!(
            !l.finals.is_empty(),
            "no finished line from 40 s of open words"
        );
        let last_final_end = l.finals.last().unwrap().end_s;
        let open = l.open_line().unwrap();
        // What stays open is the newest part, and nothing is shown twice.
        assert!(
            open.start_s >= last_final_end - 1e-6,
            "{open:?} vs {last_final_end}"
        );
        assert!(open.end_s > 39.0);
        // The recognizer later commits the same words: they are not added again.
        let before = l.finals.len();
        l.on_event(Event::Commit(words(0, 5)), 0.0);
        assert_eq!(l.finals.len(), before);
    }

    #[test]
    fn the_open_line_is_the_final_words_and_the_words_not_final_yet() {
        let mut l = Lines::default();
        l.on_event(Event::Commit(vec![w("We", 0.0, 0.2)]), 0.0);
        l.on_event(
            Event::Partial {
                open: vec![w("will", 0.3, 0.5)],
                tail: vec![w("ship", 0.6, 0.9)],
            },
            0.0,
        );
        let open = l.open_line().unwrap();
        assert_eq!(open.text, "We will ship");
        assert!((open.end_s - 0.9).abs() < 1e-6);
        // The next partial replaces the last one.
        l.on_event(
            Event::Partial {
                open: vec![],
                tail: vec![],
            },
            0.0,
        );
        assert_eq!(l.open_line().unwrap().text, "We");
    }

    #[test]
    fn an_end_of_turn_closes_the_line_and_a_wrong_language_is_forgotten() {
        let mut l = Lines::default();
        l.on_event(Event::Commit(vec![w("one", 0.0, 0.2)]), 0.0);
        l.on_event(Event::Eou { at: 1.0, p: 0.9 }, 0.0);
        assert_eq!(l.finals.len(), 1);
        l.on_event(
            Event::Commit(vec![w("two", 3.0, 3.2), w("three.", 3.3, 3.6)]),
            0.0,
        );
        assert_eq!(l.finals.len(), 2);
        l.forget_from(2.0);
        assert_eq!(l.finals.len(), 1);
        assert_eq!(l.finals[0].text, "one");
    }

    #[test]
    fn joined_words_have_no_space_before_them() {
        let words = vec![
            W {
                text: "no".into(),
                start: 0.0,
                end: 0.1,
                join: false,
            },
            W {
                text: "!".into(),
                start: 0.1,
                end: 0.2,
                join: true,
            },
        ];
        assert_eq!(line_of(&words).unwrap().text, "no!");
    }
}
