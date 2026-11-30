//! What the audio editor's transcript does besides being read (AU-6 to AU-8, 0.3.8), free of any
//! display: which words might be misheard and what the small editor over them says, find and
//! replace over the caption lines (matches, "k of N", stepping), moving from word to word with the
//! keyboard, and the suggest-title states with their texts. The drawing is in
//! `ui::recording_editor::audio_tools`; the changes themselves are the daemon's
//! `fix_transcript_words`, `replace_in_transcript` and `suggest_title`.
//!
//! A word "might be misheard" when the engine's own confidence for it (`Word::confidence` in
//! `transcript.json`) is below [`DOUBTFUL_BELOW`], the threshold of the caption editor's wavy
//! underline. Nothing is guessed: a transcript whose words carry no confidence has no such words.
//! Find and replace counts its matches per caption line, exactly as `replace_in_transcript` does,
//! so "k of N" is the `occurrence` the tool takes and "Replace all" changes N matches.

use std::ops::Range;

use cm_ai::caption::CaptionLine;
use cm_ai::doubtful::DOUBTFUL_BELOW;
use cm_ai::textmatch;
use cm_core::MediaTime;
use cm_i18n::{tr, tr_ctx, trn};

use super::transcript_view::TurnText;

// ---- misheard words --------------------------------------------------------------------------

/// Whether a word with this engine confidence is drawn with the dotted line.
pub fn is_misheard(confidence: f32) -> bool {
    confidence < DOUBTFUL_BELOW
}

/// The indices (into `tt.spans`) of the words of a turn that might be misheard.
pub fn misheard_spans(tt: &TurnText) -> Vec<usize> {
    tt.spans
        .iter()
        .enumerate()
        .filter(|(_, s)| is_misheard(s.confidence))
        .map(|(i, _)| i)
        .collect()
}

/// The word without the punctuation around it ("Bemeto," is "Bemeto").
pub fn core_word(s: &str) -> &str {
    s.trim_matches(|c: char| !textmatch::is_word_char(c))
}

/// The byte range of the word without its punctuation, inside `text`, for the word at `range`
/// (`“Hũ,` gives the range of `Hũ`). Always on character boundaries; the whole `range` when the word
/// has no letters.
pub fn core_range(text: &str, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let Some(word) = text.get(range.clone()) else {
        return range;
    };
    let core = core_word(word);
    if core.is_empty() {
        return range;
    }
    let off = core.as_ptr() as usize - word.as_ptr() as usize;
    range.start + off..range.start + off + core.len()
}

/// How many times `word` occurs as a whole word (any case) in the caption lines: the N of "Fix
/// all N", and the `matches` the daemon answers.
pub fn occurrences(lines: &[CaptionLine], word: &str) -> usize {
    lines
        .iter()
        .map(|l| textmatch::count_in_line(&l.text, word, false, true))
        .sum()
}

/// A misheard word the user opened.
#[derive(Debug, Clone, PartialEq)]
pub struct Misheard {
    /// The word as the transcript has it, without punctuation.
    pub word: String,
    /// Where it starts (session time): what "Fix this one" sends as `at`, and where Play starts.
    pub start: MediaTime,
    /// Where it ends.
    pub end: MediaTime,
    /// Occurrences of the same word in the whole transcript ("Fix all N").
    pub all: usize,
}

/// The misheard word number `span` of a turn, with how often the same word occurs.
pub fn misheard_of(tt: &TurnText, span: usize, lines: &[CaptionLine]) -> Option<Misheard> {
    let s = tt.spans.get(span).filter(|s| is_misheard(s.confidence))?;
    let word = core_word(tt.text.get(s.range.clone())?).to_owned();
    if word.is_empty() {
        return None;
    }
    let all = occurrences(lines, &word).max(1);
    Some(Misheard {
        word,
        start: s.start,
        end: s.end,
        all,
    })
}

/// The span of a turn that a click at byte `at` of the text hits, if any.
pub fn span_at(tt: &TurnText, at: usize) -> Option<usize> {
    tt.spans
        .iter()
        .position(|s| s.range.start <= at && at < s.range.end)
}

