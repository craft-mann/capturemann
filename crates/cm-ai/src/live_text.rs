//! The live transcript of a running audio recording (VOC-3, 0.4.0 N1): short pieces cut at pauses,
//! read as they come, dropped when the machine is behind.
//!
//! This is a draft for the panel and for `get_live_transcript`. It is not the transcript: after
//! Stop the job of AI-1 reads the whole file with the user's model. (The pieces that job may have
//! read already, [`crate::recording::live`], are minutes long and a different thing.)
//!
//! The caller feeds 16 kHz mono audio in file time to [`Cutter::push`], offers what comes out to a
//! [`Backlog`] and reads the pending piece with [`read_piece`]. Nothing here waits or blocks.
//!
//! * A piece ends at a pause of [`PHRASE_PAUSE_SECS`], or at a shorter breath once it is
//!   [`MIN_PIECE_SECS`] long, or at [`MAX_PIECE_SECS`] on the quietest moment near the end. So the
//!   text of a phrase is there within 3 s of the pause that ends it (VOC-3.AC1).
//! * Quiet is not read at all, so a silent room costs nothing and invites no invented words.
//! * One piece waits at most. A newer one takes its place and the older one is counted (AC3).
//! * What comes back goes through the checks of AI-1 against the room level of the last minute:
//!   a line that is no louder than the room is left out.

use std::collections::VecDeque;

use cm_core::{CmError, MediaTime};
use serde::{Deserialize, Serialize};

use crate::audio::SAMPLE_RATE;
use crate::guard::{drop_doubtful_with, drop_room_level_with, lines, Reference};
use crate::transcribe::{media_secs, Pcm16k, Transcriber, Word};

/// A pause this long ends the phrase, however short the piece is.
pub const PHRASE_PAUSE_SECS: f64 = 1.2;
/// A breath this long ends a piece that is already [`MIN_PIECE_SECS`] long.
pub const BREATH_SECS: f64 = 0.5;
pub const MIN_PIECE_SECS: f64 = 5.0;
pub const MAX_PIECE_SECS: f64 = 10.0;
/// A segment the model gives at least this no-speech probability is left out.
const NO_SPEECH: f32 = 0.6;

/// 20 ms of audio: the step of every level decision.
const FRAME: usize = SAMPLE_RATE as usize / 50;
/// Audio kept before the first speech frame, so a soft first sound is not cut off.
const PRE_ROLL_FRAMES: usize = 10;
/// A piece with less speech than this is a click or a cough, not a phrase.
const MIN_SPEECH_FRAMES: usize = 15;
/// Where the cut of a piece at its longest is looked for, counted back from its end.
const CUT_SEARCH_FRAMES: usize = 150;
/// The room is the quiet end of this much recent audio.
const ROOM_WINDOW_FRAMES: usize = 30 * 50;
/// Audio kept to judge a line against the room.
const HISTORY_SAMPLES: usize = 60 * SAMPLE_RATE as usize;
/// A frame is speech when it is this far over the room, within [`THRESHOLD_DB`].
const OVER_ROOM_DB: f32 = 9.0;
/// The speech threshold never leaves this range (dBFS): under it is hiss whatever the room says,
/// and a room estimate taken while someone was talking must not rise over their voice.
const THRESHOLD_DB: (f32, f32) = (-55.0, -35.0);

fn level_db(frame: &[f32]) -> f32 {
    let ms = frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32;
    10.0 * (ms + 1e-12).log10()
}

fn frames(secs: f64) -> usize {
    (secs * 50.0).round() as usize
}

/// A stretch to read.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Its first sample, counted from the start of the file.
    pub start: u64,
    pub samples: Vec<f32>,
}

/// Cuts the arriving audio into [`Piece`]s.
#[derive(Debug, Default)]
pub struct Cutter {
    /// Samples taken as whole frames so far.
    taken: u64,
    /// Less than a frame, waiting for the rest.
    rest: Vec<f32>,
    /// Levels of recent frames that are not digital silence (a muted microphone is not a room).
    room: VecDeque<f32>,
    pre_roll: VecDeque<Vec<f32>>,
    /// The piece being collected: its start, audio, and per frame the level and whether it is
    /// speech. Empty between phrases.
    start: u64,
    audio: Vec<f32>,
    marks: Vec<(f32, bool)>,
}

