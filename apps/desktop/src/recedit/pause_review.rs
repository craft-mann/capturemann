//! Pause review (AU-4, 0.3.8), free of any display: the pauses `suggest_cuts` found, the
//! threshold that says which are worth a look, and the review that goes through them one by one
//! (Hear it, Keep, Cut, Cut all) and counts what was cut and kept. The drawing is in
//! `ui::recording_editor::pause_bar`; the cuts themselves are the existing `cut_segments` action
//! (built with [`crate::ai::suggest::cut_request`]), so undo, revisions and agents behave as they
//! do for any cut.
//!
//! Filler words ("um", "uh") are not part of the review in 0.3.8; only `silence` suggestions are.

use cm_ai::suggest::CutSuggestion;
use cm_core::MediaTime;

/// The thresholds of "Pauses longer than", seconds.
pub const THRESHOLDS: [f64; 4] = [1.0, 1.5, 2.0, 3.0];

/// The threshold a recording starts with (the design page's "1.5 s").
pub const DEFAULT_THRESHOLD_S: f64 = 1.5;

/// The app-only setting that holds the threshold (a number of seconds from [`THRESHOLDS`]).
pub const SETTING_THRESHOLD: &str = "ai.pause_review_threshold_s";

/// "Hear it" plays the pause with this much of the speech on either side.
pub const HEAR_PAD: MediaTime = MediaTime::from_ticks(cm_core::TICKS_PER_SECOND);

/// How much of the recording the timeline shows around a pause while it is reviewed, as a
/// multiple of the pause's length (at least [`MIN_VIEW`]).
pub const VIEW_FACTOR: i64 = 8;
/// The least the timeline shows around a pause, ticks (10 s).
pub const MIN_VIEW: MediaTime = MediaTime::from_ticks(10 * cm_core::TICKS_PER_SECOND);

/// The threshold in the setting, or the default for a missing or odd value.
pub fn threshold_from(settings: &serde_json::Map<String, serde_json::Value>) -> f64 {
    settings
        .get(SETTING_THRESHOLD)
        .and_then(serde_json::Value::as_f64)
        .and_then(|v| THRESHOLDS.iter().copied().find(|t| (t - v).abs() < 1e-6))
        .unwrap_or(DEFAULT_THRESHOLD_S)
}

/// A threshold as the chip shows it: `1 s`, `1.5 s`, `2 s`, `3 s`.
pub fn threshold_label(s: f64) -> String {
    if (s - s.round()).abs() < 1e-6 {
        format!("{} s", s.round() as i64)
    } else {
        format!("{s:.1} s")
    }
}

/// A pause: a stretch of silence the daemon suggested cutting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pause {
    pub start: MediaTime,
    pub end: MediaTime,
}

impl Pause {
    pub fn len(&self) -> MediaTime {
        self.end - self.start
    }

    /// Whether it is longer than `threshold_s`.
    pub fn over(&self, threshold_s: f64) -> bool {
        self.len().as_secs_f64() + 1e-9 >= threshold_s
    }

    /// The length as the bar says it: `1.8 s`.
    pub fn len_label(&self) -> String {
        format!("{:.1} s", self.len().as_secs_f64())
    }
}

/// The silences among the suggestions, in time order.
pub fn pauses_of(suggestions: &[CutSuggestion]) -> Vec<Pause> {
    let mut out: Vec<Pause> = suggestions
        .iter()
        .filter(|s| s.kind == "silence" && s.end > s.start)
        .map(|s| Pause {
            start: s.start,
            end: s.end,
        })
        .collect();
    out.sort_by_key(|p| p.start);
    out
}

/// How many of `pauses` are at least `threshold_s` long ("Review 5 pauses").
pub fn count_over(pauses: &[Pause], threshold_s: f64) -> usize {
    pauses.iter().filter(|p| p.over(threshold_s)).count()
}

/// What was decided about a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Open,
    Cut,
    Kept,
}

/// One review of the pauses of a recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pauses: Vec<(Pause, Decision)>,
    /// "Pauses longer than"; the count of the bar follows it.
    pub threshold_s: f64,
    /// How many undo steps the cuts made so far take (one for each Cut, one for Cut all).
    pub undo_steps: usize,
    /// The length of the recording when the review began.
    pub length_before: MediaTime,
}

impl Review {
    pub fn open(pauses: &[Pause], threshold_s: f64, length_before: MediaTime) -> Review {
        Review {
            pauses: pauses.iter().map(|p| (*p, Decision::Open)).collect(),
            threshold_s,
            undo_steps: 0,
            length_before,
        }
    }

