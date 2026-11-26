//! The transcript of an audio recording as it is read along (AU-2, 0.3.8), free of any display:
//! the text of a turn with the time of every word in it, which word is playing, and what a click
//! on a word does. The turns themselves are built in [`super::voice`]; the drawing is in
//! `ui::recording_editor::transcript_tab`.
//!
//! The words come from the transcript as it is (`Word` with a start and an end). The text of a
//! caption line may have been edited since, so a word is found in the text by its letters, in
//! order; a word that is no longer there is skipped, and a line none of whose words can be found
//! is one clickable piece that seeks to its start. Nothing here knows a language: the text is
//! split at white space, and a script written without spaces falls back to the whole line.

use std::ops::Range;

use cm_ai::caption::CaptionLine;
use cm_ai::transcribe::Word;
use cm_core::MediaTime;
use cm_i18n::{tr, tr_ctx, trn};

use super::voice::mid;

/// One word of a turn: where it is in the turn's text and when it is said.
#[derive(Debug, Clone, PartialEq)]
pub struct WordSpan {
    /// Byte range in [`TurnText::text`].
    pub range: Range<usize>,
    pub start: MediaTime,
    pub end: MediaTime,
    /// How sure the engine was (0 to 1); a low value is drawn as a misheard word (AU-7).
    pub confidence: f32,
}

/// The text of one turn: its caption lines joined by a space, so a sentence that a caption line
/// broke in two reads as one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TurnText {
    pub text: String,
    /// The words found in the text, in order.
    pub spans: Vec<WordSpan>,
    /// What a click can hit: every word, and a line none of whose words was found as a whole.
    pub clicks: Vec<(Range<usize>, MediaTime)>,
    /// Where each caption line of the turn starts in [`text`](Self::text): `(line index, byte
    /// offset)`. Find and replace places its matches (counted per caption line, like the daemon)
    /// in the paragraph with it.
    pub line_bases: Vec<(usize, usize)>,
}

fn norm(s: &str) -> String {
    s.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// The pieces of `text` between white space, with their byte ranges.
fn tokens(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        match (c.is_whitespace(), start) {
            (true, Some(s)) => {
                out.push(s..i);
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(s..text.len());
    }
    out
}

/// The words of `words` that belong to `line` (the ones whose middle is inside it; `words` is
/// sorted by time).
fn words_of_line<'a>(line: &CaptionLine, words: &'a [Word]) -> &'a [Word] {
    let first = words.partition_point(|w| mid(w) < line.start);
    let n = words[first..]
        .iter()
        .take_while(|w| mid(w) < line.end)
        .count();
    &words[first..first + n]
}

/// The words of one line placed in its text, offset by `base` bytes.
fn spans_of_line(text: &str, base: usize, words: &[Word]) -> Vec<WordSpan> {
    let toks = tokens(text);
    let mut out = Vec::new();
    let mut ti = 0;
    for w in words {
        let target = norm(&w.text);
        if target.is_empty() {
            continue;
        }
        // The next piece of text with the same letters; a word the text no longer has is
        // skipped, and so is a stretch of text no word names.
        let found = toks[ti..]
            .iter()
            .position(|r| norm(&text[r.clone()]) == target);
        if let Some(k) = found {
            let r = &toks[ti + k];
            out.push(WordSpan {
                range: base + r.start..base + r.end,
                start: w.start,
                end: w.end,
                confidence: w.confidence,
            });
            ti += k + 1;
        }
    }
    out
}

/// The text and the words of the turn made of caption lines `idxs`.
pub fn turn_text(lines: &[CaptionLine], idxs: &[usize], words: &[Word]) -> TurnText {
    let mut out = TurnText::default();
    for &li in idxs {
        let line = &lines[li];
        let text = line.text.replace('\n', " ");
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        if !out.text.is_empty() {
            out.text.push(' ');
        }
        let base = out.text.len();
        out.line_bases.push((li, base));
        out.text.push_str(text);
        let spans = spans_of_line(text, base, words_of_line(line, words));
        // A line is clickable word by word when most of it was found; else as a whole.
        let found = spans.len() * 2 >= tokens(text).len().max(1);
        if found {
            out.clicks
                .extend(spans.iter().map(|s| (s.range.clone(), s.start)));
            out.spans.extend(spans);
        } else {
            out.clicks.push((base..base + text.len(), line.start));
        }
    }
    out
}