impl Cutter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the next samples of the file and returns the pieces they completed.
    pub fn push(&mut self, samples: &[f32]) -> Vec<Piece> {
        self.rest.extend_from_slice(samples);
        let whole = self.rest.len() / FRAME * FRAME;
        let mut out = Vec::new();
        let fresh: Vec<f32> = self.rest.drain(..whole).collect();
        for frame in fresh.as_chunks::<FRAME>().0 {
            self.frame(frame, &mut out);
        }
        out
    }

    /// The speech threshold now.
    fn threshold(&self) -> f32 {
        let mut sorted: Vec<f32> = self.room.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let floor = sorted.get(sorted.len() / 10).copied().unwrap_or(-120.0);
        (floor + OVER_ROOM_DB).clamp(THRESHOLD_DB.0, THRESHOLD_DB.1)
    }

    fn frame(&mut self, frame: &[f32], out: &mut Vec<Piece>) {
        let db = level_db(frame);
        if !crate::audio::is_digital_silence(frame) {
            self.room.push_back(db);
            if self.room.len() > ROOM_WINDOW_FRAMES {
                self.room.pop_front();
            }
        }
        let speech = db > self.threshold();
        let at = self.taken;
        self.taken += FRAME as u64;

        if self.marks.is_empty() {
            if !speech {
                self.pre_roll.push_back(frame.to_vec());
                if self.pre_roll.len() > PRE_ROLL_FRAMES {
                    self.pre_roll.pop_front();
                }
                return;
            }
            self.start = at - (self.pre_roll.len() * FRAME) as u64;
            for quiet in self.pre_roll.drain(..) {
                self.marks.push((level_db(&quiet), false));
                self.audio.extend(quiet);
            }
        }
        self.audio.extend_from_slice(frame);
        self.marks.push((db, speech));

        let quiet = self.marks.iter().rev().take_while(|m| !m.1).count();
        let len = self.marks.len();
        if quiet >= frames(PHRASE_PAUSE_SECS)
            || (len >= frames(MIN_PIECE_SECS) && quiet >= frames(BREATH_SECS))
        {
            self.cut(len, out);
        } else if len >= frames(MAX_PIECE_SECS) {
            // No pause: cut on the quietest frame near the end; the rest starts the next piece.
            let from = len - CUT_SEARCH_FRAMES.min(len - 1);
            let at = (from..len)
                .min_by(|&a, &b| self.marks[a].0.total_cmp(&self.marks[b].0))
                .unwrap_or(len - 1);
            self.cut(at + 1, out);
        }
    }

    /// Ends the piece after `len` frames and keeps what follows as the start of the next one (when
    /// it has speech in it).
    fn cut(&mut self, len: usize, out: &mut Vec<Piece>) {
        let tail_marks = self.marks.split_off(len);
        let tail_audio = self.audio.split_off(len * FRAME);
        let spoken = self.marks.iter().filter(|m| m.1).count();
        let audio = std::mem::take(&mut self.audio);
        let start = self.start;
        self.marks.clear();
        if spoken >= MIN_SPEECH_FRAMES {
            out.push(Piece {
                start,
                samples: audio,
            });
        }
        if tail_marks.iter().any(|m| m.1) {
            self.start = start + (len * FRAME) as u64;
            self.marks = tail_marks;
            self.audio = tail_audio;
        }
    }
}

/// At most one piece waiting to be read (VOC-3.AC3).
#[derive(Debug, Default)]
pub struct Backlog {
    pending: Option<Piece>,
    dropped: u32,
}

impl Backlog {
    /// A newer piece takes the place of one that was not read in time.
    pub fn offer(&mut self, piece: Piece) {
        if self.pending.replace(piece).is_some() {
            self.dropped += 1;
        }
    }

    pub fn take(&mut self) -> Option<Piece> {
        self.pending.take()
    }

    pub fn dropped(&self) -> u32 {
        self.dropped
    }
}

/// The last minute of audio, to judge a line against its room.
#[derive(Debug, Default)]
pub struct History {
    samples: VecDeque<f32>,
    /// Samples that have left the front.
    gone: u64,
}

impl History {
    pub fn push(&mut self, samples: &[f32]) {
        self.samples.extend(samples.iter().copied());
        let over = self.samples.len().saturating_sub(HISTORY_SAMPLES);
        self.samples.drain(..over);
        self.gone += over as u64;
    }

    fn reference(&mut self) -> (Option<Reference>, MediaTime) {
        let base = media_secs(self.gone as f64 / f64::from(SAMPLE_RATE));
        (Reference::room_only(self.samples.make_contiguous()), base)
    }
}

