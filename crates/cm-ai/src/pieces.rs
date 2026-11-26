//! Transcribing long audio piece by piece (AI-1), and noticing when a piece is a repetition loop.
//!
//! Whisper reads audio in 30 second windows and conditions each window on the text of the one
//! before it. On a long recording that lets one bad window poison everything after it: on Oct 28,
//! 2026 an 88 minute Vietnamese recording on Large v3 came back with one phrase repeated 2,480
//! times from 5:35 to the end (96% of the transcript), and the safeguards inside whisper.cpp never
//! fired because the repeated text was decoded with high confidence. The glossary has the same
//! problem the other way round: it is only in the first windows' prompt and is pushed out of the
//! rolling context after a few of them.
//!
//! So a long recording is cut at the quietest point near every [`PIECE_SECS`], and each piece is a
//! run of its own: no loop can pass a piece boundary, and the glossary starts every piece. Every
//! piece is then checked for loops ([`is_degenerate`]). A piece that loops is cut in half at a
//! quiet point and each half is transcribed again (up to [`MAX_SPLIT_DEPTH`] levels); if a piece
//! still loops, its repeats are collapsed to one occurrence ([`collapse_repeats`]) rather than
//! stored by the thousand. Pure of any engine: it only needs a [`Transcriber`].

use std::ops::Range;

mod checks;
pub mod gate;
mod live;
pub use checks::{
    drop_soft_repeats, fold, repeat_regions, soft_loop_words, Badness, SOFT_LOOP_WORDS,
};
pub use live::{LiveCheckpoint, LiveTranscription};

use cm_core::CmError;
use serde::{Deserialize, Serialize};

use std::sync::Arc;

use crate::audio::{AudioSource, LevelIndex, SliceSource, Window, SAMPLE_RATE};
use crate::transcribe::{media_secs, Pcm16k, Transcriber, Transcript, Word, TRANSCRIPT_VERSION};

/// The target length of a piece, in seconds.
pub const PIECE_SECS: f64 = 300.0;
/// Audio up to this long is one piece (cutting short audio only costs context).
pub const LONG_AUDIO_SECS: f64 = 600.0;
/// How far from the target a cut may move to find a quiet spot, in seconds.
const SEARCH_SECS: f64 = 20.0;
/// How many times a looping piece may be cut in half again.
pub const MAX_SPLIT_DEPTH: usize = 3;
/// A piece shorter than this is not cut in half again, in seconds.
const MIN_SPLIT_SECS: f64 = 20.0;

fn samples_of(secs: f64) -> usize {
    (secs * f64::from(SAMPLE_RATE)).round() as usize
}

/// Where a recording is cut: the pieces, in order, covering the whole audio without a gap or an
/// overlap. Audio up to [`LONG_AUDIO_SECS`] is a single piece; longer audio is cut at the quietest
/// spot within [`SEARCH_SECS`] of every [`PIECE_SECS`], so every piece is between half and one and
/// a half piece long. (The cut is found in the level index, see [`LevelIndex::quietest`].)
pub fn plan(samples: &[f32]) -> Vec<Range<usize>> {
    plan_in(&LevelIndex::from_samples(samples), 0..samples.len())
}

/// [`plan`] over the part `span` of an indexed recording; the ranges are absolute.
fn plan_in(idx: &LevelIndex, span: Range<usize>) -> Vec<Range<usize>> {
    if span.len() <= samples_of(LONG_AUDIO_SECS) {
        #[allow(clippy::single_range_in_vec_init)]
        return vec![span];
    }
    let mut out = Vec::new();
    let mut from = span.start;
    while let Some(cut) = cut_in(idx, from, span.end) {
        out.push(from..cut);
        from = cut;
    }
    out.push(from..span.end);
    out
}

/// A run of digital silence ([`crate::audio::DIGITAL_ZERO`]) at least this long (seconds) is not
/// given to Whisper (BUG-10: after a long muted stretch, which is exact zeros, Whisper wrote text
/// nobody said). Shorter runs stay in the audio. Only digital silence is cut: a quiet stretch found
/// by level is not (an earlier trial removed real speech, see the transcription study 0.2.7, c).
pub const MIN_ZERO_RUN_SECS: f64 = 1.0;
/// When runs were cut, a span between them shorter than this (seconds) holds no speech worth a
/// reading and is skipped.
const MIN_SPAN_SECS: f64 = 0.2;