/// What of a turn has been said at the playhead (AU-2): the played part is bright, the word being
/// said is marked and the rest is dimmer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadAlong {
    /// From the start of the turn's text to the start of the word being said (or the end of the
    /// last word said, between words).
    pub played: Range<usize>,
    /// The word being said now.
    pub current: Option<Range<usize>>,
}

/// The read-along state of a turn at `playhead`, `None` when the playhead is not in the turn.
pub fn read_along(
    tt: &TurnText,
    turn: (MediaTime, MediaTime),
    playhead: MediaTime,
) -> Option<ReadAlong> {
    if playhead < turn.0 || playhead > turn.1 {
        return None;
    }
    let said = tt.spans.partition_point(|s| s.start <= playhead);
    let Some(last) = said.checked_sub(1).map(|i| &tt.spans[i]) else {
        return Some(ReadAlong::default());
    };
    if playhead < last.end {
        Some(ReadAlong {
            played: 0..last.range.start,
            current: Some(last.range.clone()),
        })
    } else {
        Some(ReadAlong {
            played: 0..last.range.end,
            current: None,
        })
    }
}

/// The style ranges of the text, in order and not overlapping: `(range, kind)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shade {
    /// Said already: bright.
    Played,
    /// Being said: marked.
    Current,
    /// Not said yet: dimmer.
    Ahead,
}

/// The whole text of the turn cut into shaded pieces for [`ReadAlong`] `r`.
pub fn shades(text_len: usize, r: &ReadAlong) -> Vec<(Range<usize>, Shade)> {
    let mut out = Vec::new();
    let played_end = r.played.end.min(text_len);
    if played_end > 0 {
        out.push((0..played_end, Shade::Played));
    }
    let mut at = played_end;
    if let Some(c) = &r.current {
        let c = c.start.max(at)..c.end.min(text_len);
        if c.end > c.start {
            if c.start > at {
                // Cannot happen with `read_along` (played stops where the word starts), kept so a
                // hand-made state still gives ordered, whole pieces.
                out.push((at..c.start, Shade::Played));
            }
            at = c.end;
            out.push((c, Shade::Current));
        }
    }
    if at < text_len {
        out.push((at..text_len, Shade::Ahead));
    }
    out
}

/// "Following playback" (AU-2): the view follows the playing turn until the user scrolls, and
/// follows again when they ask or play again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follow {
    /// Scrolls itself to the turn being played.
    On,
    /// The user scrolled: leave the view alone.
    Off,
}

impl Follow {
    /// A scroll by hand.
    pub fn scrolled(self) -> Follow {
        Follow::Off
    }

    /// Play pressed, or "Follow" clicked.
    pub fn resumed(self) -> Follow {
        Follow::On
    }

    /// Whether the chip says "Following playback": only while playing and following.
    pub fn shows_chip(self, playing: bool) -> bool {
        playing && self == Follow::On
    }
}

/// The words over the transcript while it is read (AU-2): the chip that says the view follows
/// playback, and the hint beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowTexts {
    /// "Following playback" while it is playing and following, "Follow playback" (a button) after
    /// the user scrolled away while it plays, nothing while it is stopped.
    pub chip: Option<String>,
    /// Whether the chip is a button that resumes following.
    pub chip_resumes: bool,
    pub hint: String,
}

/// `misheard`: the transcript has words drawn with a dotted line (AU-7), so the hint says what
/// the line means (board A1: "Scroll to stop following \u{00B7} words with a dotted line may be
/// misheard").
pub fn follow_texts(follow: Follow, playing: bool, misheard: bool) -> FollowTexts {
    let tail = |plain: String| {
        if misheard {
            tr!(
                "{hint} \u{00B7} words with a dotted line may be misheard",
                hint = plain
            )
        } else {
            plain
        }
    };
    match (playing, follow) {
        (true, Follow::On) => FollowTexts {
            chip: Some(tr!("Following playback")),
            chip_resumes: false,
            hint: tail(tr!("Scroll to stop following")),
        },
        (true, Follow::Off) => FollowTexts {
            chip: Some(tr!("Follow playback")),
            chip_resumes: true,
            hint: tail(tr!("Click a word to play from there")),
        },
        (false, _) => FollowTexts {
            chip: None,
            chip_resumes: false,
            hint: tail(tr!("Click a word to play from there")),
        },
    }
}