/// A line of the live text, in seconds of the recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveLine {
    pub start_s: f64,
    pub end_s: f64,
    pub text: String,
}

/// How many phrases are read with the language found before it is looked for again.
const LANGUAGE_RECHECK_EVERY: u32 = 8;

/// Finding the language costs Whisper a full 30 s encoder pass on every phrase when the language
/// is "auto" or a list (about 3 s on a ThinkPad T490, more than the reading itself), so the live
/// reader looks for it once and keeps it: it is taken after two phrases in a row agree, and looked
/// for again every [`LANGUAGE_RECHECK_EVERY`] phrases, so a meeting that changes language is
/// followed within a minute or so. Only the live preview uses it; the transcript made after Stop
/// finds the language its own way (0.4.1 F1).
#[derive(Debug, Default)]
pub struct LanguageLock {
    locked: Option<String>,
    /// The language of the last phrase read while looking for it.
    last: Option<String>,
    /// Phrases read since the language was last looked for.
    since: u32,
}

impl LanguageLock {
    /// Whether `requested` leaves the language to be found: nothing, "auto", or a list.
    fn is_open(requested: Option<&str>) -> bool {
        requested.is_none_or(|l| {
            let l = l.trim();
            l.is_empty() || l.eq_ignore_ascii_case("auto") || l.contains(',')
        })
    }

    /// The language to read the next phrase with: the one kept, or `requested` when it is to be
    /// looked for (the first phrases, and every few phrases after).
    pub fn for_next<'a>(&'a self, requested: Option<&'a str>) -> Option<&'a str> {
        match &self.locked {
            Some(l) if Self::is_open(requested) && self.since < LANGUAGE_RECHECK_EVERY => {
                Some(l.as_str())
            }
            _ => requested,
        }
    }

    /// Takes the language a phrase was read in: `used` is what [`LanguageLock::for_next`] gave
    /// for it and `found` the language the reading reports.
    pub fn saw(&mut self, requested: Option<&str>, used: Option<&str>, found: &str) {
        if !Self::is_open(requested) {
            return;
        }
        if used.is_some() && self.locked.as_deref() == used {
            // Read in the kept language: nothing was looked for.
            self.since += 1;
            return;
        }
        // This phrase looked for the language.
        self.since = 0;
        if self.locked.as_deref() == Some(found) {
            // Looked again and found the same.
        } else if self.last.as_deref() == Some(found) {
            self.locked = Some(found.to_owned());
        } else {
            // A different language than the kept one (or the first phrase): look again at the
            // next phrase, and keep the new language when two agree.
            self.locked = None;
        }
        self.last = Some(found.to_owned());
    }
}