/// The runs of digital silence of at least [`MIN_ZERO_RUN_SECS`] in `samples`.
pub fn zero_runs(samples: &[f32]) -> Vec<Range<usize>> {
    let min = samples_of(MIN_ZERO_RUN_SECS);
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, s) in samples.iter().enumerate() {
        let zero = s.abs() < crate::audio::DIGITAL_ZERO;
        match (zero, start) {
            (true, None) => start = Some(i),
            (false, Some(a)) => {
                if i - a >= min {
                    out.push(a..i);
                }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(a) = start {
        if samples.len() - a >= min {
            out.push(a..samples.len());
        }
    }
    out
}

/// [`plan`] over the spans between the long runs of digital silence ([`zero_runs`]): each span is
/// planned on its own, so no piece contains a long zero run, and the ranges index `samples` (times
/// stay in file time). Audio without such a run is planned exactly as [`plan`]; audio that is all
/// silence has no piece.
pub fn plan_spans(samples: &[f32]) -> Vec<Range<usize>> {
    plan_index(&LevelIndex::from_samples(samples))
}

/// [`plan_spans`] from the level index of the recording, built in one streaming pass: the way a
/// long file is planned without holding it.
pub fn plan_index(idx: &LevelIndex) -> Vec<Range<usize>> {
    let runs = idx.zero_runs();
    if runs.is_empty() {
        return plan_in(idx, 0..idx.total());
    }
    let mut spans = Vec::new();
    let mut at = 0usize;
    for r in runs {
        spans.push(at..r.start);
        at = r.end;
    }
    spans.push(at..idx.total());
    let min = samples_of(MIN_SPAN_SECS);
    spans
        .into_iter()
        .filter(|s| s.len() >= min)
        .flat_map(|s| plan_in(idx, s))
        .collect()
}

/// Where the piece that starts at `from` ends, when more than one and a half pieces remain before
/// `end` (the rule of [`plan`]): the quietest spot within [`SEARCH_SECS`] of the target. `None`:
/// the rest is the last piece.
fn cut_in(idx: &LevelIndex, from: usize, end: usize) -> Option<usize> {
    let (piece, search) = (samples_of(PIECE_SECS), samples_of(SEARCH_SECS));
    if end.saturating_sub(from) > piece + piece / 2 {
        let target = from + piece;
        Some(idx.quietest(target - search, (target + search).min(end)))
    } else {
        None
    }
}

/// [`cut_in`] over a whole index: the live path asks it on the part of the file written so far,
/// which is why only the audio after `from` plus the search distance matters.
pub(crate) fn plan_cut_idx(idx: &LevelIndex, from: usize) -> Option<usize> {
    cut_in(idx, from, idx.total())
}

/// A word as it is compared for repetition: lower case, letters and digits only.
fn token(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A stretch of words that is one group of words said again and again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    /// Index of the first word.
    pub start: usize,
    /// Words in the repeated group.
    pub unit: usize,
    /// How many times it is said in a row.
    pub count: usize,
}

impl Run {
    /// Words the run covers.
    pub fn len(&self) -> usize {
        self.unit * self.count
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

const MAX_UNIT: usize = 8;

/// How many repeats in a row make a run: a single word has to be said 8 times (people do say
/// "yeah yeah yeah"), a group of words 4 times, and a run has to cover at least 8 words.
fn is_run(unit: usize, count: usize) -> bool {
    count >= if unit == 1 { 8 } else { 4 } && unit * count >= 8
}

/// The runs of repeated word groups in `words` (a group of 1 to 8 words said four or more times
/// in a row; a single word eight or more times).
pub fn find_runs(words: &[Word]) -> Vec<Run> {
    let tokens: Vec<String> = words.iter().map(|w| token(&w.text)).collect();
    let n = tokens.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let mut best: Option<Run> = None;
        for unit in 1..=MAX_UNIT {
            if i + unit * 2 > n {
                break;
            }
            let mut count = 1;
            while i + (count + 1) * unit <= n
                && tokens[i + count * unit..i + (count + 1) * unit] == tokens[i..i + unit]
            {
                count += 1;
            }
            if is_run(unit, count) && best.is_none_or(|b| unit * count > b.len()) {
                best = Some(Run {
                    start: i,
                    unit,
                    count,
                });
            }
        }
        match best {
            Some(r) => {
                i += r.len();
                out.push(r);
            }
            None => i += 1,
        }
    }
    out
}

/// Whether a piece's words are mostly a repetition loop: a quarter or more of its words (at least
/// 20 words in all) sit in runs, or one run alone is 40 words or more. A few repeated phrases in
/// real speech never come near this.
pub fn is_degenerate(words: &[Word]) -> bool {
    let runs = find_runs(words);
    let in_runs: usize = runs.iter().map(Run::len).sum();
    let longest = runs.iter().map(Run::len).max().unwrap_or(0);
    (words.len() >= 20 && in_runs * 4 >= words.len()) || longest >= 40
}

/// `words` with every run kept once: the first occurrence stays, the rest are dropped. Returns the
/// words and how many were dropped.
pub fn collapse_repeats(words: Vec<Word>) -> (Vec<Word>, usize) {
    let runs = find_runs(&words);
    if runs.is_empty() {
        return (words, 0);
    }
    let mut drop = vec![false; words.len()];
    let mut dropped = 0;
    for r in &runs {
        for flag in &mut drop[r.start + r.unit..r.start + r.len()] {
            *flag = true;
            dropped += 1;
        }
    }
    let kept = words
        .into_iter()
        .zip(drop)
        .filter_map(|(w, d)| (!d).then_some(w))
        .collect();
    (kept, dropped)
}

/// Where a run over the pieces stood after finishing a piece, so a job that was held (a recording
/// started) or interrupted can go on from there instead of from the first piece (seen on Oct 28,
/// 2026: a transcription of an 88 minute recording at 7x% started over from 0% when the user began
/// a new recording). The words are in file time, as the run returns them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Checkpoint {
    /// Length of the audio, in samples, and how many pieces it is cut into: a checkpoint of other
    /// audio (the track changed) is not used.
    pub total_samples: usize,
    pub pieces: usize,
    /// Pieces finished, in order.
    pub done: usize,
    /// Samples the finished pieces cover (the end of the last one), for the partial transcript
    /// (AI-1.AC6). 0 in a checkpoint saved by an older build: then it is estimated from `done`.
    #[serde(default)]
    pub covered_samples: usize,
    /// The words of the finished pieces.
    pub words: Vec<Word>,
    /// The language fixed so far (asked for, or heard in the first piece).
    pub language: Option<String>,
    /// Language, model and note of the first piece.
    pub first: Option<(String, String, Option<String>)>,
    pub split: usize,
    pub repeats_dropped: usize,
    #[serde(default)]
    pub other_audio: usize,
    #[serde(default)]
    pub other_audio_kept: usize,
    #[serde(default)]
    pub broken_reread: usize,
    #[serde(default)]
    pub broken_dropped: usize,
    #[serde(default)]
    pub gaps_reread: usize,
    #[serde(default)]
    pub gaps_filled: usize,
    /// Sound entries of the finished pieces.
    #[serde(default)]
    pub sounds: Vec<crate::transcribe::Sound>,
}

/// What a run over all the pieces did, beyond the words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PiecesReport {
    /// Pieces the audio was cut into at the start.
    pub pieces: usize,
    /// Pieces that looped and were cut in half and transcribed again.
    pub split: usize,
    /// Words dropped from loops that survived the splitting.
    pub repeats_dropped: usize,
    /// Pieces that were bad (a loop or a soft loop) and read again from the other
    /// audio.
    pub other_audio: usize,
    /// Of those, the ones where the other reading was better and was kept.
    pub other_audio_kept: usize,
    /// Stretches with broken or hopeless words (U+FFFD, a foreign script on low confidence, a run
    /// of near-zero confidence) that were read again on their own, and the ones where the new
    /// reading replaced the old.
    pub broken_reread: usize,
    pub broken_reread_kept: usize,
    /// Words dropped or cleaned because they are not text (see [`crate::failure_kinds`]).
    pub broken_dropped: usize,
    /// Stretches of speech-like level with no words, read again on their own, and the ones that
    /// got words.
    pub gaps_reread: usize,
    pub gaps_filled: usize,
}

/// The same audio from the other source (the original microphone when the noise-reduced copy is
/// read, and the reverse), made only when a piece needs it.
pub type OtherAudio<'p> = Option<&'p mut dyn FnMut() -> Option<Vec<f32>>>;

/// [`OtherAudio`] read by window: the source is opened when a piece needs it.
pub type OtherSource<'p> = Option<&'p mut dyn FnMut() -> Option<Box<dyn AudioSource>>>;

/// Seconds of audio held on each side of a piece, so a window is the piece plus its margin.
pub const WINDOW_MARGIN_SECS: f64 = 20.0;

struct Job<'a, 'p> {
    transcriber: &'a dyn Transcriber,
    /// The audio, read one window at a time.
    source: &'a mut dyn AudioSource,
    /// The levels of the whole audio (the cut of a piece that loops).
    index: &'a LevelIndex,
    total: usize,
    /// The window of the main audio in hand (the piece with its margin).
    win: Option<Arc<Window>>,
    other: OtherSource<'p>,
    /// `None`: not made yet; `Some(None)`: there is none (or it does not fit).
    other_source: Option<Option<Box<dyn AudioSource>>>,
    other_win: Option<Arc<Window>>,
    base: cm_core::MediaTime,
    prompt: Option<&'a str>,
    /// The language of every piece after the first: the user's, else what the first piece heard.
    language: Option<String>,
    first: Option<(String, String, Option<String>)>,
    progress: &'p mut dyn FnMut(f32) -> bool,
    high: f32,
    report: PiecesReport,
    sounds: Vec<crate::transcribe::Sound>,
    /// The decoder's segment numbers of the reads of the piece in hand (for the gate).
    segs: Vec<crate::transcribe::SegmentStat>,
    /// What the gate knows about the audio of the piece in hand.
    gate_ev: Option<GateEvidence>,
    /// The segment numbers of the latest read only (a re-read is judged on its own).
    last_read_segs: Vec<crate::transcribe::SegmentStat>,
    /// The piece in hand and where its checks stand, for the progress (see [`Phase`]).
    steps: Steps,
}

/// Where the piece in hand stands, for the progress.
#[derive(Default)]
struct Steps {
    piece: Range<usize>,
    checking: bool,
    total: usize,
    done: usize,
}

/// What the progress callback is reporting right now: the first reading of a piece, or the checks
/// after it (re-reads of broken or looping stretches and of gaps). The callback is a plain
/// fraction, so the phase is read from [`progress_phase`] inside it (same thread).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Reading,
    Checking,
}