/// Seconds either side of a word that "Play" lets through, so the word is heard in its place.
pub const PLAY_AROUND_S: f64 = 1.0;

/// The words of the small editor over a misheard word (board A2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MisheardTexts {
    pub heading: String,
    /// "Play 2:14".
    pub play: String,
    pub fix_one: String,
    /// "Fix all 3".
    pub fix_all: String,
    pub note: String,
    pub field_label: String,
}

/// `time` is the word's time as shown on the player (m:ss), `all` the number of occurrences.
pub fn misheard_texts(time: &str, all: usize) -> MisheardTexts {
    MisheardTexts {
        heading: tr!("Might be misheard"),
        play: tr!("Play {time}", time = time),
        fix_one: tr!("Fix this one"),
        fix_all: tr!("Fix all {n}", n = all),
        note: tr!("Fixes go into the transcript, SRT and VTT. The audio does not change."),
        field_label: tr_ctx!("field", "Correct word"),
    }
}

/// Whether "Fix all N" is offered: with one occurrence it is the same as "Fix this one".
pub fn offers_fix_all(all: usize) -> bool {
    all > 1
}

/// Whether the word typed can be sent: not empty, and not what it already is.
pub fn fix_allowed(original: &str, typed: &str) -> bool {
    let t = typed.trim();
    !t.is_empty() && t != original
}

// ---- keyboard: word to word ------------------------------------------------------------------

/// A word of the transcript the keyboard is on: the row of the list and the word in its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordPos {
    pub row: usize,
    pub span: usize,
}

/// One entry per row that holds words: the row and how many words it has and which of them
/// might be misheard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowWords {
    pub row: usize,
    pub words: usize,
    pub misheard: Vec<usize>,
}

/// The word after (or before) `from` over all rows, `None` at the ends. Without a position it
/// starts at the first (or last) word.
pub fn step_word(rows: &[RowWords], from: Option<WordPos>, forward: bool) -> Option<WordPos> {
    let flat: Vec<WordPos> = rows
        .iter()
        .flat_map(|r| (0..r.words).map(move |span| WordPos { row: r.row, span }))
        .collect();
    if flat.is_empty() {
        return None;
    }
    let at = from.and_then(|p| flat.iter().position(|q| *q == p));
    let next = match (at, forward) {
        (None, true) => 0,
        (None, false) => flat.len() - 1,
        (Some(i), true) => (i + 1).min(flat.len() - 1),
        (Some(i), false) => i.saturating_sub(1),
    };
    flat.get(next).copied()
}

/// The next (or previous) word that might be misheard, wrapping round at the ends; `None` when
/// the transcript has none.
pub fn step_misheard(rows: &[RowWords], from: Option<WordPos>, forward: bool) -> Option<WordPos> {
    let all: Vec<WordPos> = rows
        .iter()
        .flat_map(|r| {
            r.misheard
                .iter()
                .map(move |&span| WordPos { row: r.row, span })
        })
        .collect();
    if all.is_empty() {
        return None;
    }
    let key = |p: &WordPos| (p.row, p.span);
    let found = match (from, forward) {
        (None, true) => all.first(),
        (None, false) => all.last(),
        (Some(f), true) => all.iter().find(|p| key(p) > key(&f)).or(all.first()),
        (Some(f), false) => all.iter().rev().find(|p| key(p) < key(&f)).or(all.last()),
    };
    found.copied()
}

/// What a screen reader hears for the word the keyboard is on.
pub fn word_aria(word: &str, misheard: bool, time: &str) -> String {
    if misheard {
        tr!(
            "{word} at {time}, might be misheard. Press Enter to fix it.",
            word = word,
            time = time
        )
    } else {
        tr!(
            "{word} at {time}. Press Enter to play from here.",
            word = word,
            time = time
        )
    }
}

// ---- find and replace ------------------------------------------------------------------------

/// One match of the find bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// The caption line it is in.
    pub line: usize,
    /// Its byte range in the line as the daemon reads it (`nfc` of the line in one flow).
    pub range: Range<usize>,
}