    /// The pauses the threshold lets through, decided or not, with their decision.
    fn shown(&self) -> impl Iterator<Item = &(Pause, Decision)> {
        self.pauses.iter().filter(|(p, _)| p.over(self.threshold_s))
    }

    /// N of "Pause i of N".
    pub fn total(&self) -> usize {
        self.shown().count()
    }

    /// The pause under review: the first one not decided yet.
    pub fn current(&self) -> Option<Pause> {
        self.shown()
            .find(|(_, d)| *d == Decision::Open)
            .map(|(p, _)| *p)
    }

    /// i of "Pause i of N": the position of the current pause, 1-based (the last one when the
    /// review is over).
    pub fn position(&self) -> usize {
        let done = self.shown().filter(|(_, d)| *d != Decision::Open).count();
        (done + 1).min(self.total().max(1))
    }

    pub fn is_done(&self) -> bool {
        self.current().is_none()
    }

    /// Pauses cut so far.
    pub fn cut_count(&self) -> usize {
        self.pauses
            .iter()
            .filter(|(_, d)| *d == Decision::Cut)
            .count()
    }

    /// Pauses kept so far.
    pub fn kept_count(&self) -> usize {
        self.pauses
            .iter()
            .filter(|(_, d)| *d == Decision::Kept)
            .count()
    }

    /// How many pauses are left to decide ("Cut all 5").
    pub fn open_count(&self) -> usize {
        self.shown().filter(|(_, d)| *d == Decision::Open).count()
    }

    /// Tab: leaves the pause as it is and moves on.
    pub fn keep(&mut self) {
        if let Some(i) = self.current_index() {
            self.pauses[i].1 = Decision::Kept;
        }
    }

    /// Enter: the pause to send to `cut_segments`, then on to the next. One undo step.
    pub fn cut_one(&mut self) -> Option<Pause> {
        let i = self.current_index()?;
        self.pauses[i].1 = Decision::Cut;
        self.undo_steps += 1;
        Some(self.pauses[i].0)
    }

    /// "Cut all N": every pause not decided yet, for one `cut_segments`. One undo step.
    pub fn cut_all(&mut self) -> Vec<Pause> {
        let threshold = self.threshold_s;
        let mut out = Vec::new();
        for (p, d) in &mut self.pauses {
            if *d == Decision::Open && p.over(threshold) {
                *d = Decision::Cut;
                out.push(*p);
            }
        }
        if !out.is_empty() {
            self.undo_steps += 1;
        }
        out
    }

    /// The chevron "Previous pause": the pause just before the current one that was kept comes
    /// back to be decided again. A pause that was cut is gone (Undo takes it back). Returns
    /// whether one came back.
    pub fn previous(&mut self) -> bool {
        let threshold = self.threshold_s;
        let before = self.current_index().unwrap_or(self.pauses.len());
        let found = self.pauses[..before]
            .iter()
            .rposition(|(p, d)| *d == Decision::Kept && p.over(threshold));
        match found {
            Some(i) => {
                self.pauses[i].1 = Decision::Open;
                true
            }
            None => false,
        }
    }

    /// Whether [`previous`](Self::previous) has a pause to go back to.
    pub fn has_previous(&self) -> bool {
        let threshold = self.threshold_s;
        let before = self.current_index().unwrap_or(self.pauses.len());
        self.pauses[..before]
            .iter()
            .any(|(p, d)| *d == Decision::Kept && p.over(threshold))
    }

    /// A new threshold: the count follows, what was decided stays decided.
    pub fn set_threshold(&mut self, s: f64) {
        self.threshold_s = s;
    }

    /// What "Hear it" plays: the current pause with [`HEAR_PAD`] either side, inside the
    /// recording.
    pub fn hear_range(&self, total: MediaTime) -> Option<(MediaTime, MediaTime)> {
        let p = self.current()?;
        Some((
            (p.start - HEAR_PAD).max(MediaTime::ZERO),
            (p.end + HEAR_PAD).min(total),
        ))
    }

    /// What the timeline shows while this pause is reviewed: the pause in the middle of a window
    /// [`VIEW_FACTOR`] times as long (at least [`MIN_VIEW`]), inside the recording.
    pub fn view_range(&self, total: MediaTime) -> Option<(MediaTime, MediaTime)> {
        let p = self.current()?;
        Some(view_around(p, total))
    }

    /// The spans still to decide, for the shading on the waveform.
    pub fn open_spans(&self) -> Vec<(MediaTime, MediaTime)> {
        self.shown()
            .filter(|(_, d)| *d == Decision::Open)
            .map(|(p, _)| (p.start, p.end))
            .collect()
    }