/// The share of a piece's progress that its first reading takes; the checks take the rest.
const READ_SHARE: f32 = 0.9;

thread_local! {
    static PHASE: std::cell::Cell<Phase> = const { std::cell::Cell::new(Phase::Reading) };
}

/// The phase of the progress value just reported to the callback of this thread's run.
pub fn progress_phase() -> Phase {
    PHASE.with(std::cell::Cell::get)
}

/// The gate's evidence for one piece (seconds relative to the piece).
struct GateEvidence {
    probs: Option<(Vec<f32>, f64)>,
    energy: Vec<(f64, f64)>,
    origin: f64,
}

/// No language fixed yet: none, or a list to choose from (`vi,en`, see `whisper::LanguageRequest`).
fn is_unsettled(language: Option<&str>) -> bool {
    language.is_none_or(|l| l.contains(','))
}

impl Job<'_, '_> {
    /// Progress over the whole audio, never going back (a piece run again starts from its start).
    fn tick(&mut self, at_sample: usize, within: f32, len: usize) -> bool {
        let total = self.total.max(1) as f32;
        let within = within.clamp(0.0, 1.0);
        let (piece, checking) = (&self.steps.piece, self.steps.checking);
        let p = if piece.is_empty() {
            (at_sample as f32 + within * len as f32) / total
        } else if checking {
            // The checks: the share of the re-reads done, over the last tenth of the piece.
            let done = (self.steps.done as f32 + within) / self.steps.total.max(1) as f32;
            let frac = READ_SHARE + (1.0 - READ_SHARE) * done.min(1.0);
            (piece.start as f32 + frac * piece.len() as f32) / total
        } else {
            // The first reading: the first nine tenths of the piece.
            let at = (at_sample as f32 + within * len as f32)
                .clamp(piece.start as f32, piece.end as f32);
            (piece.start as f32 + READ_SHARE * (at - piece.start as f32)) / total
        }
        .min(0.999);
        PHASE.with(|c| {
            c.set(if checking {
                Phase::Checking
            } else {
                Phase::Reading
            })
        });
        self.high = self.high.max(p);
        (self.progress)(self.high)
    }

    /// `n` re-reads are about to be made by a check (they are counted as they finish).
    fn begin_checks(&mut self, n: usize) {
        self.steps.total += n;
    }

    /// The other audio, made the first time it is asked for. It must be as long as the main audio
    /// (within a second) to be the same timeline; otherwise there is none.
    fn other_audio(&mut self) -> bool {
        if self.other_source.is_none() {
            let made = self.other.as_mut().and_then(|f| f());
            let fits = made.filter(|o| o.len().abs_diff(self.total) <= samples_of(1.0));
            self.other_source = Some(fits);
        }
        matches!(self.other_source, Some(Some(_)))
    }

    /// The window of the main or the other audio that holds `range` (the piece with its margin is
    /// read when `range` is not in the window in hand, so the first read of a piece loads it and
    /// the re-reads inside it reuse it).
    fn window_of(&mut self, range: &Range<usize>, other: bool) -> Result<Arc<Window>, CmError> {
        let margin = samples_of(WINDOW_MARGIN_SECS);
        let want = range.start.saturating_sub(margin)..(range.end + margin).min(self.total);
        let (held, source): (&mut Option<Arc<Window>>, &mut dyn AudioSource) = if other {
            match self.other_source.as_mut() {
                Some(Some(o)) => (&mut self.other_win, o.as_mut()),
                _ => return Err(CmError::internal("there is no other audio")),
            }
        } else {
            (&mut self.win, &mut *self.source)
        };
        let total = source.len();
        if let Some(w) = held.as_ref() {
            if w.covers(range, total) {
                return Ok(w.clone());
            }
        }
        // The old window goes first, so two windows are never held for one source.
        *held = None;
        let w = Arc::new(source.window(want)?);
        *held = Some(w.clone());
        Ok(w)
    }

    /// The main audio of `range`, which a read of this piece has loaded.
    fn audio(&self, range: Range<usize>) -> &[f32] {
        self.win.as_deref().map_or(&[], |w| w.slice(range))
    }

