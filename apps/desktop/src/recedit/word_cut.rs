//! Edit by transcript for audio (AU-9, 0.3.9), free of any display: which words are selected,
//! which of them are already cut, what the bar over the list says, and the two daemon calls
//! (`cut_transcript_words`, `restore_segments`). The drawing and the keys are in
//! `ui::recording_editor::audio_tools` and `transcript_tab`.
//!
//! The selection is two words of the list, the one the user started on (`anchor`) and the one
//! they extended to (`head`); every word between them, over turns, is selected.

use cm_core::{MediaTime, Span};
use cm_i18n::{tr, trn};
use serde_json::json;

use super::model::EditRequest;
use super::transcript_tools::{RowWords, WordPos};

/// The selected words: from `anchor` to `head`, either way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordSel {
    pub anchor: WordPos,
    pub head: WordPos,
}

impl WordSel {
    pub fn at(p: WordPos) -> WordSel {
        WordSel { anchor: p, head: p }
    }

    /// Extends (or shrinks) the selection to `to`, keeping the anchor.
    pub fn extended(self, to: WordPos) -> WordSel {
        WordSel { head: to, ..self }
    }

    fn key(p: WordPos) -> (usize, usize) {
        (p.row, p.span)
    }

    /// First and last selected word in reading order.
    pub fn ordered(&self) -> (WordPos, WordPos) {
        if Self::key(self.anchor) <= Self::key(self.head) {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// Whether `p` is inside the selection.
    pub fn has(&self, p: WordPos) -> bool {
        let (a, b) = self.ordered();
        Self::key(a) <= Self::key(p) && Self::key(p) <= Self::key(b)
    }
}

/// Every selected word in reading order, over `rows` (the rows that hold words).
pub fn selected(rows: &[RowWords], sel: &WordSel) -> Vec<WordPos> {
    rows.iter()
        .flat_map(|r| (0..r.words).map(move |span| WordPos { row: r.row, span }))
        .filter(|p| sel.has(*p))
        .collect()
}

/// A word with its times, as the bar and the calls need them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timed {
    pub start: MediaTime,
    pub end: MediaTime,
}

/// What the selection comes to: how many words, from the first start to the last end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picked {
    pub words: usize,
    pub first_start: MediaTime,
    pub last_start: MediaTime,
    pub last_end: MediaTime,
    /// How many of the words are already cut.
    pub cut: usize,
}

pub fn picked(words: &[Timed], cuts: &[Span]) -> Option<Picked> {
    let first = words.first()?;
    let last = words.last()?;
    Some(Picked {
        words: words.len(),
        first_start: first.start,
        last_start: last.start,
        last_end: last.end,
        cut: words.iter().filter(|w| is_cut(w, cuts)).count(),
    })
}

/// A word is cut when at least half of it lies inside a cut.
pub fn is_cut(w: &Timed, cuts: &[Span]) -> bool {
    let len = (w.end - w.start).ticks();
    if len <= 0 {
        return cuts.iter().any(|c| c.from <= w.start && w.start < c.to);
    }
    let inside: i64 = cuts
        .iter()
        .map(|c| (c.to.min(w.end) - c.from.max(w.start)).ticks().max(0))
        .sum();
    inside * 2 >= len
}

impl Picked {
    /// Seconds the selection spans (first start to last end).
    pub fn secs(&self) -> f64 {
        (self.last_end - self.first_start).as_secs_f64().max(0.0)
    }

    /// Cutting makes sense when some word is still there.
    pub fn can_cut(&self) -> bool {
        self.cut < self.words
    }

    /// Restoring makes sense when some word is cut.
    pub fn can_restore(&self) -> bool {
        self.cut > 0
    }
}

/// The texts of the bar over the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarTexts {
    pub summary: String,
    pub cut: String,
    pub restore: String,
    pub clear: String,
}

pub fn bar_texts(p: &Picked) -> BarTexts {
    let secs = format!("{:.1}", p.secs());
    BarTexts {
        summary: trn!(
            "{n} word selected, {secs} s",
            "{n} words selected, {secs} s",
            p.words,
            secs = secs
        ),
        cut: tr!("Cut"),
        restore: tr!("Restore"),
        clear: tr!("Clear selection"),
    }
}

