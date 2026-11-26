//! The player row of the audio editor (AU-1, AU-5, 0.3.8): one row at the bottom, above the
//! tracks, with play, the clock, the tools, zoom, "Review N pauses" and the shortcuts button, and
//! the list of keys that button (and "?") opens. The rules the texts follow are the functions at
//! the top of the file (unit tested); the drawing is below them.

use cm_i18n::{tr, tr_ctx, trn};
use gpui::{div, prelude::*, px, AnyElement, Context, MouseButton, Role, SharedString};

use super::{RecordingEditor, Session};
use crate::recedit::keys::Cmd;
use crate::recedit::voice::{clock_tenths, SHUTTLE_SECS};
use crate::shortcuts::Platform;
use crate::theme::{scale, type_scale, Theme};
use crate::ui::components::{icon, keycap, label_fill};
use crate::ui::paint::{rgba_of, TextExt};
use crate::ui::settings::widgets::small_button_with_icon;

/// The clock of the player (AU-5: the only place a tenth of a second is shown): where the
/// playhead is and how long the recording is after the cuts, both on the output timeline.
pub fn clock_pair(now: cm_core::MediaTime, length: cm_core::MediaTime) -> (String, String) {
    (clock_tenths(now.min(length)), clock_tenths(length))
}

/// "Review 5 pauses" (the button of the player row).
pub fn review_label(n: usize) -> String {
    trn!("Review {n} pause", "Review {n} pauses", n)
}

/// One line of the list of keys: the keys as written on this system (`⌘Z` or `Ctrl+Z`), and what
/// they do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutRow {
    pub keys: Vec<String>,
    pub what: String,
}

/// The chord on this system: symbols joined on macOS, words joined with `+` elsewhere (the one
/// chord style of the app, as in the launcher and the settings).
pub fn chord(parts: &[&str], platform: Platform) -> String {
    let labels: Vec<String> = parts.iter().map(|p| (*p).to_owned()).collect();
    crate::launcher::commands::shortcut_text(&labels, platform)
}

/// ⌘Z or Ctrl+Z.
pub fn undo_chord(platform: Platform) -> String {
    match platform {
        Platform::Mac => chord(&["\u{2318}", "Z"], platform),
        // i18n-ignore (key names)
        Platform::Windows | Platform::Linux => chord(&["Ctrl", "Z"], platform),
    }
}

/// The keys of the audio editor, behind the keyboard button and "?". Nothing here is also drawn
/// on a toolbar button: those show their key in the tooltip.
pub fn shortcut_rows(platform: Platform) -> Vec<ShortcutRow> {
    let (cmd, shift) = match platform {
        Platform::Mac => ("\u{2318}", "\u{21E7}"),
        // i18n-ignore (key names)
        Platform::Windows | Platform::Linux => ("Ctrl", "Shift"),
    };
    let row = |keys: Vec<String>, what: String| ShortcutRow { keys, what };
    let one = |k: &str, what: String| row(vec![k.to_owned()], what);
    vec![
        // i18n-ignore (key names)
        one("Space", tr_ctx!("editor shortcut", "Play and pause")),
        row(
            vec!["J".into(), "K".into(), "L".into()],
            tr_ctx!(
                "editor shortcut",
                "Back {secs} s, pause, forward {secs} s",
                secs = SHUTTLE_SECS
            ),
        ),
        one("M", tr_ctx!("editor shortcut", "Add a marker")),
        one("I", tr_ctx!("editor shortcut", "Set the In point")),
        one("O", tr_ctx!("editor shortcut", "Set the Out point")),
        one("S", tr_ctx!("editor shortcut", "Split")),
        one("\u{232B}", tr_ctx!("editor shortcut", "Cut the selection")),
        one("R", tr_ctx!("editor shortcut", "Restore a cut")),
        one("N", tr_ctx!("editor shortcut", "Snapping on or off")),
        row(
            vec!["\u{2190}".into(), "\u{2192}".into()],
            tr_ctx!("editor shortcut", "One frame"),
        ),
        row(
            vec![
                chord(&[shift, "\u{2190}"], platform),
                chord(&[shift, "\u{2192}"], platform),
            ],
            tr_ctx!("editor shortcut", "One second"),
        ),
        one(
            &chord(&[cmd, "Z"], platform),
            tr_ctx!("editor shortcut", "Undo"),
        ),
        one(
            &match platform {
                Platform::Mac => chord(&[shift, cmd, "Z"], platform),
                Platform::Windows | Platform::Linux => chord(&[cmd, shift, "Z"], platform),
            },
            tr_ctx!("editor shortcut", "Redo"),
        ),
        one("?", tr_ctx!("editor shortcut", "This list")),
    ]
}