    /// One reading of `range`, from the main audio or (`other`) from the other source.
    fn read(&mut self, range: Range<usize>, other: bool) -> Result<Transcript, CmError> {
        self.read_as(range, other, false)
    }

    /// [`Job::read`] for a window read again (`careful`): the decoder may take more care.
    fn read_as(
        &mut self,
        range: Range<usize>,
        other: bool,
        careful: bool,
    ) -> Result<Transcript, CmError> {
        let (from, len) = (range.start, range.len());
        let win = self.window_of(&range, other)?;
        let audio = Pcm16k {
            samples: win.slice(range),
            start: self.base + media_secs(from as f64 / f64::from(SAMPLE_RATE)),
        };
        let language = self.language.clone();
        let (transcriber, prompt) = (self.transcriber, self.prompt);
        let result = if careful {
            transcriber.transcribe_careful(audio, language.as_deref(), prompt, &mut |p| {
                self.tick(from, p, len)
            })
        } else {
            transcriber.transcribe_prompted(audio, language.as_deref(), prompt, &mut |p| {
                self.tick(from, p, len)
            })
        };
        if self.steps.checking {
            self.steps.done += 1;
        }
        // A cancel arrives as the engine's own `cancelled` error and is passed on as it is.
        let t = result?;
        self.segs.extend(t.segments.iter().cloned());
        self.last_read_segs = t.segments.clone();
        if self.first.is_none() {
            self.first = Some((t.language.clone(), t.model.clone(), t.note.clone()));
        }
        // Fixed once a piece has words: the first piece's language, which also settles a list of
        // languages to choose from (`vi,en`).
        if is_unsettled(self.language.as_deref()) && !t.words.is_empty() && !t.language.is_empty() {
            self.language = Some(t.language.clone());
        }
        Ok(t)
    }

    /// The words of one piece. A piece that is bad ([`Badness::is_bad`]: an exact loop or a soft
    /// loop) is read again from the other audio and the better reading is kept; one that is still
    /// bad is cut in half and each half is done the same way (up to [`MAX_SPLIT_DEPTH`] levels);
    /// what survives all that has its repeats taken out.
    fn piece(&mut self, range: Range<usize>, depth: usize) -> Result<Vec<Word>, CmError> {
        if depth == 0 {
            self.segs.clear();
            self.steps = Steps {
                piece: range.clone(),
                ..Steps::default()
            };
        }
        let words = self.piece_inner(range.clone(), depth)?;
        if depth == 0 {
            self.steps.checking = true;
            let gated = self.gate_marks(&words, &range);
            let words = self.repair(words, range.clone(), gated)?;
            let mut words = self.fill_gaps(words, range.clone())?;
            // Every word ends after it starts, the last one where its piece ends (P-1).
            let piece_end = self.base + media_secs(range.end as f64 / f64::from(SAMPLE_RATE));
            crate::wordtimes::close_ends(&mut words, piece_end);
            return Ok(words);
        }
        Ok(words)
    }

    fn piece_inner(&mut self, range: Range<usize>, depth: usize) -> Result<Vec<Word>, CmError> {
        let (from, len) = (range.start, range.len());
        let mut words = self.read(range.clone(), false)?.words;
        let mut bad = Badness::of(&words);
        if !bad.is_bad() {
            return Ok(words);
        }
        if self.other_audio() {
            self.report.other_audio += 1;
            let second = self.read(range, true)?.words;
            let second_bad = Badness::of(&second);
            if second_bad.score() < bad.score() {
                self.report.other_audio_kept += 1;
                words = second;
                bad = second_bad;
            }
        }
        if !bad.is_bad() {
            return Ok(words);
        }
        if depth < MAX_SPLIT_DEPTH && len as f64 > samples_of(MIN_SPLIT_SECS * 2.0) as f64 {
            self.report.split += 1;
            let mid = self.index.quietest(from + len * 2 / 5, from + len * 3 / 5);
            let mut halves = self.piece_inner(from..mid, depth + 1)?;
            halves.extend(self.piece_inner(mid..from + len, depth + 1)?);
            return Ok(halves);
        }
        let (words, exact) = collapse_repeats(words);
        let (words, soft) = drop_soft_repeats(words);
        self.report.repeats_dropped += exact + soft;
        Ok(words)
    }
}

/// Seconds of audio kept around a suspect stretch when it is read again.
const REPAIR_PAD_SECS: f64 = 1.0;
/// A sentence repeated this many times in a row is a loop suspect (and this many times within
/// [`DENSE_WINDOW_SECS`] with other lines between).
const LOOP_MIN_REPEATS: usize = 3;
const DENSE_MIN_REPEATS: usize = 5;
const DENSE_WINDOW_SECS: f64 = 60.0;
/// A repeat that two readings agree on is taken as said only up to this many times and this many
/// words a second (speech does not go faster; a decoder stuck on a sound does).
const SAID_MAX_REPEATS: usize = 6;
const MAX_WORDS_PER_SEC: f64 = 7.0;
/// One word written this many times in a row is a loop suspect when it is too fast to be said, or
/// (from eight on) written with a mean confidence under the second figure.
const TOKEN_RUN_MIN: usize = 5;
const TOKEN_RUN_LOW_CONFIDENCE: f32 = 0.5;
/// Words under this confidence, three or more in a row, make a stretch hopeless.
const HOPELESS_CONFIDENCE: f32 = 0.1;
const HOPELESS_RUN: usize = 3;

impl Job<'_, '_> {
    /// Whether the repeated sentence of `old` was really said: the window read again repeats the
    /// same sentence (folded text) about as often, `old` has at most [`SAID_MAX_REPEATS`] of it,
    /// at no more than [`MAX_WORDS_PER_SEC`].
    fn said_repeatedly(
        &self,
        old: &[Word],
        new_runs: &[crate::failure_kinds::SentenceRun],
    ) -> bool {
        let old_runs = crate::failure_kinds::sentence_runs(old, LOOP_MIN_REPEATS);
        let Some(longest) = old_runs.iter().max_by_key(|r| r.count) else {
            return false;
        };
        let span = old[longest.end - 1].end - old[longest.first].start;
        let secs = (span.ticks() as f64 / cm_core::TICKS_PER_SECOND as f64).max(0.1);
        let rate = (longest.end - longest.first) as f64 / secs;
        longest.count <= SAID_MAX_REPEATS
            && rate <= MAX_WORDS_PER_SEC
            && new_runs
                .iter()
                .any(|n| n.text == longest.text && n.count.abs_diff(longest.count) <= 1)
    }