/// Every match of `query` in the caption lines, in reading order: the number of a hit plus one is
/// the `occurrence` of `replace_in_transcript`.
pub fn find_hits(
    lines: &[CaptionLine],
    query: &str,
    match_case: bool,
    whole_word: bool,
) -> Vec<Hit> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let text = textmatch::nfc(&textmatch::plain(&l.text));
        for range in textmatch::matches_in_opts(&text, query, match_case, whole_word) {
            out.push(Hit { line: i, range });
        }
    }
    out
}

/// The hit after (or before) `current`, wrapping round; `None` without hits.
pub fn step_hit(current: Option<usize>, n: usize, forward: bool) -> Option<usize> {
    if n == 0 {
        return None;
    }
    Some(match (current, forward) {
        (None, true) => 0,
        (None, false) => n - 1,
        (Some(c), true) => (c + 1) % n,
        (Some(c), false) => (c + n - 1) % n,
    })
}

/// The hit to start on when the query changes: the first one at or after line `from`.
pub fn first_hit_from(hits: &[Hit], from_line: usize) -> Option<usize> {
    if hits.is_empty() {
        return None;
    }
    Some(hits.iter().position(|h| h.line >= from_line).unwrap_or(0))
}

/// Where the hit's range sits in the paragraph of its turn, when the line's text is the text the
/// paragraph shows (`None` when it was changed in a way the offsets cannot be trusted).
pub fn hit_in_turn(tt: &TurnText, lines: &[CaptionLine], hit: &Hit) -> Option<Range<usize>> {
    let (_, base) = tt.line_bases.iter().find(|(l, _)| *l == hit.line)?;
    let line = lines.get(hit.line)?;
    let shown = line.text.replace('\n', " ");
    let shown = shown.trim();
    if textmatch::nfc(&textmatch::plain(&line.text)) != shown {
        return None;
    }
    let r = base + hit.range.start..base + hit.range.end;
    (tt.text.is_char_boundary(r.start) && tt.text.is_char_boundary(r.end) && r.end <= tt.text.len())
        .then_some(r)
}

/// The words of the find bar (board A2: "2 of 6", "Replace all").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindTexts {
    pub title: String,
    pub find_label: String,
    pub replace_label: String,
    pub previous: String,
    pub next: String,
    pub replace_all: String,
    pub replace_one: String,
    pub close: String,
    pub case: String,
    pub whole_word: String,
}

pub fn find_texts() -> FindTexts {
    FindTexts {
        title: tr!("Find and replace"),
        find_label: tr_ctx!("field", "Find in the transcript"),
        replace_label: tr_ctx!("field", "Replace with"),
        previous: tr!("Previous match"),
        next: tr!("Next match"),
        replace_all: tr!("Replace all"),
        replace_one: tr!("Replace this one"),
        close: tr!("Close find and replace"),
        case: tr!("Match case"),
        whole_word: tr!("Whole word"),
    }
}

/// "2 of 6", "No matches", and nothing before a query is typed.
pub fn find_count(current: Option<usize>, n: usize, query_empty: bool) -> String {
    if query_empty {
        return String::new();
    }
    match (current, n) {
        (_, 0) => tr!("No matches"),
        (Some(c), n) => tr!("{k} of {n}", k = c + 1, n = n),
        (None, n) => trn!("{n} match", "{n} matches", n),
    }
}

/// What a finished replace says (a toast): how many, and that Undo takes it back.
pub fn replaced_note(n: usize) -> String {
    trn!(
        "{n} word replaced. Undo takes it back.",
        "{n} words replaced. Undo takes it back.",
        n
    )
}

// ---- suggest title ---------------------------------------------------------------------------

/// Where "Suggest title" is (AU-8). It runs only when the button is pressed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TitleSuggest {
    #[default]
    Idle,
    /// The model is writing.
    Asking,
    /// A suggestion to accept or edit.
    Ready,
    /// No text model is set up.
    NoModel,
    /// There is no transcript to read.
    NoTranscript,
    Failed(String),
}

impl TitleSuggest {
    /// Whether the popover under the button is open.
    pub fn open(&self) -> bool {
        !matches!(self, TitleSuggest::Idle)
    }
}