impl RecordingEditor {
    /// The player row with what hangs on it: the review bar above it, the notes and the list of
    /// keys below.
    pub(super) fn audio_player(
        &self,
        t: &Theme,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let m = &s.model;
        let (now, total) = clock_pair(m.output_position(), m.output_duration());
        let play = div()
            .id("re-play")
            .role(Role::Button)
            .aria_label(if m.playing {
                tr_ctx!("button", "Pause")
            } else {
                tr_ctx!("button", "Play")
            })
            .focusable()
            .tab_stop(true)
            .size(px(38.))
            .mr(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(19.))
            .border_1()
            .border_color(rgba_of(t.primary_bg))
            .bg(rgba_of(t.primary_bg))
            .cursor_pointer()
            .hover({
                let h = rgba_of(t.text_2);
                move |st| st.bg(h)
            })
            // The focus ring is the neutral one: red means recording only (AU-5).
            .focus_visible({
                let f = rgba_of(t.text);
                move |st| st.border_color(f)
            })
            .tooltip(crate::ui::tooltip::tip(
                if m.playing {
                    tr_ctx!("button", "Pause")
                } else {
                    tr_ctx!("button", "Play")
                },
                vec!["Space".to_owned()],
            ))
            .child(icon(
                if m.playing { "rec-pause" } else { "rec-play" },
                16.0,
                t.primary_fg,
            ))
            .on_click(cx.listener(|this, _, _, cx| this.run(Cmd::PlayPause, cx)));
        let clock = div()
            .id("re-now-time")
            .role(Role::Timer)
            .aria_label(SharedString::from(tr!(
                "{now} of {total}",
                now = now.clone(),
                total = total.clone()
            )))
            .mono()
            .tnum()
            .mr(px(8.))
            .flex_none()
            .flex()
            .gap(px(6.))
            .text_size(px(17.))
            .child(
                div()
                    .text_color(rgba_of(t.text))
                    .child(SharedString::from(now)),
            )
            .child(div().text_color(rgba_of(t.mist)).child("/"))
            .child(
                div()
                    .text_color(rgba_of(t.mist))
                    .child(SharedString::from(total)),
            );
        let mut tail: Vec<AnyElement> = Vec::new();
        // The old Speed tab: a button with a small menu above it.
        tail.push(self.speed_control(t, s, cx));
        if let Some(n) = self.review_button_count() {
            tail.push(
                small_button_with_icon(t, "re-review-pauses", &review_label(n), Some("scissors"))
                    .ml(px(8.))
                    .on_click(cx.listener(|this, _, _, cx| this.review_open(cx)))
                    .into_any_element(),
            );
        }
        // With the automatic look for pauses switched off the list is made on request.
        if self.ai.cuts.is_none()
            && !self.ai.asking_cuts
            && self.app.read(cx).ai.auto_suggest_cuts_off
        {
            tail.push(
                small_button_with_icon(t, "re-find-pauses", &tr!("Find pauses"), Some("scissors"))
                    .ml(px(8.))
                    .on_click(cx.listener(|this, _, _, cx| this.ai_suggest_cuts(cx)))
                    .into_any_element(),
            );
        }
        tail.push(self.shortcuts_button(t, cx));
        let notes: Vec<String> = [
            s.sound_line(),
            m.note.map(|n| n.to_string()),
            self.ai.suggest_note.as_ref().map(|n| n.text()),
        ]
        .into_iter()
        .flatten()
        .collect();
        div()
            .id("re-player")
            .role(Role::Group)
            .aria_label(tr!("Player"))
            .flex_none()
            .flex()
            .flex_col()
            .children(self.review_bar(t, s, cx))
            .child(self.toolbar_with(
                t,
                s,
                true,
                vec![play.into_any_element(), clock.into_any_element()],
                tail,
                cx,
            ))
            .children((!notes.is_empty()).then(|| {
                div()
                    .px(px(12.))
                    .pb(px(6.))
                    .text_size(px(type_scale::CAPTION))
                    .text_color(rgba_of(t.warning))
                    .children(
                        notes
                            .into_iter()
                            .map(|n| div().child(SharedString::from(n))),
                    )
            }))
            .children(
                self.voice_ui
                    .shortcuts_open
                    .then(|| self.shortcuts_panel(t)),
            )
            .into_any_element()
    }

