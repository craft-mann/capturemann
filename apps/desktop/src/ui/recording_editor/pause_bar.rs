//! The pause review of the audio editor (AU-4, 0.3.8): "Review N pauses" in the player row opens
//! a bar that goes through the pauses `suggest_cuts` found, one at a time, with Hear it (Space),
//! Keep (Tab), Cut (Enter) and Cut all, and a threshold of 1, 1.5, 2 or 3 s. The timeline zooms to
//! each pause in turn. After the last one the bar says how many were cut and kept and how much
//! shorter the recording is, with Undo (the cuts' own steps).
//!
//! The rules and the counting are in `crate::recedit::pause_review` (unit tested); this file holds
//! the texts of the bar (also unit tested), the daemon calls and the drawing. A cut is the
//! existing `cut_segments` action, sent through the editor's own request queue like every other
//! cut, so undo, revisions (`user`) and agents behave as they do for any cut. Filler words are
//! not part of the review in this release.

use cm_ai::suggest::CutSuggestion;
use cm_core::MediaTime;
use cm_i18n::{tr, trn};
use gpui::{div, prelude::*, px, AnyElement, Context, Role, SharedString};

use super::{RecordingEditor, Session};
use crate::recedit::model::EditRequest;
use crate::recedit::pause_review::{
    self as pr, count_over, pauses_of, summary, threshold_label, Pause, Review, THRESHOLDS,
};
use crate::recedit::voice::clock;
use crate::theme::{scale, type_scale, Theme};
use crate::ui::components::{icon, label_fill, shrink_text};
use crate::ui::paint::{rgba_of, TextExt};

/// What the bar says while a pause is under review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewingText {
    /// "Pause 1 of 5".
    pub title: String,
    /// "1.8 s at 1:18".
    pub detail: String,
    /// "Cut all 5".
    pub cut_all: String,
}

/// What the bar says when no pause is left to decide, or none is long enough.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BarText {
    Reviewing(ReviewingText),
    /// The threshold lets no pause through: "No pauses longer than 3 s".
    Empty(String),
    /// After the review.
    Done(DoneText),
}

/// The bar after the review (the design's "After the review").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoneText {
    pub heading: String,
    /// "4 pauses cut, 1 kept · 7.3 s shorter".
    pub counts: String,
    /// "6:10.8 → 6:03.5".
    pub lengths: String,
    pub note: String,
}

/// The text of the bar for `r`; `after` is the length of the recording now.
pub fn bar_text(r: &Review, after: MediaTime) -> BarText {
    if let Some(p) = r.current() {
        return BarText::Reviewing(ReviewingText {
            title: tr!("Pause {i} of {n}", i = r.position(), n = r.total()),
            detail: tr!(
                "{length} at {time}",
                length = p.len_label(),
                time = clock(p.start)
            ),
            cut_all: tr!("Cut all {n}", n = r.open_count()),
        });
    }
    if r.total() == 0 {
        return BarText::Empty(tr!(
            "No pauses longer than {threshold}",
            threshold = threshold_label(r.threshold_s)
        ));
    }
    let s = summary(r, after);
    BarText::Done(DoneText {
        heading: tr!("After the review"),
        counts: tr!(
            "{cut}, {kept} kept \u{00B7} {shorter} shorter",
            cut = trn!("{n} pause cut", "{n} pauses cut", s.cut),
            kept = s.kept,
            shorter = s.shorter
        ),
        lengths: tr!(
            "{before} \u{2192} {after}",
            before = s.before,
            after = s.after
        ),
        note: tr!("Cuts are joined with a short crossfade; the transcript times move with them."),
    })
}

fn suggestion_of(p: Pause) -> CutSuggestion {
    CutSuggestion {
        start: p.start,
        end: p.end,
        kind: "silence".to_owned(),
        detail: p.len_label(),
    }
}

impl RecordingEditor {
    /// N of "Review N pauses": the pauses over the threshold, `None` when there is nothing to
    /// review (no suggestions yet, none long enough, or a review is open).
    pub(super) fn review_button_count(&self) -> Option<usize> {
        if self.voice_ui.review.is_some() {
            return None;
        }
        let list = self.ai.cuts.as_ref()?;
        let n = count_over(&pauses_of(list.items()), self.voice_ui.pause_threshold);
        (n > 0).then_some(n)
    }