/// The words of the suggest-title button and its popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleTexts {
    pub button: String,
    pub button_aria: String,
    pub heading: String,
    pub asking: String,
    pub field_label: String,
    pub accept: String,
    pub cancel: String,
    pub again: String,
    pub no_model_title: String,
    pub no_model_body: String,
    pub open_ai: String,
    pub no_transcript: String,
    pub note: String,
}

pub fn title_texts() -> TitleTexts {
    TitleTexts {
        button: tr!("Suggest title"),
        button_aria: tr!("Suggest a title from the transcript"),
        heading: tr!("Suggested title"),
        asking: tr!("Reading the transcript\u{2026}"),
        field_label: tr_ctx!("field", "Title"),
        accept: tr_ctx!("button", "Use this title"),
        cancel: tr_ctx!("button", "Cancel"),
        again: tr_ctx!("button", "Suggest another"),
        no_model_title: tr!("Suggest title needs a text model"),
        no_model_body: tr!(
            "Choose a built-in text model on this computer on the AI page. Nothing leaves this computer."
        ),
        open_ai: tr_ctx!("button", "Open AI page"),
        no_transcript: tr!("Transcribe the recording first; the title is suggested from its words."),
        note: tr!("Made on this computer. The title changes only when you use it."),
    }
}

/// A title the user may accept: not empty, and not the one it already has.
pub fn title_allowed(current: &str, typed: &str) -> bool {
    let t = typed.trim();
    !t.is_empty() && t != current
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recedit::transcript_view::{turn_text, WordSpan};
    use cm_ai::transcribe::Word;

    fn t(ms: i64) -> MediaTime {
        MediaTime::from_millis(ms)
    }

    fn line(a: i64, b: i64, text: &str) -> CaptionLine {
        CaptionLine {
            start: t(a),
            end: t(b),
            text: text.to_owned(),
        }
    }

    fn word(a: i64, b: i64, text: &str, c: f32) -> Word {
        Word {
            text: text.to_owned(),
            start: t(a),
            end: t(b),
            confidence: c,
        }
    }

    /// Board A2: "This is cloud, BEMETO, whatever it is." with BEMETO doubtful, three times in all.
    fn sample() -> (Vec<CaptionLine>, Vec<Word>) {
        let lines = vec![
            line(0, 4_000, "This is cloud, BEMETO, whatever it is."),
            line(5_000, 8_000, "Bemeto again and bemeto once more."),
        ];
        let words = vec![
            word(0, 300, "This", 0.95),
            word(300, 500, "is", 0.95),
            word(500, 900, "cloud,", 0.9),
            word(900, 1_500, "BEMETO,", 0.31),
            word(1_500, 2_000, "whatever", 0.9),
            word(2_000, 2_200, "it", 0.9),
            word(2_200, 2_600, "is.", 0.9),
            word(5_000, 5_500, "Bemeto", 0.4),
            word(5_500, 5_900, "again", 0.9),
            word(5_900, 6_100, "and", 0.9),
            word(6_100, 6_600, "bemeto", 0.95),
            word(6_600, 6_900, "once", 0.9),
            word(6_900, 7_300, "more.", 0.9),
        ];
        (lines, words)
    }

    /// AU-7: only words below the engine's doubtful threshold are misheard; nothing is invented.
    #[test]
    fn only_low_confidence_words_might_be_misheard() {
        let (lines, words) = sample();
        let tt = turn_text(&lines, &[0, 1], &words);
        let m = misheard_spans(&tt);
        assert_eq!(m.len(), 2);
        assert_eq!(&tt.text[tt.spans[m[0]].range.clone()], "BEMETO,");
        assert!(is_misheard(0.59) && !is_misheard(0.6) && !is_misheard(1.0));
        // A transcript whose words are all confident has none.
        let sure: Vec<Word> = words
            .iter()
            .map(|w| Word {
                confidence: 0.99,
                ..w.clone()
            })
            .collect();
        assert!(misheard_spans(&turn_text(&lines, &[0, 1], &sure)).is_empty());
    }

    /// Board A2: the popover has the word without its comma, counts the same word in the whole
    /// transcript ("Fix all 3") and starts Play at the word.
    #[test]
    fn the_misheard_popover_knows_the_word_and_how_often_it_occurs() {
        let (lines, words) = sample();
        let tt = turn_text(&lines, &[0, 1], &words);
        let first = misheard_spans(&tt)[0];
        let m = misheard_of(&tt, first, &lines).unwrap();
        assert_eq!(m.word, "BEMETO");
        assert_eq!((m.start, m.end), (t(900), t(1_500)));
        assert_eq!(m.all, 3);
        // A confident word has no popover.
        assert!(misheard_of(&tt, 0, &lines).is_none());
        let tx = misheard_texts("2:14", m.all);
        assert_eq!(tx.heading, "Might be misheard");
        assert_eq!(tx.play, "Play 2:14");
        assert_eq!(tx.fix_one, "Fix this one");
        assert_eq!(tx.fix_all, "Fix all 3");
        assert_eq!(
            tx.note,
            "Fixes go into the transcript, SRT and VTT. The audio does not change."
        );
        assert!(offers_fix_all(3) && !offers_fix_all(1));
        assert!(
            fix_allowed("BEMETO", "Altus")
                && !fix_allowed("BEMETO", " BEMETO ")
                && !fix_allowed("x", " ")
        );
    }

    #[test]
    fn a_click_finds_the_word_under_it() {
        let (lines, words) = sample();
        let tt = turn_text(&lines, &[0, 1], &words);
        let at = tt.text.find("BEMETO").unwrap() + 2;
        let ix = span_at(&tt, at).unwrap();
        assert_eq!(tt.spans[ix].start, t(900));
        assert_eq!(span_at(&tt, tt.text.len() + 4), None);
    }

    fn rows() -> Vec<RowWords> {
        vec![
            RowWords {
                row: 0,
                words: 3,
                misheard: vec![1],
            },
            RowWords {
                row: 2,
                words: 2,
                misheard: vec![],
            },
            RowWords {
                row: 3,
                words: 4,
                misheard: vec![0, 3],
            },
        ]
    }

    /// Per-word keyboard access: arrows move word to word across turns and stop at the ends; the
    /// misheard-word jump wraps.
    #[test]
    fn the_keyboard_moves_from_word_to_word_and_to_the_next_misheard_one() {
        let r = rows();
        let p = |row, span| WordPos { row, span };
        assert_eq!(step_word(&r, None, true), Some(p(0, 0)));
        assert_eq!(step_word(&r, None, false), Some(p(3, 3)));
        assert_eq!(step_word(&r, Some(p(0, 2)), true), Some(p(2, 0)));
        assert_eq!(step_word(&r, Some(p(2, 0)), false), Some(p(0, 2)));
        assert_eq!(step_word(&r, Some(p(3, 3)), true), Some(p(3, 3)));
        assert_eq!(step_word(&r, Some(p(0, 0)), false), Some(p(0, 0)));
        assert_eq!(step_word(&[], None, true), None);
        assert_eq!(step_misheard(&r, None, true), Some(p(0, 1)));
        assert_eq!(step_misheard(&r, Some(p(0, 1)), true), Some(p(3, 0)));
        assert_eq!(step_misheard(&r, Some(p(3, 3)), true), Some(p(0, 1)));
        assert_eq!(step_misheard(&r, Some(p(0, 1)), false), Some(p(3, 3)));
        assert_eq!(step_misheard(&r, Some(p(2, 1)), false), Some(p(0, 1)));
        assert_eq!(step_misheard(&[], None, true), None);
        assert!(word_aria("BEMETO", true, "0:21").contains("might be misheard"));
        assert!(word_aria("cloud", false, "0:21").contains("play from here"));
    }

    /// Board A2: the find bar says "2 of 6" and steps round; matches are counted per caption line
    /// like the daemon does, so the number of a hit is the `occurrence` of the tool.
    #[test]
    fn find_counts_matches_per_line_and_steps_round() {
        let (lines, _) = sample();
        let hits = find_hits(&lines, "bemeto", false, true);
        assert_eq!(hits.len(), 3);
        assert_eq!((hits[0].line, hits[2].line), (0, 1));
        assert_eq!(find_hits(&lines, "bemeto", true, true).len(), 1);
        assert!(find_hits(&lines, "  ", false, false).is_empty());
        assert_eq!(find_count(Some(1), 6, false), "2 of 6");
        assert_eq!(find_count(None, 0, false), "No matches");
        assert_eq!(find_count(None, 0, true), "");
        assert_eq!(find_count(None, 1, false), "1 match");
        assert_eq!(step_hit(Some(2), 3, true), Some(0));
        assert_eq!(step_hit(Some(0), 3, false), Some(2));
        assert_eq!(step_hit(None, 3, true), Some(0));
        assert_eq!(step_hit(None, 0, true), None);
        assert_eq!(first_hit_from(&hits, 1), Some(1));
        assert_eq!(first_hit_from(&hits, 9), Some(0));
        assert_eq!(first_hit_from(&[], 0), None);
        let tx = find_texts();
        assert_eq!(tx.replace_all, "Replace all");
        assert_eq!(tx.title, "Find and replace");
    }

    /// A hit is placed in the paragraph of its turn at the line's offset.
    #[test]
    fn a_hit_is_placed_in_its_paragraph() {
        let (lines, words) = sample();
        let tt = turn_text(&lines, &[0, 1], &words);
        let hits = find_hits(&lines, "bemeto", false, true);
        let r = hit_in_turn(&tt, &lines, &hits[2]).unwrap();
        assert_eq!(&tt.text[r], "bemeto");
        let r = hit_in_turn(&tt, &lines, &hits[0]).unwrap();
        assert_eq!(&tt.text[r], "BEMETO");
        // A row break in the stored line reads as a space in the paragraph.
        let broken = vec![line(0, 1_000, "alpha beta\ngamma")];
        let tt = turn_text(&broken, &[0], &[]);
        let h = find_hits(&broken, "beta gamma", false, false);
        assert_eq!(h.len(), 1);
        assert_eq!(
            &tt.text[hit_in_turn(&tt, &broken, &h[0]).unwrap()],
            "beta gamma"
        );
        let _ = WordSpan {
            range: 0..1,
            start: t(0),
            end: t(1),
            confidence: 1.0,
        };
    }

    #[test]
    fn replacing_says_how_many_and_that_undo_takes_it_back() {
        assert_eq!(replaced_note(1), "1 word replaced. Undo takes it back.");
        assert_eq!(replaced_note(6), "6 words replaced. Undo takes it back.");
    }

    /// AU-8: the suggestion runs on request only, so every state besides Idle is one the user
    /// asked for; the texts name the missing text model and offer the AI page.
    #[test]
    fn suggest_title_states_and_texts() {
        assert!(!TitleSuggest::Idle.open());
        for s in [
            TitleSuggest::Asking,
            TitleSuggest::Ready,
            TitleSuggest::NoModel,
            TitleSuggest::NoTranscript,
            TitleSuggest::Failed("x".into()),
        ] {
            assert!(s.open());
        }
        assert_eq!(TitleSuggest::default(), TitleSuggest::Idle);
        let tx = title_texts();
        assert_eq!(tx.button, "Suggest title");
        assert_eq!(tx.no_model_title, "Suggest title needs a text model");
        assert_eq!(tx.open_ai, "Open AI page");
        assert!(tx.note.contains("only when you use it"));
        assert!(title_allowed("Weekly sync", "Altus pricing"));
        assert!(!title_allowed("Weekly sync", " Weekly sync "));
        assert!(!title_allowed("a", "  "));
    }

    #[test]
    fn the_core_of_a_word_skips_punctuation_on_both_sides_on_char_boundaries() {
        let t = "say “Hũ,” now";
        let start = t.find('“').unwrap();
        let end = t.find(',').unwrap() + 4; // the comma and the closing quote
        let r = core_range(t, start..end);
        assert_eq!(&t[r.clone()], "Hũ");
        assert!(t.is_char_boundary(r.start) && t.is_char_boundary(r.end));
        // No letters: the whole range, not a byte count.
        let t = "a — b";
        let d = t.find('—').unwrap();
        assert_eq!(core_range(t, d..d + 3), d..d + 3);
    }
}