/// Reads one piece and returns the lines that pass the checks. `progress` returning `false` stops
/// the reading (Stop was pressed).
pub fn read_piece(
    transcriber: &dyn Transcriber,
    piece: &Piece,
    history: &mut History,
    language: Option<&str>,
    prompt: Option<&str>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Vec<LiveLine>, CmError> {
    read_piece_in(transcriber, piece, history, language, prompt, progress).map(|(lines, _)| lines)
}

/// [`read_piece`] that also says which language the phrase was read in.
pub fn read_piece_in(
    transcriber: &dyn Transcriber,
    piece: &Piece,
    history: &mut History,
    language: Option<&str>,
    prompt: Option<&str>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<(Vec<LiveLine>, String), CmError> {
    let start = media_secs(piece.start as f64 / f64::from(SAMPLE_RATE));
    let read = transcriber.transcribe_prompted(
        Pcm16k {
            samples: &piece.samples,
            start,
        },
        language,
        prompt,
        progress,
    )?;
    let found = read.language.clone();
    let not_speech = |w: &Word| {
        read.segments
            .iter()
            .any(|s| s.no_speech >= NO_SPEECH && w.start >= s.start && w.start < s.end)
    };
    let words: Vec<Word> = read.words.into_iter().filter(|w| !not_speech(w)).collect();
    let (reference, base) = history.reference();
    let (words, _, _) = drop_room_level_with(words, reference.as_ref(), base);
    let (words, _, _) = drop_doubtful_with(words, reference.as_ref(), base);
    let lines = lines(&words)
        .into_iter()
        .filter_map(|r| {
            let line = &words[r];
            let text = line
                .iter()
                .map(|w| w.text.trim())
                .collect::<Vec<_>>()
                .join(" ");
            text.chars().any(char::is_alphanumeric).then(|| LiveLine {
                start_s: line[0].start.as_secs_f64(),
                end_s: line[line.len() - 1].end.as_secs_f64(),
                text,
            })
        })
        .collect();
    Ok((lines, found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::{SegmentStat, Transcript, TRANSCRIPT_VERSION};

    /// 0.4.1 F1: the language is looked for until two phrases agree, then kept, looked for again
    /// every few phrases, and an explicit single language is never touched.
    #[test]
    fn the_live_language_is_kept_after_two_phrases_agree() {
        let mut l = LanguageLock::default();
        let req = None;
        // First phrase: looked for.
        assert_eq!(l.for_next(req), None);
        l.saw(req, None, "vi");
        // Second phrase: still looked for (one phrase is not enough); it agrees.
        assert_eq!(l.for_next(req), None);
        l.saw(req, None, "vi");
        // Now kept for the next phrases.
        for _ in 0..LANGUAGE_RECHECK_EVERY {
            assert_eq!(l.for_next(req), Some("vi"));
            l.saw(req, Some("vi"), "vi");
        }
        // Looked for again, same answer: kept again.
        assert_eq!(l.for_next(req), None);
        l.saw(req, None, "vi");
        assert_eq!(l.for_next(req), Some("vi"));
    }

    #[test]
    fn a_change_of_language_is_followed_when_two_phrases_agree() {
        let mut l = LanguageLock::default();
        let req = Some("vi,en");
        for _ in 0..2 {
            let used = l.for_next(req).map(str::to_owned);
            l.saw(req, used.as_deref(), "vi");
        }
        for _ in 0..LANGUAGE_RECHECK_EVERY {
            let used = l.for_next(req).map(str::to_owned);
            assert_eq!(used.as_deref(), Some("vi"));
            l.saw(req, used.as_deref(), "vi");
        }
        // The re-check hears English: the old language is let go at once.
        let used = l.for_next(req).map(str::to_owned);
        assert_eq!(used.as_deref(), req);
        l.saw(req, used.as_deref(), "en");
        assert_eq!(l.for_next(req), req);
        // A second English phrase makes it the kept language.
        l.saw(req, req, "en");
        assert_eq!(l.for_next(req), Some("en"));
    }

    #[test]
    fn one_chosen_language_is_left_alone() {
        let mut l = LanguageLock::default();
        for _ in 0..20 {
            assert_eq!(l.for_next(Some("vi")), Some("vi"));
            l.saw(Some("vi"), Some("vi"), "vi");
        }
        assert_eq!(l.for_next(Some("en")), Some("en"));
    }

    const RATE: usize = SAMPLE_RATE as usize;

    /// A tone at `amp` (0.2 is speech here, 0.001 a quiet room at about -63 dBFS).
    fn tone(secs: f64, amp: f32) -> Vec<f32> {
        (0..(secs * RATE as f64) as usize)
            .map(|i| amp * (i as f32 * 0.3).sin())
            .collect()
    }

    fn speech(secs: f64) -> Vec<f32> {
        tone(secs, 0.2)
    }

    fn room(secs: f64) -> Vec<f32> {
        tone(secs, 0.001)
    }

    /// Feeds in 100 ms steps and notes at which second each piece came out.
    fn run(audio: &[f32]) -> Vec<(f64, f64, f64)> {
        let mut cutter = Cutter::new();
        let mut out = Vec::new();
        for (i, step) in audio.chunks(RATE / 10).enumerate() {
            for p in cutter.push(step) {
                let secs = |n: u64| n as f64 / RATE as f64;
                out.push((
                    secs(p.start),
                    secs(p.start + p.samples.len() as u64),
                    (i + 1) as f64 / 10.0,
                ));
            }
        }
        out
    }

    /// VOC-3.AC1: a phrase comes out soon after the pause that ends it, whatever its length.
    #[test]
    fn voc_3_ac1_a_phrase_is_cut_soon_after_its_pause() {
        let audio = [room(2.0), speech(1.0), room(3.0), speech(6.0), room(3.0)].concat();
        let got = run(&audio);
        assert_eq!(got.len(), 2, "{got:?}");
        // Short phrase: speech 2.0..3.0, cut once the pause is 1.2 s long.
        assert!((got[0].0 - 1.8).abs() < 0.05, "{got:?}");
        assert!(got[0].2 - 3.0 <= 1.4, "{got:?}");
        // Long phrase: speech 6.0..12.0, over 5 s, so a breath of 0.5 s is enough.
        assert!(got[1].2 - 12.0 <= 0.7, "{got:?}");
    }

    /// VOC-3.AC1: speech with no pause is cut at 10 s at the latest and nothing of it is lost.
    #[test]
    fn voc_3_ac1_unbroken_speech_is_cut_at_ten_seconds() {
        let audio = [room(1.0), speech(25.0), room(2.0)].concat();
        let got = run(&audio);
        assert!(got.len() >= 3, "{got:?}");
        assert!(got[0].0 <= 1.0, "{got:?}");
        for p in &got {
            assert!(p.1 - p.0 <= MAX_PIECE_SECS + 0.05, "{got:?}");
        }
        for pair in got.windows(2) {
            assert!((pair[0].1 - pair[1].0).abs() < 0.05, "no gap: {got:?}");
        }
        assert!(got[got.len() - 1].1 >= 26.0, "{got:?}");
    }

    /// VOC-3.AC8: a quiet room, a muted microphone and a click give nothing to read.
    #[test]
    fn voc_3_ac8_quiet_is_not_read() {
        assert!(run(&room(70.0)).is_empty());
        assert!(run(&vec![0.0; 20 * RATE]).is_empty());
        let click = [room(3.0), speech(0.1), room(5.0)].concat();
        assert!(run(&click).is_empty());
    }

    /// VOC-3.AC3: only the newest piece waits; the others are counted.
    #[test]
    fn voc_3_ac3_a_reader_that_is_behind_drops_pieces() {
        let piece = |start| Piece {
            start,
            samples: Vec::new(),
        };
        let mut backlog = Backlog::default();
        backlog.offer(piece(1));
        backlog.offer(piece(2));
        backlog.offer(piece(3));
        assert_eq!(backlog.take().map(|p| p.start), Some(3));
        assert_eq!(backlog.dropped(), 2);
        assert_eq!(backlog.take(), None);
        backlog.offer(piece(4));
        assert_eq!(backlog.dropped(), 2);
    }

    /// Answers with fixed words placed inside the audio it is given.
    struct Scripted {
        words: Vec<(&'static str, f64, f64)>,
        no_speech: f32,
    }

    impl Transcriber for Scripted {
        fn transcribe(
            &self,
            audio: Pcm16k<'_>,
            _language: Option<&str>,
            _progress: &mut dyn FnMut(f32) -> bool,
        ) -> Result<Transcript, CmError> {
            let at = |s: f64| audio.start + media_secs(s);
            Ok(Transcript {
                version: TRANSCRIPT_VERSION,
                language: "en".into(),
                model: "fake".into(),
                words: self
                    .words
                    .iter()
                    .map(|&(t, a, b)| Word {
                        text: t.into(),
                        start: at(a),
                        end: at(b),
                        confidence: 0.9,
                    })
                    .collect(),
                note: None,
                sounds: Vec::new(),
                segments: vec![SegmentStat {
                    start: audio.start,
                    end: at(60.0),
                    no_speech: self.no_speech,
                    avg_logprob: -0.2,
                }],
                dropped: Vec::new(),
            })
        }
    }

    fn read(audio: &[f32], piece: Piece, scripted: &Scripted) -> Vec<LiveLine> {
        let mut history = History::default();
        history.push(audio);
        read_piece(scripted, &piece, &mut history, None, None, &mut |_| true).unwrap()
    }

    /// Lines carry the time of the recording; text over the room (AC8) or over what the model
    /// calls no speech is left out.
    #[test]
    fn voc_3_lines_are_timed_in_the_recording_and_checked() {
        // 90 s, so the history (the last minute) no longer starts at the file's start.
        let audio = [room(80.0), speech(3.0), room(7.0)].concat();
        let piece = Piece {
            start: (80 * RATE) as u64,
            samples: speech(3.0),
        };
        let said = Scripted {
            words: vec![("Hello", 0.2, 0.8), ("there.", 0.9, 1.4), ("Bye", 1.5, 2.0)],
            no_speech: 0.1,
        };
        let got = read(&audio, piece.clone(), &said);
        let text: Vec<&str> = got.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(text, ["Hello there.", "Bye"]);
        assert!((got[0].start_s - 80.2).abs() < 0.01, "{got:?}");

        let unsure = Scripted {
            no_speech: 0.9,
            words: said.words.clone(),
        };
        assert!(read(&audio, piece, &unsure).is_empty());

        // The same words claimed over a stretch that is only room.
        let quiet = Piece {
            start: (40 * RATE) as u64,
            samples: room(3.0),
        };
        assert!(read(&audio, quiet, &said).iter().all(|l| l.text == "Bye"));
    }
}