    /// The spans to shade on the waveform: the pauses still to decide while a review is open,
    /// else the suggestions (the silences over the threshold, and the filler words).
    pub(super) fn shaded_pauses(&self) -> Vec<(MediaTime, MediaTime)> {
        if let Some(r) = &self.voice_ui.review {
            return r.open_spans();
        }
        let threshold = self.voice_ui.pause_threshold;
        self.ai
            .cuts
            .as_ref()
            .map(|l| {
                l.items()
                    .iter()
                    .filter(|c| {
                        c.kind != "silence"
                            || Pause {
                                start: c.start,
                                end: c.end,
                            }
                            .over(threshold)
                    })
                    .map(|c| (c.start, c.end))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// "Review N pauses": opens the bar on the first pause over the threshold.
    pub(super) fn review_open(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.ai.cuts.as_ref() else {
            return;
        };
        let pauses = pauses_of(list.items());
        let threshold = self.voice_ui.pause_threshold;
        let Some(s) = self.session() else { return };
        let before = s.model.output_duration();
        self.voice_ui.review = Some(Review::open(&pauses, threshold, before));
        self.voice_ui.shortcuts_open = false;
        self.review_show_current(cx);
    }

    /// Zooms the timeline to the pause under review and puts the playhead at its start.
    fn review_show_current(&mut self, cx: &mut Context<Self>) {
        let Some(r) = &self.voice_ui.review else {
            return;
        };
        let (Some(p), Some(s)) = (r.current(), self.session_ref_end()) else {
            cx.notify();
            return;
        };
        let (from, to) = pr::view_around(p, s);
        if let Some(s) = self.session() {
            crate::recedit::range::show_range(&mut s.geom, from, to);
            s.model.seek(p.start);
            s.pacer.stop();
        }
        cx.notify();
    }

    fn session_ref_end(&self) -> Option<MediaTime> {
        match &self.load {
            super::Load::Ready(s) => Some(s.model.basis.end),
            _ => None,
        }
    }

    /// Space: plays the pause with a second of speech either side, then stops.
    pub(super) fn review_hear(&mut self, cx: &mut Context<Self>) {
        let Some(end) = self.session_ref_end() else {
            return;
        };
        let Some((from, to)) = self
            .voice_ui
            .review
            .as_ref()
            .and_then(|r| r.hear_range(end))
        else {
            return;
        };
        if let Some(s) = self.session() {
            s.model.seek(from);
            s.model.playing = true;
            s.pacer.stop();
        }
        self.voice_ui.hear_stop = Some(to);
        cx.notify();
    }

    /// Tab: keeps the pause and moves on.
    pub(super) fn review_keep(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = &mut self.voice_ui.review {
            r.keep();
        }
        self.review_after_decision(cx);
    }

    /// Enter: cuts the pause (`cut_segments`) and moves on.
    pub(super) fn review_cut(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id.clone() else { return };
        let Some(p) = self.voice_ui.review.as_mut().and_then(Review::cut_one) else {
            return;
        };
        if let Some(req) = crate::ai::suggest::cut_request(&id, &[suggestion_of(p)]) {
            self.send(vec![req], cx);
        }
        self.review_after_decision(cx);
    }

    /// "Cut all N": every pause left, in one `cut_segments` (one undo step).
    pub(super) fn review_cut_all(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id.clone() else { return };
        let cuts: Vec<CutSuggestion> = self
            .voice_ui
            .review
            .as_mut()
            .map(Review::cut_all)
            .unwrap_or_default()
            .into_iter()
            .map(suggestion_of)
            .collect();
        if let Some(req) = crate::ai::suggest::cut_request(&id, &cuts) {
            self.send(vec![req], cx);
        }
        self.review_after_decision(cx);
    }

    fn review_after_decision(&mut self, cx: &mut Context<Self>) {
        self.voice_ui.hear_stop = None;
        if let Some(s) = self.session() {
            s.model.playing = false;
            s.pacer.stop();
        }
        self.review_show_current(cx);
    }

    /// The close button and Esc: the bar goes, the timeline shows the whole recording again.
    pub(super) fn review_close(&mut self, cx: &mut Context<Self>) {
        self.voice_ui.review = None;
        self.voice_ui.hear_stop = None;
        self.voice_ui.threshold_open = false;
        if let Some(s) = self.session() {
            s.geom.zoom = 1.0;
            s.geom.scroll = MediaTime::ZERO;
        }
        cx.notify();
    }

    /// Undo after the review: the steps the review made, in one go.
    pub(super) fn review_undo(&mut self, cx: &mut Context<Self>) {
        let n = self.voice_ui.review.as_ref().map_or(0, |r| r.undo_steps);
        let reqs: Vec<EditRequest> = {
            let Some(s) = self.session() else { return };
            (0..n)
                .flat_map(|_| s.model.command(crate::recedit::keys::Cmd::Undo))
                .collect()
        };
        self.review_close(cx);
        self.send(reqs, cx);
    }

    /// A threshold chosen: the count follows, and it is remembered (an app-only view setting).
    pub(super) fn review_set_threshold(&mut self, seconds: f64, cx: &mut Context<Self>) {
        self.voice_ui.pause_threshold = seconds;
        if let Some(r) = &mut self.voice_ui.review {
            r.set_threshold(seconds);
        }
        let app = self.app.clone();
        cx.defer(move |cx| {
            crate::ui::app::set_setting(&app, pr::SETTING_THRESHOLD, serde_json::json!(seconds), cx)
        });
        if self.voice_ui.review.is_some() {
            self.review_show_current(cx);
        } else {
            cx.notify();
        }
    }

    /// The keys of the review bar. `true` when the key was the review's.
    pub(super) fn review_key(
        &mut self,
        key: &str,
        secondary: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(r) = &self.voice_ui.review else {
            return false;
        };
        let done = r.is_done();
        match (key, done) {
            ("escape", _) => self.review_close(cx),
            ("z", true) if secondary && !shift && r.undo_steps > 0 => self.review_undo(cx),
            ("space", false) => self.review_hear(cx),
            ("tab", false) => self.review_keep(cx),
            ("enter", false) => self.review_cut(cx),
            _ => return false,
        }
        true
    }

    /// The review bar above the player row, `None` when no review is open.
    pub(super) fn review_bar(
        &self,
        t: &Theme,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let r = self.voice_ui.review.as_ref()?;
        let text = bar_text(r, s.model.output_duration());
        let button = |id: &'static str, label: String, key: Option<&str>, primary: bool| {
            let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
            // Board A3: Cut is the one amber button (the warning tone, never red), Cut all has
            // no border.
            let amber = primary;
            let ghost = id == "re-review-cut-all";
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(SharedString::from(label.clone()))
                .focusable()
                .tab_stop(true)
                .h(px(32.))
                .px(px(12.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .rounded(px(scale::RADIUS_SM))
                .border_1()
                .border_color(if amber {
                    rgba_of(t.warning)
                } else if ghost {
                    gpui::transparent_black().into()
                } else {
                    rgba_of(t.border)
                })
                .bg(if amber {
                    rgba_of(t.warning)
                } else if ghost {
                    gpui::transparent_black().into()
                } else {
                    rgba_of(t.surface)
                })
                .text_size(px(13.))
                .font_weight(if amber {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::NORMAL
                })
                .text_color(if amber {
                    rgba_of(t.ink)
                } else if ghost {
                    rgba_of(t.text_2)
                } else {
                    rgba_of(t.text)
                })
                .cursor_pointer()
                .when(!amber, |d| d.hover(move |st| st.bg(hover)))
                .focus_visible(move |st| st.border_color(focus))
                .child(SharedString::from(label))
                .children(key.map(|k| {
                    div()
                        .mono()
                        .text_size(px(11.))
                        .text_color(if amber {
                            rgba_of(t.ink)
                        } else {
                            rgba_of(t.mist)
                        })
                        .child(SharedString::from(k.to_owned()))
                }))
        };
        let close = div()
            .id("re-review-close")
            .role(Role::Button)
            .aria_label(tr!("Close the pause review"))
            .focusable()
            .tab_stop(true)
            .size(px(32.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(scale::RADIUS_SM))
            .cursor_pointer()
            .hover({
                let h = rgba_of(t.raised);
                move |st| st.bg(h)
            })
            .focus_visible({
                let f = rgba_of(t.text);
                move |st| st.border_1().border_color(f)
            })
            .tooltip(crate::ui::tooltip::tip(
                tr!("Close the pause review"),
                vec!["Esc".to_owned()],
            ))
            .child(icon("x", 14., t.text_2))
            .on_click(cx.listener(|this, _, _, cx| this.review_close(cx)));
        let threshold = |cx: &mut Context<Self>| {
            let current = self.voice_ui.pause_threshold;
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(type_scale::CAPTION))
                        .text_color(rgba_of(t.mist))
                        .child(tr!("Pauses longer than")),
                )
                .child(self.threshold_field(t, current, cx))
        };
        let body: AnyElement = match text {
            BarText::Reviewing(rt) => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .child(icon("scissors", 16., t.warning))
                .child(
                    div()
                        .id("re-review-title")
                        .role(Role::Status)
                        .aria_label(SharedString::from(format!("{}, {}", rt.title, rt.detail)))
                        .flex()
                        .flex_none()
                        .items_baseline()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(SharedString::from(rt.title)),
                        )
                        .child(
                            div()
                                .mono()
                                .tnum()
                                .text_size(px(12.))
                                .text_color(rgba_of(t.text_3))
                                .child(SharedString::from(rt.detail)),
                        ),
                )
                .child(self.review_chevrons(t, cx))
                .child(rule(t))
                .child(
                    // i18n-ignore (key name)
                    button("re-review-hear", tr!("Hear it"), Some("Space"), false)
                        .on_click(cx.listener(|this, _, _, cx| this.review_hear(cx))),
                )
                .child(
                    button("re-review-keep", tr!("Keep"), Some("\u{21E5}"), false)
                        .on_click(cx.listener(|this, _, _, cx| this.review_keep(cx))),
                )
                .child(
                    button("re-review-cut", tr!("Cut"), Some("\u{21B5}"), true)
                        .on_click(cx.listener(|this, _, _, cx| this.review_cut(cx))),
                )
                .child(rule(t))
                .child(
                    button("re-review-cut-all", rt.cut_all, None, false)
                        .on_click(cx.listener(|this, _, _, cx| this.review_cut_all(cx))),
                )
                .child(div().flex_1())
                .child(threshold(cx))
                .child(close)
                .into_any_element(),
            BarText::Empty(msg) => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .child(icon("scissors", 16., t.mist))
                .child(
                    div()
                        .id("re-review-empty")
                        .role(Role::Status)
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(px(type_scale::UI))
                        .text_color(rgba_of(t.text_2))
                        .child(label_fill(SharedString::from(msg))),
                )
                .child(threshold(cx))
                .child(close)
                .into_any_element(),
            BarText::Done(d) => div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.))
                        .child(icon("check", 16., t.text_2))
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(type_scale::UI))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(SharedString::from(d.heading)),
                        )
                        .child(
                            div()
                                .id("re-review-counts")
                                .role(Role::Status)
                                .aria_label(SharedString::from(format!(
                                    "{}, {}",
                                    d.counts, d.lengths
                                )))
                                .min_w(px(0.))
                                .text_size(px(type_scale::UI))
                                .text_color(rgba_of(t.text_2))
                                .child(label_fill(SharedString::from(d.counts))),
                        )
                        .child(
                            div()
                                .mono()
                                .tnum()
                                .flex_none()
                                .text_size(px(type_scale::CAPTION))
                                .text_color(rgba_of(t.mist))
                                .child(SharedString::from(d.lengths)),
                        )
                        .child(div().flex_1())
                        .children((r.undo_steps > 0).then(|| {
                            button(
                                "re-review-undo",
                                tr_ctx_undo(),
                                Some(&super::player_row::undo_chord(
                                    crate::shortcuts::Platform::current(),
                                )),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.review_undo(cx)))
                        }))
                        .child(close),
                )
                .child(
                    div()
                        .pl(px(26.))
                        .text_size(px(type_scale::CAPTION))
                        .text_color(rgba_of(t.mist))
                        .child(label_fill(SharedString::from(d.note))),
                )
                .into_any_element(),
        };
        Some(
            div()
                .id("re-review-bar")
                .role(Role::Group)
                .aria_label(tr!("Pause review"))
                .mx(px(12.))
                .mt(px(8.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(12.))
                .border_1()
                .border_color(rgba_of(t.warning.with_alpha(115)))
                .bg(rgba_of(t.surface_2))
                .shadow_lg()
                .child(body)
                .into_any_element(),
        )
    }
}