/// The names of the six speaker colours, in the order of the palette (the swatches' accessible
/// names).
pub fn colour_names() -> [String; 6] {
    [
        tr_ctx!("speaker colour", "Blue"),
        tr_ctx!("speaker colour", "Green"),
        tr_ctx!("speaker colour", "Amber"),
        tr_ctx!("speaker colour", "Pink"),
        tr_ctx!("speaker colour", "Violet"),
        tr_ctx!("speaker colour", "Sky"),
    ]
}

/// The words of "Name this speaker" (AU-3): what a rename does, counted in turns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamingTexts {
    pub link: String,
    pub heading: String,
    /// "Renames 41 turns".
    pub renames: String,
}

pub fn naming_texts(turns: usize) -> NamingTexts {
    NamingTexts {
        link: tr!("Name this speaker"),
        heading: tr!("Name this speaker"),
        renames: trn!("Renames {n} turn", "Renames {n} turns", turns),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn word(a: i64, b: i64, text: &str) -> Word {
        Word {
            text: text.to_owned(),
            start: t(a),
            end: t(b),
            confidence: 1.0,
        }
    }

    fn sample() -> (Vec<CaptionLine>, Vec<Word>) {
        let lines = vec![
            line(0, 1_000, "It\u{2019}s not your fault."),
            line(1_000, 2_000, "But they\u{2019}re unhappy."),
        ];
        let words = vec![
            word(0, 300, "It\u{2019}s"),
            word(300, 500, "not"),
            word(500, 700, "your"),
            word(700, 1_000, "fault."),
            word(1_000, 1_300, "But"),
            word(1_300, 1_700, "they\u{2019}re"),
            word(1_700, 2_000, "unhappy."),
        ];
        (lines, words)
    }

    /// AU-2: the lines of a turn read as one paragraph, every word is placed in it with its time.
    #[test]
    fn a_turn_is_one_paragraph_with_the_time_of_every_word() {
        let (lines, words) = sample();
        let tt = turn_text(&lines, &[0, 1], &words);
        assert_eq!(
            tt.text,
            "It\u{2019}s not your fault. But they\u{2019}re unhappy."
        );
        assert_eq!(tt.spans.len(), 7);
        let w = &tt.spans[3];
        assert_eq!(&tt.text[w.range.clone()], "fault.");
        assert_eq!((w.start, w.end), (t(700), t(1_000)));
        // Every word is a click target that plays from its start.
        assert_eq!(tt.clicks.len(), 7);
        assert_eq!(tt.clicks[4].1, t(1_000));
        assert_eq!(&tt.text[tt.clicks[4].0.clone()], "But");
    }

    /// AU-2: played words bright, the current word marked, the rest dimmer.
    #[test]
    fn read_along_marks_played_current_and_ahead() {
        let (lines, words) = sample();
        let tt = turn_text(&lines, &[0, 1], &words);
        let r = read_along(&tt, (t(0), t(2_000)), t(550)).unwrap();
        assert_eq!(&tt.text[r.current.clone().unwrap()], "your");
        assert_eq!(&tt.text[r.played.clone()], "It\u{2019}s not ");
        let shades = shades(tt.text.len(), &r);
        assert_eq!(shades.len(), 3);
        assert_eq!(shades[0].1, Shade::Played);
        assert_eq!(shades[1].1, Shade::Current);
        assert_eq!(shades[2].1, Shade::Ahead);
        // The pieces are whole and in order.
        assert_eq!(shades[0].0.start, 0);
        assert_eq!(shades[0].0.end, shades[1].0.start);
        assert_eq!(shades[1].0.end, shades[2].0.start);
        assert_eq!(shades[2].0.end, tt.text.len());
    }

    #[test]
    fn before_the_first_word_nothing_is_played_and_outside_the_turn_nothing_is_marked() {
        let (lines, words) = sample();
        let tt = turn_text(&lines, &[0, 1], &words);
        let r = read_along(&tt, (t(0), t(2_000)), t(0)).unwrap();
        assert_eq!(&tt.text[r.current.clone().unwrap()], "It\u{2019}s");
        assert!(r.played.is_empty());
        assert!(read_along(&tt, (t(0), t(2_000)), t(2_500)).is_none());
        // Between two words (a gap in the timing) the last word stays played, none is marked.
        let gappy = vec![word(0, 100, "a"), word(900, 1_000, "b")];
        let l = vec![line(0, 1_000, "a b")];
        let tt = turn_text(&l, &[0], &gappy);
        let r = read_along(&tt, (t(0), t(1_000)), t(500)).unwrap();
        assert_eq!(r.current, None);
        assert_eq!(&tt.text[r.played], "a");
    }

    /// The text may have been edited: a word that is no longer there is skipped, the others keep
    /// their times, and a line that cannot be matched is one click that seeks to its start.
    #[test]
    fn edited_text_keeps_what_can_be_matched() {
        let words = vec![
            word(0, 300, "so"),
            word(300, 600, "they"),
            word(600, 900, "agreed"),
        ];
        let edited = vec![line(0, 900, "So they agreed.")];
        let tt = turn_text(&edited, &[0], &words);
        assert_eq!(tt.spans.len(), 3);
        let dropped = vec![line(0, 900, "They agreed")];
        let tt = turn_text(&dropped, &[0], &words);
        assert_eq!(tt.spans.len(), 2);
        assert_eq!(tt.spans[0].start, t(300));
        // Nothing matches (another language, or rewritten): one click for the line.
        let other = vec![line(0, 900, "Hoan toan khac")];
        let tt = turn_text(&other, &[0], &words);
        assert!(tt.spans.is_empty());
        assert_eq!(tt.clicks, vec![(0..tt.text.len(), t(0))]);
        assert!(read_along(&tt, (t(0), t(900)), t(400))
            .unwrap()
            .current
            .is_none());
    }

    #[test]
    fn a_repeated_word_is_matched_in_order() {
        let words = vec![
            word(0, 200, "no"),
            word(200, 400, "no"),
            word(400, 600, "no"),
        ];
        let l = vec![line(0, 600, "No, no, no.")];
        let tt = turn_text(&l, &[0], &words);
        assert_eq!(tt.spans.len(), 3);
        assert_eq!(tt.spans[1].start, t(200));
        assert!(tt.spans[0].range.end <= tt.spans[1].range.start);
    }

    /// AU-2: the view follows playback until the user scrolls, and again when asked.
    #[test]
    fn following_stops_on_a_scroll_and_resumes_on_request() {
        let f = Follow::On;
        assert!(f.shows_chip(true));
        assert!(!f.shows_chip(false));
        let off = f.scrolled();
        assert!(!off.shows_chip(true));
        assert_eq!(off.resumed(), Follow::On);
    }

    #[test]
    fn tokens_split_at_white_space_only() {
        assert_eq!(tokens("a  b\u{2019}c d"), vec![0..1, 3..8, 9..10]);
        assert!(tokens("   ").is_empty());
    }

    /// AU-2: the chip says "Following playback" only while it plays and follows, offers to follow
    /// again after a scroll, and is gone while stopped.
    #[test]
    fn the_follow_chip_and_its_hint() {
        let on = follow_texts(Follow::On, true, false);
        assert_eq!(on.chip.as_deref(), Some("Following playback"));
        assert!(!on.chip_resumes);
        assert_eq!(on.hint, "Scroll to stop following");
        // Board A1: with misheard words the hint says what the dotted line means.
        assert_eq!(
            follow_texts(Follow::On, true, true).hint,
            "Scroll to stop following \u{00B7} words with a dotted line may be misheard"
        );
        let off = follow_texts(Follow::Off, true, false);
        assert_eq!(off.chip.as_deref(), Some("Follow playback"));
        assert!(off.chip_resumes);
        let stopped = follow_texts(Follow::On, false, false);
        assert_eq!(stopped.chip, None);
        assert_eq!(stopped.hint, "Click a word to play from there");
    }

    /// AU-3: "Renames 41 turns", and the singular.
    #[test]
    fn naming_says_how_many_turns_it_renames() {
        assert_eq!(naming_texts(41).renames, "Renames 41 turns");
        assert_eq!(naming_texts(1).renames, "Renames 1 turn");
        assert_eq!(naming_texts(2).heading, "Name this speaker");
        let names = colour_names();
        assert_eq!(names[0], "Blue");
        assert_eq!(names[5], "Sky");
    }
}
