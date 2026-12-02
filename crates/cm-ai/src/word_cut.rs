//! Edit by transcript for audio (AU-9, 0.3.9): the span of recording that deleting a run of
//! transcript words removes. Pure: no files, no clock.
//!
//! The span starts a little before the first word and ends a little after the last one, so the
//! breath around the words goes too, but never further than half the gap to the neighbouring
//! word, so a word that stays is never clipped.

use cm_core::{MediaTime, Span};

use crate::transcribe::Word;

/// A word is in the range when it starts within this long of `from` or `to`.
const SLACK_MS: i64 = 50;
/// How much silence before the first word goes with it, at most.
const LEAD_MS: i64 = 40;
/// How much silence after the last word goes with it, at most.
const TAIL_MS: i64 = 120;

/// What cutting a run of words removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordCut {
    pub span: Span,
    /// Words whose start is in the range.
    pub words: usize,
}

fn ms(v: i64) -> i64 {
    MediaTime::from_millis(v).ticks()
}

/// The cut for the words that start from `from` to `to` (both are word start times), or `None`
/// when `to` is before `from` or no word starts in the range. `words` are in time order;
/// `end` is the end of the recording, which the span never passes.
pub fn word_cut_span(
    words: &[Word],
    from: MediaTime,
    to: MediaTime,
    end: MediaTime,
) -> Option<WordCut> {
    if to < from {
        return None;
    }
    let slack = ms(SLACK_MS);
    let lo = from.ticks() - slack;
    let hi = to.ticks() + slack;
    let first = words.iter().position(|w| w.start.ticks() >= lo)?;
    if words[first].start.ticks() > hi {
        return None;
    }
    let last = words.iter().rposition(|w| w.start.ticks() <= hi)?;
    if last < first {
        return None;
    }
    let head = words[first].start.ticks();
    let tail = words[first..=last]
        .iter()
        .map(|w| w.end.ticks())
        .max()
        .unwrap_or(head)
        .max(head);
    // Room before and after: half the gap to a neighbour that stays, all of it up to the ends of
    // the recording.
    let before = first
        .checked_sub(1)
        .map_or(head, |p| (head - words[p].end.ticks()).max(0) / 2);
    let after = words
        .get(last + 1)
        .map_or(end.ticks() - tail, |n| (n.start.ticks() - tail).max(0) / 2);
    let from_t = (head - ms(LEAD_MS).min(before)).max(0);
    let to_t = (tail + ms(TAIL_MS).min(after.max(0))).min(end.ticks().max(tail));
    if to_t <= from_t {
        return None;
    }
    Some(WordCut {
        span: Span::new(MediaTime::from_ticks(from_t), MediaTime::from_ticks(to_t)),
        words: last - first + 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(ms: i64) -> MediaTime {
        MediaTime::from_millis(ms)
    }

    fn w(text: &str, a: i64, b: i64) -> Word {
        Word {
            text: text.into(),
            start: t(a),
            end: t(b),
            confidence: 1.0,
        }
    }

    fn sample() -> Vec<Word> {
        vec![
            w("so", 0, 300),
            w("um", 1000, 1300),
            w("we", 1500, 1700),
            w("start", 3000, 3500),
        ]
    }

    #[test]
    fn one_word_takes_a_little_silence_either_side() {
        let c = word_cut_span(&sample(), t(1000), t(1000), t(5000)).unwrap();
        assert_eq!(c.words, 1);
        assert_eq!(c.span.from, t(960)); // 40 ms; half the 700 ms gap is more
        assert_eq!(c.span.to, t(1400)); // half the 200 ms gap (100 ms) is less than 120 ms
    }

    #[test]
    fn a_run_of_words_is_one_span() {
        let c = word_cut_span(&sample(), t(1000), t(1500), t(5000)).unwrap();
        assert_eq!(c.words, 2);
        assert_eq!(c.span.from, t(960));
        assert_eq!(c.span.to, t(1820));
    }

    #[test]
    fn neighbours_are_never_clipped() {
        let words = vec![w("a", 0, 500), w("b", 520, 1000), w("c", 1020, 1500)];
        let c = word_cut_span(&words, t(520), t(520), t(2000)).unwrap();
        assert_eq!(c.span.from, t(510));
        assert_eq!(c.span.to, t(1010));
    }

    #[test]
    fn first_word_starts_at_zero_and_last_word_stops_at_the_end() {
        let first = word_cut_span(&sample(), t(0), t(0), t(3500)).unwrap();
        assert_eq!(first.span.from, t(0));
        let last = word_cut_span(&sample(), t(3000), t(3000), t(3550)).unwrap();
        assert_eq!(last.span.to, t(3550));
        let exact = word_cut_span(&sample(), t(3000), t(3000), t(3500)).unwrap();
        assert_eq!(exact.span.to, t(3500));
    }

    #[test]
    fn no_word_in_the_range_or_a_backwards_range_gives_none() {
        assert!(word_cut_span(&sample(), t(2000), t(2200), t(5000)).is_none());
        assert!(word_cut_span(&sample(), t(1500), t(1000), t(5000)).is_none());
        assert!(word_cut_span(&[], t(0), t(1000), t(5000)).is_none());
    }

    #[test]
    fn a_start_within_50_ms_still_counts() {
        let c = word_cut_span(&sample(), t(1040), t(1040), t(5000)).unwrap();
        assert_eq!(c.words, 1);
    }
}