    /// The keyboard button: opens and closes the list of keys.
    fn shortcuts_button(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let open = self.voice_ui.shortcuts_open;
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        div()
            .id("re-shortcuts")
            .role(Role::Button)
            .aria_label(tr!("Keyboard shortcuts"))
            .aria_toggled(if open {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
            .focusable()
            .tab_stop(true)
            .size(px(super::timeline::TOOL_H))
            .ml(px(2.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(scale::RADIUS_SM))
            .border_1()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .when(open, |d| d.bg(rgba_of(t.raised)))
            .when(!open, |d| d.hover(move |s| s.bg(hover)))
            .focus_visible(move |s| s.border_color(focus))
            .tooltip(crate::ui::tooltip::tip(
                tr!("Keyboard shortcuts"),
                vec!["?".to_owned()],
            ))
            .child(icon("keyboard", 16., if open { t.text } else { t.text_2 }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                this.voice_ui.shortcuts_open = !this.voice_ui.shortcuts_open;
                cx.notify();
            }))
            .into_any_element()
    }

    /// The list of keys (AU-5): one line each, in the chord style of this system.
    fn shortcuts_panel(&self, t: &Theme) -> AnyElement {
        let rows = shortcut_rows(Platform::current());
        div()
            .id("re-shortcuts-list")
            .role(Role::List)
            .aria_label(tr!("Keyboard shortcuts"))
            .mx(px(12.))
            .mb(px(8.))
            .p(px(12.))
            .flex()
            .flex_wrap()
            .gap_x(px(24.))
            .gap_y(px(8.))
            .rounded(px(scale::RADIUS_MD))
            .border_1()
            .border_color(rgba_of(t.border))
            .bg(rgba_of(t.ground))
            .children(rows.into_iter().enumerate().map(|(i, r)| {
                div()
                    .id(SharedString::from(format!("re-shortcut-{i}")))
                    .role(Role::ListItem)
                    .w(px(250.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(4.))
                            .children(r.keys.into_iter().map(|k| keycap(t, k))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(type_scale::CAPTION))
                            .text_color(rgba_of(t.text_2))
                            .child(label_fill(SharedString::from(r.what))),
                    )
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cm_core::MediaTime;

    fn t(ms: i64) -> MediaTime {
        MediaTime::from_millis(ms)
    }

    /// AU-5: the player clock is the one place with a tenth, and it never runs past the length.
    #[test]
    fn the_clock_has_a_tenth_and_never_runs_past_the_length() {
        assert_eq!(
            clock_pair(t(47_600), t(6 * 60_000 + 10_800)),
            ("0:47.6".to_owned(), "6:10.8".to_owned())
        );
        assert_eq!(clock_pair(t(70_000), t(60_000)).0, "1:00.0");
        assert_eq!(clock_pair(t(0), t(3_723_400)).1, "1:02:03.4");
    }

    #[test]
    fn the_review_button_counts() {
        assert_eq!(review_label(1), "Review 1 pause");
        assert_eq!(review_label(5), "Review 5 pauses");
    }

    /// AU-5: one chord style per system; nothing is listed twice; every key does something.
    #[test]
    fn the_list_of_keys_is_in_the_chord_style_of_the_system_and_has_no_repeats() {
        let mac = shortcut_rows(Platform::Mac);
        let win = shortcut_rows(Platform::Windows);
        assert_eq!(mac.len(), win.len());
        let find = |rows: &[ShortcutRow], what: &str| {
            rows.iter().find(|r| r.what == what).unwrap().keys.clone()
        };
        assert_eq!(find(&mac, "Undo"), ["\u{2318}Z"]);
        assert_eq!(find(&win, "Undo"), ["Ctrl+Z"]);
        assert_eq!(find(&mac, "Redo"), ["\u{21E7}\u{2318}Z"]);
        assert_eq!(find(&win, "Redo"), ["Ctrl+Shift+Z"]);
        for rows in [&mac, &win] {
            let mut whats: Vec<&str> = rows.iter().map(|r| r.what.as_str()).collect();
            whats.sort_unstable();
            whats.dedup();
            assert_eq!(whats.len(), rows.len(), "a line twice");
            assert!(rows
                .iter()
                .all(|r| !r.keys.is_empty() && !r.what.is_empty()));
        }
        // The keys the maintainer named keep their meaning and are on the list.
        for key in ["Space", "J", "K", "L", "M", "I", "O", "\u{232B}", "?"] {
            assert!(
                mac.iter().any(|r| r.keys.iter().any(|k| k == key)),
                "{key} is not listed"
            );
        }
    }
}