/// A 1 px divider between groups of the bar.
fn rule(t: &Theme) -> gpui::Div {
    div()
        .w(px(1.))
        .h(px(22.))
        .mx(px(6.))
        .flex_none()
        .bg(rgba_of(t.line))
}

impl RecordingEditor {
    /// The two small arrows after the title: back to the pause kept before, and on to the next
    /// (which keeps this one).
    fn review_chevrons(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        use crate::ui::components::icon_button;
        let has_prev = self
            .voice_ui
            .review
            .as_ref()
            .is_some_and(Review::has_previous);
        let prev = icon_button(
            t,
            "re-review-prev",
            "chevron-left",
            tr!("Previous pause"),
            false,
            None,
        )
        .size(px(26.));
        let prev = if has_prev {
            prev.on_click(cx.listener(|this, _, _, cx| this.review_previous(cx)))
                .into_any_element()
        } else {
            prev.opacity(0.45).cursor_default().into_any_element()
        };
        let next = icon_button(
            t,
            "re-review-next",
            "chevron-right",
            tr!("Next pause (keeps this one)"),
            false,
            None,
        )
        .size(px(26.))
        .on_click(cx.listener(|this, _, _, cx| this.review_keep(cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .ml(px(6.))
            .child(prev)
            .child(next)
            .into_any_element()
    }

    /// "Pauses longer than [1.5 s v]": a field that opens the list of 1, 1.5, 2 and 3 s.
    fn threshold_field(&self, t: &Theme, current: f64, cx: &mut Context<Self>) -> AnyElement {
        let open = self.voice_ui.threshold_open;
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        let label = threshold_label(current);
        let field = div()
            .id("re-pause-threshold")
            .role(Role::ComboBox)
            .aria_label(SharedString::from(tr!("Pauses longer than")))
            .aria_expanded(open)
            .focusable()
            .tab_stop(true)
            .h(px(28.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(9.))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.field))
            .text_size(px(12.))
            .text_color(rgba_of(t.text))
            .cursor_pointer()
            .hover(move |st| st.bg(hover))
            .focus_visible(move |st| st.border_color(focus))
            .child(shrink_text(SharedString::from(label)))
            .child(icon("chevron-down", 12., t.mist))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.voice_ui.just_closed("threshold") {
                    return;
                }
                this.voice_ui.threshold_open = !this.voice_ui.threshold_open;
                cx.notify();
            }));
        let list = open.then(|| {
            let mut menu = div()
                .id("re-pause-threshold-list")
                .occlude()
                .role(Role::ListBox)
                .aria_label(SharedString::from(tr!("Pauses longer than")))
                .w(px(96.))
                .p(px(4.))
                .flex()
                .flex_col()
                .rounded(px(10.))
                .border_1()
                .border_color(rgba_of(t.line))
                .bg(rgba_of(t.surface_2))
                .shadow_lg()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.voice_ui.note_closed("threshold");
                    this.voice_ui.threshold_open = false;
                    cx.notify();
                }));
            for &v in THRESHOLDS.iter() {
                let on = (v - current).abs() < 1e-6;
                let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("re-pause-threshold-{v}")))
                        .role(Role::ListBoxOption)
                        .aria_selected(on)
                        .aria_label(SharedString::from(threshold_label(v)))
                        .focusable()
                        .tab_stop(true)
                        .h(px(28.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .text_size(px(12.))
                        .text_color(rgba_of(if on { t.text } else { t.text_2 }))
                        .cursor_pointer()
                        .hover(move |st| st.bg(hover))
                        .focus_visible(move |st| st.border_color(focus))
                        .child(shrink_text(SharedString::from(threshold_label(v))))
                        .children(on.then(|| icon("check", 12., t.text)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.voice_ui.threshold_open = false;
                            this.review_set_threshold(v, cx)
                        })),
                );
            }
            gpui::deferred(div().absolute().top(px(32.)).right_0().child(menu))
                .with_priority(10)
                .into_any_element()
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgba_of(t.mist))
                    .child(tr!("Pauses longer than")),
            )
            .child(div().relative().child(field).children(list))
            .into_any_element()
    }

    /// The chevron "Previous pause".
    pub(super) fn review_previous(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = &mut self.voice_ui.review {
            if r.previous() {
                self.voice_ui.hear_stop = None;
                self.review_show_current(cx);
            }
        }
    }
}