    fn secs_of(&self, w: &Word) -> (f64, f64) {
        let t = |m: cm_core::MediaTime| {
            (m - self.base).ticks() as f64 / cm_core::TICKS_PER_SECOND as f64
        };
        (t(w.start), t(w.end))
    }

    /// Words that are not text, or a stretch of words nobody is sure of, are read again on their
    /// own (a window around them, no text of the neighbours as prompt); the new reading replaces
    /// the old one when it has nothing broken and is not less certain. What is still broken
    /// afterwards is cleaned: U+FFFD and control characters are removed from a word, and a word
    /// that is nothing but those, or a foreign script on low confidence, is dropped. General
    /// rules on characters and confidence, no word lists.
    /// Which words the hallucination gate marks (when the decoder has it switched on): the signals
    /// are the decoder's segment numbers and the voice-activity model's opinion of the piece's audio.
    fn gate_marks(&mut self, words: &[Word], range: &Range<usize>) -> Vec<bool> {
        let none = vec![false; words.len()];
        let Some(cfg) = self.transcriber.gate() else {
            self.gate_ev = None;
            return none;
        };
        let audio = self.audio(range.clone());
        let origin = range.start as f64 / f64::from(SAMPLE_RATE);
        let energy = crate::vad::speech_regions(audio, 0.3)
            .into_iter()
            .map(|(a, b)| {
                (
                    a as f64 / f64::from(SAMPLE_RATE),
                    b as f64 / f64::from(SAMPLE_RATE),
                )
            })
            .collect();
        self.gate_ev = Some(GateEvidence {
            probs: self.transcriber.voice_activity(audio),
            energy,
            origin,
        });
        self.mark_with_gate(words, &self.segs.clone(), &cfg)
            .unwrap_or(none)
    }

    /// Whether the gate marks any of `words`, the words of the read just made (a re-read must pass
    /// the gate that the first reading did, not only a mean confidence).
    fn gate_rejects(&self, words: &[Word]) -> bool {
        self.transcriber
            .gate()
            .and_then(|cfg| self.mark_with_gate(words, &self.last_read_segs, &cfg))
            .is_some_and(|m| m.iter().any(|x| *x))
    }

    fn mark_with_gate(
        &self,
        words: &[Word],
        segs: &[crate::transcribe::SegmentStat],
        cfg: &gate::GateConfig,
    ) -> Option<Vec<bool>> {
        let g = self.gate_ev.as_ref()?;
        let ev = gate::Evidence {
            vad: g.probs.as_ref().map(|(p, f)| (p.as_slice(), *f)),
            vad_threshold: 0.32,
            energy: &g.energy,
            origin: g.origin,
        };
        let times = |w: &Word| self.secs_of(w);
        let seg_secs = |s: &crate::transcribe::SegmentStat| {
            let t = |m: cm_core::MediaTime| {
                (m - self.base).ticks() as f64 / cm_core::TICKS_PER_SECOND as f64
            };
            (t(s.start), t(s.end))
        };
        Some(gate::mark(words, &times, segs, &seg_secs, &ev, cfg))
    }