/// `cut_transcript_words` for the selection, as the editor sends it (the answer carries the
/// edit list, which the model adopts like the answer of `cut_segments`).
pub fn cut_request(capture_id: &str, p: &Picked) -> EditRequest {
    EditRequest {
        method: "cut_transcript_words",
        params: json!({
            "capture_id": capture_id,
            "from": format!("t:{}", p.first_start.ticks()),
            "to": format!("t:{}", p.last_start.ticks()),
        }),
    }
}

/// `restore_segments` over the span of the selected words.
pub fn restore_request(capture_id: &str, p: &Picked) -> EditRequest {
    EditRequest {
        method: "restore_segments",
        params: json!({
            "capture_id": capture_id,
            "ranges": [[format!("t:{}", p.first_start.ticks()), format!("t:{}", p.last_end.ticks())]],
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: f64) -> MediaTime {
        MediaTime::from_secs_f64(s).unwrap()
    }
    fn w(a: f64, b: f64) -> Timed {
        Timed {
            start: t(a),
            end: t(b),
        }
    }
    fn p(row: usize, span: usize) -> WordPos {
        WordPos { row, span }
    }
    fn rows() -> Vec<RowWords> {
        vec![
            RowWords {
                row: 1,
                words: 3,
                misheard: vec![],
            },
            RowWords {
                row: 3,
                words: 2,
                misheard: vec![],
            },
        ]
    }

    /// AC23: the selection runs from the anchor to the head over turns, either way round.
    #[test]
    fn a_selection_runs_over_turns_in_either_direction() {
        let a = WordSel::at(p(1, 1)).extended(p(3, 0));
        assert_eq!(selected(&rows(), &a), vec![p(1, 1), p(1, 2), p(3, 0)]);
        let b = WordSel::at(p(3, 0)).extended(p(1, 1));
        assert_eq!(b.ordered(), (p(1, 1), p(3, 0)));
        assert_eq!(selected(&rows(), &b), selected(&rows(), &a));
        assert_eq!(selected(&rows(), &WordSel::at(p(3, 1))), vec![p(3, 1)]);
        assert!(!a.has(p(3, 1)));
    }

    /// AC23/AC24: the bar counts words and says the span from the first start to the last end.
    #[test]
    fn the_bar_counts_words_and_seconds() {
        let words = [w(1.0, 1.4), w(1.5, 2.0), w(2.2, 4.4)];
        let pk = picked(&words, &[]).unwrap();
        assert_eq!(pk.words, 3);
        assert!((pk.secs() - 3.4).abs() < 1e-6);
        assert_eq!(bar_texts(&pk).summary, "3 words selected, 3.4 s");
        let one = picked(&words[..1], &[]).unwrap();
        assert_eq!(bar_texts(&one).summary, "1 word selected, 0.4 s");
        assert!(picked(&[], &[]).is_none());
    }

    /// AC23/AC25: a word is struck through when half of it is cut; Cut and Restore follow it.
    #[test]
    fn cut_words_are_found_by_half_of_them_inside_a_cut() {
        let cuts = [Span::new(t(1.45), t(2.1))];
        assert!(!is_cut(&w(1.0, 1.4), &cuts));
        assert!(is_cut(&w(1.5, 2.0), &cuts));
        assert!(!is_cut(&w(2.0, 3.0), &cuts));
        let words = [w(1.0, 1.4), w(1.5, 2.0)];
        let pk = picked(&words, &cuts).unwrap();
        assert_eq!(pk.cut, 1);
        assert!(pk.can_cut() && pk.can_restore());
        let all = picked(&words[1..], &cuts).unwrap();
        assert!(!all.can_cut() && all.can_restore());
        let none = picked(&words[..1], &cuts).unwrap();
        assert!(none.can_cut() && !none.can_restore());
    }

    /// AC24/AC25: the calls carry the first and last word start, and the span for a restore.
    #[test]
    fn the_calls_name_the_words_and_the_span() {
        let pk = picked(&[w(1.0, 1.4), w(2.2, 4.4)], &[]).unwrap();
        let c = cut_request("rec_1", &pk);
        assert_eq!(c.method, "cut_transcript_words");
        assert_eq!(c.params["from"], format!("t:{}", t(1.0).ticks()));
        assert_eq!(c.params["to"], format!("t:{}", t(2.2).ticks()));
        let r = restore_request("rec_1", &pk);
        assert_eq!(r.method, "restore_segments");
        assert_eq!(r.params["ranges"][0][1], format!("t:{}", t(4.4).ticks()));
    }
}