fn tr_ctx_undo() -> String {
    cm_i18n::tr_ctx!("button", "Undo")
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
            p(78_000, 79_800),
            p(100_000, 101_600),
            p(130_000, 132_100),
            p(200_000, 203_200),
            p(300_000, 301_300),
        ]
    }

    /// AU-4, the design's "Pause 1 of 5 / 1.8 s at 1:18 / Hear it, Keep, Cut, Cut all 5".
    #[test]
    fn the_bar_names_the_pause_and_what_cut_all_does() {
        let r = Review::open(&five(), 1.0, t(370_800));
        let BarText::Reviewing(rt) = bar_text(&r, t(370_800)) else {
            panic!("reviewing")
        };
        assert_eq!(rt.title, "Pause 1 of 5");
        assert_eq!(rt.detail, "1.8 s at 1:18");
        assert_eq!(rt.cut_all, "Cut all 5");
    }

    /// The count of "Cut all" and "of N" follow the threshold.
    #[test]
    fn the_counts_follow_the_threshold() {
        let mut r = Review::open(&five(), 1.0, t(370_800));
        r.set_threshold(2.0);
        let BarText::Reviewing(rt) = bar_text(&r, t(370_800)) else {
            panic!("reviewing")
        };
        assert_eq!(rt.title, "Pause 1 of 2");
        assert_eq!(rt.cut_all, "Cut all 2");
        r.set_threshold(3.0);
        let BarText::Reviewing(rt) = bar_text(&r, t(370_800)) else {
            panic!("reviewing")
        };
        assert_eq!(rt.title, "Pause 1 of 1");
        assert_eq!(rt.detail, "3.2 s at 3:20");
    }

    #[test]
    fn a_threshold_that_lets_nothing_through_says_so() {
        let r = Review::open(&[p(1_000, 2_200)], 3.0, t(60_000));
        assert_eq!(
            bar_text(&r, t(60_000)),
            BarText::Empty("No pauses longer than 3 s".to_owned())
        );
    }

    /// AU-4, the design's "After the review": "4 pauses cut, 1 kept · 7.3 s shorter" and the
    /// lengths "6:10.8 → 6:03.5", with the note about the crossfade.
    #[test]
    fn after_the_review_the_bar_counts_and_gives_the_new_length() {
        let mut r = Review::open(&five(), 1.0, t(370_800));
        r.keep();
        r.cut_all();
        let BarText::Done(d) = bar_text(&r, t(363_500)) else {
            panic!("done")
        };
        assert_eq!(d.heading, "After the review");
        assert_eq!(d.counts, "4 pauses cut, 1 kept \u{00B7} 7.3 s shorter");
        assert_eq!(d.lengths, "6:10.8 \u{2192} 6:03.5");
        assert_eq!(
            d.note,
            "Cuts are joined with a short crossfade; the transcript times move with them."
        );
        // One pause: the singular.
        let mut one = Review::open(&[p(1_000, 3_000)], 1.0, t(60_000));
        one.cut_one();
        let BarText::Done(d) = bar_text(&one, t(58_000)) else {
            panic!("done")
        };
        assert!(d.counts.starts_with("1 pause cut, 0 kept"), "{}", d.counts);
    }

    #[test]
    fn a_cut_is_a_cut_segments_of_the_pause_and_cut_all_is_one_call() {
        let one = crate::ai::suggest::cut_request("rec_1", &[suggestion_of(p(78_000, 79_800))])
            .expect("a request");
        assert_eq!(one.method, "cut_segments");
        assert_eq!(one.params["ranges"].as_array().map(Vec::len), Some(1));
        let all: Vec<CutSuggestion> = five().into_iter().map(suggestion_of).collect();
        let req = crate::ai::suggest::cut_request("rec_1", &all).expect("a request");
        assert_eq!(req.method, "cut_segments");
        assert_eq!(req.params["ranges"].as_array().map(Vec::len), Some(5));
    }
}