    fn repair(
        &mut self,
        words: Vec<Word>,
        range: Range<usize>,
        gated: Vec<bool>,
    ) -> Result<Vec<Word>, CmError> {
        let language = self.language.clone().unwrap_or_default();
        let broken = |w: &Word| crate::failure_kinds::is_broken(w, &language);
        // Suspect words: broken ones, and runs of near-zero confidence.
        let mut suspect = vec![false; words.len()];
        for (i, w) in words.iter().enumerate() {
            suspect[i] |= broken(w);
        }
        let mut i = 0;
        while i < words.len() {
            if words[i].confidence < HOPELESS_CONFIDENCE {
                let mut j = i;
                while j < words.len() && words[j].confidence < HOPELESS_CONFIDENCE {
                    j += 1;
                }
                if j - i >= HOPELESS_RUN {
                    suspect[i..j].iter_mut().for_each(|s| *s = true);
                }
                i = j;
            } else {
                i += 1;
            }
        }
        // Short words that come back again and again, each alone after a long silence: rarely
        // speech, but never dropped unheard: they are read again like the other suspects, and
        // what the second reading says stands (a word really spoken is heard again).
        let mut spread = vec![false; words.len()];
        for i in crate::failure_kinds::spread_repeat_indices(&words, 4, 10.0, 5) {
            spread[i] = true;
            suspect[i] = true;
        }
        // A short sentence said again and again: three or more in a row, or five or more within a
        // minute with other lines in between. Read again on its own (the structure of the text
        // only: no phrase is known to the rule).
        let mut looped = vec![false; words.len()];
        for r in crate::failure_kinds::sentence_runs(&words, LOOP_MIN_REPEATS) {
            looped[r.first..r.end].iter_mut().for_each(|l| *l = true);
        }
        for (a, b) in crate::failure_kinds::impossible_token_runs(
            &words,
            TOKEN_RUN_MIN,
            MAX_WORDS_PER_SEC,
            TOKEN_RUN_LOW_CONFIDENCE,
        ) {
            looped[a..b].iter_mut().for_each(|l| *l = true);
        }
        for i in
            crate::failure_kinds::dense_unit_indices(&words, DENSE_MIN_REPEATS, DENSE_WINDOW_SECS)
        {
            looped[i] = true;
        }
        for (l, g) in looped.iter_mut().zip(&gated) {
            *l |= *g;
        }
        for (s, l) in suspect.iter_mut().zip(&looped) {
            *s |= *l;
        }
        if !suspect.iter().any(|s| *s) {
            return Ok(words);
        }
        // Windows (seconds, in the audio) around runs of suspect words, merged when they touch.
        let piece_secs = (
            range.start as f64 / f64::from(SAMPLE_RATE),
            range.end as f64 / f64::from(SAMPLE_RATE),
        );
        let mut windows: Vec<(f64, f64)> = Vec::new();
        for (w, _) in words.iter().zip(&suspect).filter(|(_, s)| **s) {
            let (a, b) = self.secs_of(w);
            let (a, b) = (
                (a - REPAIR_PAD_SECS).max(piece_secs.0),
                (b + REPAIR_PAD_SECS).min(piece_secs.1),
            );
            match windows.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => windows.push((a, b)),
            }
        }
        self.begin_checks(windows.len());
        let mut out: Vec<Word> = Vec::new();
        let mut taken = 0;
        for (a, b) in windows {
            // Words before the window stay.
            while taken < words.len() && self.secs_of(&words[taken]).0 < a {
                out.push(words[taken].clone());
                taken += 1;
            }
            let mut old = Vec::new();
            while taken < words.len() && self.secs_of(&words[taken]).0 < b {
                old.push(words[taken].clone());
                taken += 1;
            }
            let (sa, sb) = (samples_of(a), samples_of(b).min(self.total));
            if sb <= sa || old.is_empty() {
                out.extend(old);
                continue;
            }
            self.report.broken_reread += 1;
            let saved = self.prompt.take();
            let again = self.read_as(sa..sb, false, true);
            self.prompt = saved;
            let again = again?.words;
            let mean = |ws: &[Word]| {
                if ws.is_empty() {
                    0.0
                } else {
                    ws.iter().map(|w| w.confidence).sum::<f32>() / ws.len() as f32
                }
            };
            let clean = again.iter().all(|w| !broken(w));
            let is_looped = |w: &Word| {
                words
                    .iter()
                    .position(|x| x.start == w.start && x.text == w.text)
                    .is_some_and(|i| looped[i])
            };
            let flagged = old.iter().filter(|w| is_looped(w)).count();
            if flagged * 2 >= old.len() {
                // A repeated sentence. If the window read on its own repeats nothing, that reading
                // replaces it (silence included). If it repeats the same sentence at a human pace
                // and about as often, it was said; otherwise there are no reliable words there.
                let new_runs = crate::failure_kinds::sentence_runs(&again, LOOP_MIN_REPEATS);
                // The second reading goes through the same gate (its own segment numbers).
                let again_marked = self
                    .transcriber
                    .gate()
                    .and_then(|cfg| {
                        let tail = self.last_read_segs.clone();
                        self.mark_with_gate(&again, &tail, &cfg)
                    })
                    .is_some_and(|m| m.iter().any(|x| *x));
                let bare = !crate::failure_kinds::impossible_token_runs(
                    &again,
                    TOKEN_RUN_MIN,
                    MAX_WORDS_PER_SEC,
                    TOKEN_RUN_LOW_CONFIDENCE,
                )
                .is_empty();
                if clean && new_runs.is_empty() && !bare && !again_marked {
                    self.report.broken_reread_kept += 1;
                    out.extend(again);
                } else if self.said_repeatedly(&old, &new_runs) {
                    out.extend(old);
                } else {
                    let (mut from_s, mut to_s) = (f64::MAX, 0.0f64);
                    for w in old.iter().filter(|w| is_looped(w)) {
                        let (x, y) = self.secs_of(w);
                        from_s = from_s.min(x);
                        to_s = to_s.max(y);
                    }
                    self.report.broken_dropped += flagged;
                    self.note_sound(from_s, to_s.max(from_s));
                    out.extend(old.iter().filter(|w| !is_looped(w)).cloned());
                }
                continue;
            }
            // Words that were only suspected for coming back after silences: whatever a clean
            // second reading of their window says replaces them, silence included.
            let old_spread = old.iter().all(|w| {
                words
                    .iter()
                    .position(|x| x.start == w.start && x.text == w.text)
                    .is_some_and(|i| spread[i])
            });
            if clean && old_spread {
                self.report.broken_reread_kept += 1;
                out.extend(again);
                continue;
            }
            let old_hopeless = old
                .iter()
                .all(|w| broken(w) || w.confidence < HOPELESS_CONFIDENCE);
            if clean
                && ((again.is_empty() && old_hopeless)
                    || (!again.is_empty() && mean(&again) >= mean(&old)))
            {
                self.report.broken_reread_kept += 1;
                out.extend(again);
            } else {
                out.extend(old);
            }
        }
        out.extend(words[taken..].iter().cloned());
        // What is still broken is cleaned or dropped.
        let before = out.len();
        let mut cleaned = 0;
        let out: Vec<Word> = out
            .into_iter()
            .filter_map(|mut w| {
                if crate::failure_kinds::has_stray_chars(&w.text) {
                    w.text = crate::failure_kinds::strip_stray_chars(&w.text);
                    cleaned += 1;
                }
                (!w.text.trim().is_empty() && !broken(&w)).then_some(w)
            })
            .collect();
        self.report.broken_dropped += before - out.len() + cleaned;
        Ok(out)
    }
}

/// A stretch of speech-like level with no word for this long is read again (seconds).
const GAP_MIN_SECS: f64 = 3.0;
/// Words this close to a stretch count as covering it (seconds).
const GAP_PAD_SECS: f64 = 0.5;
/// A speech region whose words fill less than this share of it is read again whole.
const SPARSE_SHARE: f64 = 0.25;
/// At most this many stretches are read again per piece.
const MAX_GAP_READS: usize = 20;
/// A new reading of a stretch is kept when its words average at least this confidence.
const GAP_MIN_CONFIDENCE: f32 = 0.4;

/// The stretches of the region `ra..rb` that no word is within [`GAP_PAD_SECS`] of and that last
/// [`GAP_MIN_SECS`] or more.
fn uncovered(inside: &[&(f64, f64)], ra: f64, rb: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut at = ra;
    for &&(a, b) in inside {
        if a - GAP_PAD_SECS - at >= GAP_MIN_SECS {
            out.push((at, a - GAP_PAD_SECS));
        }
        at = at.max(b + GAP_PAD_SECS);
    }
    if rb - at >= GAP_MIN_SECS {
        out.push((at, rb));
    }
    out
}

impl Job<'_, '_> {
    /// Notes a stretch that still has no reliable words after the second reading: energy and no
    /// words, written as a sound (`[noise]`) rather than as words nobody can vouch for. The
    /// caller upgrades it to `[unclear]` where the speaker engine heard speech
    /// ([`crate::sounds::classify`]).
    fn note_sound(&mut self, a: f64, b: f64) {
        self.sounds.push(crate::transcribe::Sound {
            kind: crate::transcribe::SoundKind::Noise,
            start: self.base + media_secs(a),
            end: self.base + media_secs(b),
        });
    }