    fn current_index(&self) -> Option<usize> {
        let threshold = self.threshold_s;
        self.pauses
            .iter()
            .position(|(p, d)| *d == Decision::Open && p.over(threshold))
    }
}

/// The window around a pause (see [`Review::view_range`]).
pub fn view_around(p: Pause, total: MediaTime) -> (MediaTime, MediaTime) {
    let want = MediaTime::from_ticks((p.len().ticks() * VIEW_FACTOR).max(MIN_VIEW.ticks()));
    let mid = MediaTime::from_ticks((p.start.ticks() + p.end.ticks()) / 2);
    let half = MediaTime::from_ticks(want.ticks() / 2);
    let mut from = (mid - half).max(MediaTime::ZERO);
    let mut to = (from + want).min(total);
    if to - from < want {
        from = (to - want).max(MediaTime::ZERO);
        to = to.max(from);
    }
    (from, to)
}

/// What the bar says after the review (A3, "After the review").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub cut: usize,
    pub kept: usize,
    /// The recording before and after, `m:ss.d`.
    pub before: String,
    pub after: String,
    /// How much shorter, seconds with a tenth (`7.3 s`).
    pub shorter: String,
}

/// The summary of a finished review; `after` is the length of the recording now.
pub fn summary(r: &Review, after: MediaTime) -> Summary {
    let shorter = (r.length_before - after).max(MediaTime::ZERO);
    Summary {
        cut: r.cut_count(),
        kept: r.kept_count(),
        before: super::voice::clock_tenths(r.length_before),
        after: super::voice::clock_tenths(after),
        shorter: format!("{:.1} s", shorter.as_secs_f64()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(ms: i64) -> MediaTime {
        MediaTime::from_millis(ms)
    }

    fn p(a: i64, b: i64) -> Pause {
        Pause {
            start: t(a),
            end: t(b),
        }
    }

    fn five() -> Vec<Pause> {
        vec![
            p(10_000, 11_100),
            p(20_000, 21_800),
            p(30_000, 32_100),
            p(40_000, 43_200),
            p(50_000, 51_600),
        ]
    }

    #[test]
    fn only_silences_are_pauses_and_they_are_in_time_order() {
        let s = |a, b, k: &str| CutSuggestion {
            start: t(a),
            end: t(b),
            kind: k.to_owned(),
            detail: String::new(),
        };
        let got = pauses_of(&[
            s(5_000, 6_000, "filler"),
            s(3_000, 4_500, "silence"),
            s(1_000, 2_500, "silence"),
        ]);
        assert_eq!(got, vec![p(1_000, 2_500), p(3_000, 4_500)]);
    }

    /// AU-4: the threshold is 1, 1.5, 2 or 3 s and the count follows it.
    #[test]
    fn the_count_follows_the_threshold() {
        let ps = five();
        // 1.1, 1.8, 2.1, 3.2, 1.6 s long.
        assert_eq!(count_over(&ps, 1.0), 5);
        assert_eq!(count_over(&ps, 1.5), 4);
        assert_eq!(count_over(&ps, 2.0), 2);
        assert_eq!(count_over(&ps, 3.0), 1);
        assert_eq!(THRESHOLDS, [1.0, 1.5, 2.0, 3.0]);
        assert_eq!(threshold_label(1.5), "1.5 s");
        assert_eq!(threshold_label(3.0), "3 s");
    }

    #[test]
    fn the_threshold_setting_defaults_and_ignores_odd_values() {
        let mut m = serde_json::Map::new();
        assert_eq!(threshold_from(&m), 1.5);
        m.insert(SETTING_THRESHOLD.into(), serde_json::json!(2.0));
        assert_eq!(threshold_from(&m), 2.0);
        m.insert(SETTING_THRESHOLD.into(), serde_json::json!(7.0));
        assert_eq!(threshold_from(&m), 1.5);
    }

    /// AU-4 (A3 board): "Pause 1 of 5", Keep moves on, Cut cuts and moves on, Cut all cuts what
    /// is left, and the review counts what was cut and kept.
    #[test]
    fn a_review_goes_pause_by_pause() {
        let mut r = Review::open(&five(), 1.0, t(370_800));
        assert_eq!((r.position(), r.total()), (1, 5));
        assert_eq!(r.current(), Some(p(10_000, 11_100)));
        assert_eq!(r.open_count(), 5);
        r.keep();
        assert_eq!((r.position(), r.total()), (2, 5));
        assert_eq!(r.cut_one(), Some(p(20_000, 21_800)));
        assert_eq!(r.cut_one(), Some(p(30_000, 32_100)));
        assert_eq!((r.position(), r.total()), (4, 5));
        let rest = r.cut_all();
        assert_eq!(rest, vec![p(40_000, 43_200), p(50_000, 51_600)]);
        assert!(r.is_done());
        assert_eq!((r.cut_count(), r.kept_count()), (4, 1));
        // Two single cuts and one Cut all: three undo steps.
        assert_eq!(r.undo_steps, 3);
        assert_eq!(r.cut_one(), None);
        assert_eq!(r.position(), 5);
    }

    /// AU-4: a new threshold changes "N" and what is left, never what was decided.
    #[test]
    fn a_new_threshold_keeps_the_decisions() {
        let mut r = Review::open(&five(), 1.0, t(100_000));
        r.cut_one();
        r.set_threshold(2.0);
        assert_eq!(r.total(), 2);
        assert_eq!(r.current(), Some(p(30_000, 32_100)));
        assert_eq!(r.open_count(), 2);
        r.set_threshold(1.0);
        assert_eq!(r.total(), 5);
        assert_eq!(r.cut_count(), 1);
        assert_eq!(r.current(), Some(p(20_000, 21_800)));
    }

    /// "Hear it" plays a second either side of the pause, inside the recording.
    #[test]
    fn hear_it_has_a_second_either_side() {
        let r = Review::open(&[p(500, 2_000), p(59_000, 60_000)], 1.0, t(60_000));
        assert_eq!(r.hear_range(t(60_000)), Some((t(0), t(3_000))));
        let mut r = r;
        r.keep();
        assert_eq!(r.hear_range(t(60_000)), Some((t(58_000), t(60_000))));
        r.keep();
        assert_eq!(r.hear_range(t(60_000)), None);
        let r = Review::open(&[p(58_500, 60_000)], 1.0, t(60_000));
        assert_eq!(r.hear_range(t(60_000)), Some((t(57_500), t(60_000))));
    }

    /// AU-4: the timeline zooms to the pause: a window of at least 10 s with the pause in the
    /// middle, never outside the recording.
    #[test]
    fn the_view_centres_on_the_pause() {
        let total = t(370_000);
        let (a, b) = view_around(p(100_000, 101_000), total);
        assert_eq!(b - a, MIN_VIEW);
        assert!(a < t(100_000) && b > t(101_000));
        // At the start and at the end the window slides instead of shrinking.
        let (a, b) = view_around(p(500, 1_500), total);
        assert_eq!((a, b - a), (MediaTime::ZERO, MIN_VIEW));
        let (a, b) = view_around(p(368_500, 369_500), total);
        assert_eq!((b, b - a), (total, MIN_VIEW));
        // A long pause gets a window eight times as long.
        let (a, b) = view_around(p(100_000, 110_000), total);
        assert_eq!(b - a, t(80_000));
    }

    /// AU-4 (A3 "After the review"): "4 pauses cut, 1 kept", the length before and after.
    #[test]
    fn the_summary_counts_what_was_cut_and_kept() {
        let mut r = Review::open(&five(), 1.0, t(370_800));
        r.keep();
        r.cut_all();
        let s = summary(&r, t(363_500));
        assert_eq!((s.cut, s.kept), (4, 1));
        assert_eq!(s.before, "6:10.8");
        assert_eq!(s.after, "6:03.5");
        assert_eq!(s.shorter, "7.3 s");
    }

    #[test]
    fn open_spans_are_the_shading() {
        let mut r = Review::open(&five(), 2.0, t(100_000));
        assert_eq!(r.open_spans().len(), 2);
        r.cut_one();
        assert_eq!(r.open_spans(), vec![(t(40_000), t(43_200))]);
    }

    /// Board A3's chevrons: a pause that was kept comes back when the reviewer goes back; a pause
    /// that was cut does not.
    #[test]
    fn going_back_reopens_a_kept_pause_only() {
        let mut r = Review::open(&five(), 1.0, t(370_800));
        assert!(!r.has_previous() && !r.previous());
        r.keep();
        r.cut_one();
        assert_eq!(r.position(), 3);
        assert!(r.has_previous());
        assert!(r.previous());
        assert_eq!(r.current(), Some(five()[0]));
        // Only the kept one came back; the cut one (the second) never does.
        assert!(!r.previous());
        r.keep();
        assert!(r.previous());
        assert_eq!(r.current(), Some(five()[0]));
    }
}