    /// Speech that got no words: where the level says someone speaks (see
    /// [`crate::vad::speech_regions`]) for [`GAP_MIN_SECS`] or more with no word near, the stretch
    /// is read again as a piece of its own that starts there (no earlier text as prompt, which is
    /// what lets Whisper skip speech in the middle of a long read). The new words are kept when
    /// they are clean, do not loop and are not hopeless; otherwise the stretch stays empty.
    fn fill_gaps(&mut self, words: Vec<Word>, range: Range<usize>) -> Result<Vec<Word>, CmError> {
        let regions = crate::vad::speech_regions(self.audio(range.clone()), GAP_MIN_SECS);
        if regions.is_empty() {
            return Ok(words);
        }
        let offset = range.start as f64 / f64::from(SAMPLE_RATE);
        let spans: Vec<(f64, f64)> = words.iter().map(|w| self.secs_of(w)).collect();
        // Stretches to read again, in audio seconds: the gaps between words inside a speech region,
        // and a whole region that holds almost no words for its length (a short word standing for
        // seconds of speech, which a gap rule alone would leave as it is).
        let mut gaps: Vec<(f64, f64)> = Vec::new();
        let mut sparse: Vec<(f64, f64)> = Vec::new();
        for (ra, rb) in regions {
            let (ra, rb) = (
                offset + ra as f64 / f64::from(SAMPLE_RATE),
                offset + rb as f64 / f64::from(SAMPLE_RATE),
            );
            let inside: Vec<&(f64, f64)> =
                spans.iter().filter(|(a, b)| *b > ra && *a < rb).collect();
            let spoken: f64 = inside.iter().map(|(a, b)| b.min(rb) - a.max(ra)).sum();
            if rb - ra >= GAP_MIN_SECS && spoken < SPARSE_SHARE * (rb - ra) {
                sparse.push((ra, rb));
                continue;
            }
            gaps.extend(uncovered(&inside, ra, rb));
        }
        self.begin_checks(gaps.len().min(MAX_GAP_READS) + sparse.len().min(MAX_GAP_READS));
        let mut added: Vec<Word> = Vec::new();
        for (a, b) in gaps.into_iter().take(MAX_GAP_READS) {
            let (sa, sb) = (samples_of(a), samples_of(b).min(range.end));
            if sb <= sa {
                continue;
            }
            self.report.gaps_reread += 1;
            let saved = self.prompt.take();
            let again = self.read_as(sa..sb, false, true);
            self.prompt = saved;
            let again = again?.words;
            let language = self.language.clone().unwrap_or_default();
            let ok = !again.is_empty()
                && again
                    .iter()
                    .all(|w| !crate::failure_kinds::is_broken(w, &language))
                && !Badness::of(&again).is_bad()
                && !self.gate_rejects(&again)
                && again.iter().map(|w| w.confidence).sum::<f32>() / again.len() as f32
                    >= GAP_MIN_CONFIDENCE;
            if ok {
                self.report.gaps_filled += 1;
                added.extend(again);
            } else {
                self.note_sound(a, b);
            }
        }
        // A sparse region is read again whole; its new words replace the old ones inside it when
        // they are clean and say more (more spoken seconds) than what was there.
        let mut words = words;
        for (a, b) in sparse.into_iter().take(MAX_GAP_READS) {
            let (sa, sb) = (
                samples_of((a - GAP_PAD_SECS).max(offset)),
                samples_of(b + GAP_PAD_SECS).min(range.end),
            );
            if sb <= sa {
                continue;
            }
            self.report.gaps_reread += 1;
            let saved = self.prompt.take();
            let again = self.read_as(sa..sb, false, true);
            self.prompt = saved;
            let again = again?.words;
            let language = self.language.clone().unwrap_or_default();
            let spoken = |ws: &[Word]| {
                ws.iter()
                    .map(|w| {
                        let (x, y) = self.secs_of(w);
                        y - x
                    })
                    .sum::<f64>()
            };
            let old: Vec<usize> = (0..words.len())
                .filter(|&i| {
                    let (x, _) = self.secs_of(&words[i]);
                    x >= a - GAP_PAD_SECS && x < b
                })
                .collect();
            let old_words: Vec<Word> = old.iter().map(|&i| words[i].clone()).collect();
            let ok = !again.is_empty()
                && again
                    .iter()
                    .all(|w| !crate::failure_kinds::is_broken(w, &language))
                && !Badness::of(&again).is_bad()
                && !self.gate_rejects(&again)
                && again.iter().map(|w| w.confidence).sum::<f32>() / again.len() as f32
                    >= GAP_MIN_CONFIDENCE
                && spoken(&again) > spoken(&old_words);
            if ok {
                self.report.gaps_filled += 1;
                let first = old.first().copied();
                let mut keep = vec![true; words.len()];
                old.iter().for_each(|&i| keep[i] = false);
                let mut next: Vec<Word> = words
                    .iter()
                    .zip(&keep)
                    .filter(|(_, k)| **k)
                    .map(|(w, _)| w.clone())
                    .collect();
                let _ = first;
                next.extend(again);
                next.sort_by_key(|w| w.start);
                words = next;
            } else {
                // Not read any better: the words that are there stay, and the rest of the region,
                // where no word is, is written as a sound.
                let inside: Vec<(f64, f64)> = old_words.iter().map(|w| self.secs_of(w)).collect();
                let refs: Vec<&(f64, f64)> = inside.iter().collect();
                for (x, y) in uncovered(&refs, a, b) {
                    self.note_sound(x, y);
                }
            }
        }
        if added.is_empty() {
            return Ok(words);
        }
        let mut all = words;
        all.extend(added);
        all.sort_by_key(|w| w.start);
        Ok(all)
    }
}

/// Transcribes `audio` piece by piece ([`plan`]), checking every piece for a repetition loop. The
/// words come back in file time like a single run's would (`audio.start` plus the position), the
/// language is the first piece's unless one was asked for, and `progress` runs over the whole audio
/// and never goes back. Audio up to [`LONG_AUDIO_SECS`] is one piece, so a short recording is
/// transcribed as before (and is still checked for a loop).
pub fn transcribe_pieces(
    transcriber: &dyn Transcriber,
    audio: Pcm16k<'_>,
    language: Option<&str>,
    prompt: Option<&str>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<(Transcript, PiecesReport), CmError> {
    transcribe_pieces_resumable(
        transcriber,
        audio,
        language,
        prompt,
        None,
        &mut |_| {},
        None,
        progress,
    )
}

/// [`transcribe_pieces`] that can go on from a [`Checkpoint`] and hands out a new one after every
/// finished piece (not after the last: the transcript is the result then). A checkpoint that does
/// not fit this audio (another length or another cut) is ignored and the run starts over.
#[allow(clippy::too_many_arguments)]
pub fn transcribe_pieces_resumable<'p>(
    transcriber: &dyn Transcriber,
    audio: Pcm16k<'_>,
    language: Option<&str>,
    prompt: Option<&str>,
    resume: Option<Checkpoint>,
    on_checkpoint: &mut dyn FnMut(&Checkpoint),
    other: OtherAudio<'p>,
    progress: &'p mut dyn FnMut(f32) -> bool,
) -> Result<(Transcript, PiecesReport), CmError> {
    // Audio in memory: the same run through a source that copies each window out of the slice.
    let index = LevelIndex::from_samples(audio.samples);
    let mut source = SliceSource(audio.samples);
    let mut wrapped = wrap_other(other);
    transcribe_source_resumable(
        transcriber,
        &mut source,
        &index,
        audio.start,
        language,
        prompt,
        resume,
        on_checkpoint,
        wrapped
            .as_mut()
            .map(|f| f as &mut dyn FnMut() -> Option<Box<dyn AudioSource>>),
        progress,
    )
}

/// The other audio of the slice entry points (a `Vec`) as a source.
pub(crate) fn wrap_other<'p>(
    other: OtherAudio<'p>,
) -> Option<impl FnMut() -> Option<Box<dyn AudioSource>> + 'p> {
    other.map(|f| {
        move || -> Option<Box<dyn AudioSource>> {
            let v = f()?;
            Some(Box::new(VecSource(v)) as Box<dyn AudioSource>)
        }
    })
}

/// Audio held in a `Vec` (the other audio of the slice entry point).
struct VecSource(Vec<f32>);

impl AudioSource for VecSource {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn window(&mut self, r: Range<usize>) -> Result<Window, CmError> {
        SliceSource(&self.0).window(r)
    }
}

/// [`transcribe_pieces_resumable`] over audio read by window (A1): `source` hands out one piece
/// plus its margin at a time, `index` is the level index of the whole audio (one streaming pass,
/// see [`LevelIndex`]) from which the pieces are cut, and `start` is the file time of the first
/// sample. At most one window of each source is held, whatever the length of the audio.
#[allow(clippy::too_many_arguments)]
pub fn transcribe_source_resumable<'p>(
    transcriber: &dyn Transcriber,
    source: &mut dyn AudioSource,
    index: &LevelIndex,
    start: cm_core::MediaTime,
    language: Option<&str>,
    prompt: Option<&str>,
    resume: Option<Checkpoint>,
    on_checkpoint: &mut dyn FnMut(&Checkpoint),
    other: OtherSource<'p>,
    progress: &'p mut dyn FnMut(f32) -> bool,
) -> Result<(Transcript, PiecesReport), CmError> {
    cm_core::perf::begin("transcribe");
    let pieces = {
        let _t = cm_core::perf::span("transcribe", "plan");
        plan_index(index)
    };
    let total = source.len();
    let asked = language
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("auto"))
        .map(str::to_owned);
    let mut job = Job {
        transcriber,
        source,
        index,
        total,
        win: None,
        other,
        other_source: None,
        other_win: None,
        base: start,
        prompt,
        language: asked,
        first: None,
        progress,
        high: 0.0,
        report: PiecesReport {
            pieces: pieces.len(),
            ..PiecesReport::default()
        },
        sounds: Vec::new(),
        segs: Vec::new(),
        gate_ev: None,
        last_read_segs: Vec::new(),
        steps: Steps::default(),
    };
    let mut words = Vec::new();
    let mut start = 0;
    if let Some(c) = resume
        .filter(|c| c.total_samples == total && c.pieces == pieces.len() && c.done <= c.pieces)
    {
        start = c.done;
        words = c.words;
        job.sounds = c.sounds;
        job.first = c.first;
        if is_unsettled(job.language.as_deref()) {
            job.language = c.language;
        }
        job.report.split = c.split;
        job.report.repeats_dropped = c.repeats_dropped;
        job.report.other_audio = c.other_audio;
        job.report.other_audio_kept = c.other_audio_kept;
        job.report.broken_reread = c.broken_reread;
        job.report.broken_dropped = c.broken_dropped;
        job.report.gaps_reread = c.gaps_reread;
        job.report.gaps_filled = c.gaps_filled;
        // The bar starts where the finished pieces end.
        if let Some(next) = pieces.get(start) {
            job.high = next.start as f32 / total.max(1) as f32;
        }
    }
    let total_pieces = pieces.len();
    for (i, range) in pieces.into_iter().enumerate().skip(start) {
        let range_end = range.end;
        // One heavy step at a time with the speaker job (A1): wait for a turn, cancellable.
        let step = {
            let at = job.high;
            crate::audio::heavy::step(&mut || (job.progress)(at))?
        };
        let piece = job.piece(range, 0);
        drop(step);
        words.extend(piece?);
        if i + 1 < total_pieces {
            on_checkpoint(&Checkpoint {
                total_samples: total,
                pieces: total_pieces,
                done: i + 1,
                covered_samples: range_end,
                words: words.clone(),
                language: job.language.clone(),
                first: job.first.clone(),
                split: job.report.split,
                repeats_dropped: job.report.repeats_dropped,
                other_audio: job.report.other_audio,
                other_audio_kept: job.report.other_audio_kept,
                broken_reread: job.report.broken_reread,
                broken_dropped: job.report.broken_dropped,
                gaps_reread: job.report.gaps_reread,
                gaps_filled: job.report.gaps_filled,
                sounds: job.sounds.clone(),
            });
        }
    }
    // Every piece is done: the bar was held under 1.0 until now.
    job.steps.checking = false;
    PHASE.with(|c| c.set(Phase::Reading));
    let _ = (job.progress)(1.0);
    cm_core::perf::finish("transcribe");
    let mut report = job.report;
    // A loop can also run across piece boundaries (every piece repeating the same words): if the
    // whole is still mostly a loop, keep each run once.
    if is_degenerate(&words) {
        let (kept, dropped) = collapse_repeats(words);
        words = kept;
        report.repeats_dropped += dropped;
    }
    let (language, model, note) = job.first.unwrap_or_default();
    let note = if words.is_empty() { note } else { None };
    Ok((
        Transcript {
            version: TRANSCRIPT_VERSION,
            language: job.language.unwrap_or(language),
            model,
            words,
            note,
            sounds: job.sounds,
            segments: Vec::new(),
            dropped: Vec::new(),
        },
        report,
    ))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod windowed_tests;
