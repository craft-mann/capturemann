//! The audio editor's panel, menus and transcript tools (AU-6 to AU-8, board A1 and A2, 0.3.8):
//! the Speakers and Minutes tabs of the 330 px panel with the speaker cards and the markers, the
//! Save as and "more" drop-down menus, the speed menu of the player row, the small editor over a
//! misheard word, find and replace, moving from word to word with the keyboard, and the Suggest
//! title button. What each of them says and decides is in `crate::recedit::transcript_tools`
//! (unit tested); this file draws it and sends the daemon calls (`fix_transcript_words`,
//! `replace_in_transcript`, `suggest_title`, all as the user, so undo, the CLI and agents see the
//! same thing). Not seen by eye yet (`tests/manual/VOC-2.md`).

use cm_core::MediaTime;
use cm_i18n::{tr, tr_ctx};
use gpui::{
    deferred, div, prelude::*, px, AnyElement, Context, FontWeight, KeyDownEvent, Role,
    SharedString, Stateful, Window,
};

use super::audio_view::{avatar, MisheardOpen};
use super::tabs::Inspector;
use super::{Load, RecordingEditor, Session};
use crate::ai::client::CaptionFormat;
use crate::recedit::transcript_tools::{self as tools, TitleSuggest, WordPos};
use crate::recedit::voice::{clock, speaker_colour, Row};
use crate::recedit::voice_panels as rules;
use crate::recedit::word_cut::{self as wc, WordSel};
use crate::theme::{type_scale, Color, Theme};
use crate::ui::components::{
    button_with_icon, ellipsis_text, icon, icon_button, label_fill, shrink_text, switch, ButtonKind,
};
use crate::ui::paint::{rgba_of, TextExt};
use crate::ui::settings::widgets::{segment, segmented, small_button_with_icon};
use crate::ui::text_field::CaretAt;

/// The width of the panel at the right of the transcript (board A1), padding included.
pub(super) const SIDE_W: f32 = 330.;
/// The tabs of the panel, in the order of the board: Speakers, Minutes and Ask (0.4.1, a Preview).
pub(super) const SIDE_TABS: [Inspector; 3] =
    [Inspector::Speakers, Inspector::Report, Inspector::Ask];

/// What a tab of the panel is called (the report tab is "Minutes" here).
pub(super) fn side_tab_label(tab: Inspector) -> String {
    match tab {
        Inspector::Report => tr_ctx!("audio panel tab", "Minutes"),
        Inspector::Ask => tr_ctx!("audio panel tab", "Ask"),
        _ => tr_ctx!("audio panel tab", "Speakers"),
    }
}

fn side_tab_icon(tab: Inspector) -> &'static str {
    match tab {
        Inspector::Report => "file-text",
        Inspector::Ask => "message-square",
        _ => "users",
    }
}

/// The text of the three menu entries of the Save as menu, in the order shown.
pub(super) const SAVE_FORMATS: [CaptionFormat; 3] =
    [CaptionFormat::Txt, CaptionFormat::Srt, CaptionFormat::Vtt];

/// A drop-down panel (board A2 look): 232 px, 6 px padding, 12 px radius, shadow.
fn menu_panel(t: &Theme, id: &'static str, aria: String, w: f32) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .occlude()
        .role(Role::Menu)
        .aria_label(SharedString::from(aria))
        .w(px(w))
        .p(px(6.))
        .flex()
        .flex_col()
        .gap(px(1.))
        .rounded(px(12.))
        .border_1()
        .border_color(rgba_of(t.line))
        .bg(rgba_of(t.surface_2))
        .shadow_lg()
        .text_size(px(13.))
        .text_color(rgba_of(t.text_2))
}

/// One row of a drop-down: 34 px, a glyph, the label and an optional hint at the right.
fn menu_row(
    t: &Theme,
    id: impl Into<gpui::ElementId>,
    glyph: Option<&'static str>,
    label: String,
    hint: Option<String>,
    enabled: bool,
) -> Stateful<gpui::Div> {
    let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
    div()
        .id(id)
        .role(Role::MenuItem)
        .aria_label(SharedString::from(label.clone()))
        .focusable()
        .tab_stop(true)
        .h(px(34.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(gpui::transparent_black())
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(move |s| s.bg(hover))
                .focus_visible(move |s| s.border_color(focus))
        })
        .when(!enabled, |d| d.opacity(0.45).cursor_default())
        .children(glyph.map(|g| icon(g, 14., t.mist)))
        .child(label_fill(SharedString::from(label)))
        .children(hint.map(|h| {
            div()
                .mono()
                .text_size(px(11.))
                .text_color(rgba_of(t.faint))
                .child(SharedString::from(h))
        }))
}

/// A hairline between groups of menu rows.
fn menu_rule(t: &Theme) -> gpui::Div {
    div()
        .h(px(1.))
        .mx(px(4.))
        .my(px(4.))
        .bg(rgba_of(t.row_divider()))
}

/// Floats `menu` under its trigger (the trigger's wrapper is `relative`), drawn over everything.
fn float_below(menu: Stateful<gpui::Div>, top: f32, right: bool) -> AnyElement {
    deferred(
        div()
            .absolute()
            .top(px(top))
            .when(right, |d| d.right_0())
            .when(!right, |d| d.left_0())
            .child(menu),
    )
    .with_priority(10)
    .into_any_element()
}

/// Floats `menu` above its trigger (the player row is at the bottom of the page).
fn float_above(menu: Stateful<gpui::Div>, bottom: f32, right: bool) -> AnyElement {
    deferred(
        div()
            .absolute()
            .bottom(px(bottom))
            .when(right, |d| d.right_0())
            .when(!right, |d| d.left_0())
            .child(menu),
    )
    .with_priority(10)
    .into_any_element()
}

impl RecordingEditor {
    /// The loaded session, read only.
    fn loaded(&self) -> Option<&Session> {
        match &self.load {
            Load::Ready(s) => Some(s),
            _ => None,
        }
    }

    // ---- the panel ------------------------------------------------------------------------

    /// The panel at the right of the transcript (board A1): the Speakers and Minutes tabs on
    /// top, one flat surface under them.
    pub(super) fn audio_side_panel(
        &self,
        t: &Theme,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab = match self.tab {
            Inspector::Report => Inspector::Report,
            Inspector::Ask => Inspector::Ask,
            _ => Inspector::Speakers,
        };
        let tabs = div()
            .id("re-side-tabs")
            .role(Role::TabList)
            .aria_label(SharedString::from(tr!("Panel")))
            .flex_none()
            .flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgba_of(t.border))
            .children(SIDE_TABS.iter().map(|&which| {
                let on = which == tab;
                let label = side_tab_label(which);
                let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
                div()
                    .id(which.id())
                    .role(Role::Tab)
                    .aria_label(SharedString::from(label.clone()))
                    .aria_selected(on)
                    .focusable()
                    .tab_stop(true)
                    .h(px(32.))
                    .px(px(11.))
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(7.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .text_size(px(13.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(rgba_of(t.raised)).text_color(rgba_of(t.text)))
                    .when(!on, |d| {
                        d.text_color(rgba_of(t.text_3))
                            .hover(move |st| st.bg(hover))
                    })
                    .focus_visible(move |st| st.border_color(focus))
                    .child(icon(
                        side_tab_icon(which),
                        14.,
                        if on { t.text } else { t.text_3 },
                    ))
                    .child(shrink_text(SharedString::from(label)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tab = which;
                        cx.notify();
                    }))
            }));
        let body = super::tabs::flat_panels(|| match tab {
            Inspector::Report => self.report_panel(t, s, cx),
            Inspector::Ask => self.ask_panel(t, cx),
            _ => self.speakers_panel(t, s, cx),
        });
        div()
            .id("re-side")
            .flex_none()
            .w(px(SIDE_W))
            .h_full()
            .min_h(px(0.))
            .px(px(14.))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .border_l_1()
            .border_color(rgba_of(t.row_divider()))
            .child(tabs)
            .child(body)
            .into_any_element()
    }

    // ---- speakers and markers (the Speakers tab) ------------------------------------------

    /// Board A1: a card per speaker (avatar in their colour, name, time and share, a 4 px bar and
    /// "Name this speaker" while the name is generic), with Play a sample, Rename and Merge kept
    /// as small buttons.
    pub(super) fn speaker_cards(
        &self,
        t: &Theme,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shares = rules::talk_shares(&s.voice.speakers, &s.voice.segments);
        let cards = s
            .voice
            .speakers
            .iter()
            .enumerate()
            .map(|(ix, sp)| {
                let share = shares.get(ix).map_or(0.0, |(_, f)| *f);
                self.speaker_card(t, s, sp, ix, share, cx)
            })
            .collect::<Vec<_>>();
        div()
            .id("re-speakers")
            .role(Role::List)
            .aria_label(SharedString::from(tr!("Speakers")))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(cards)
            .into_any_element()
    }

    fn speaker_card(
        &self,
        t: &Theme,
        s: &Session,
        sp: &cm_ai::speakers::Speaker,
        ix: usize,
        share: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use super::speakers_tab::row_icon;
        let id = sp.id;
        let colour: Color = s.voice.colour_of(id);
        let generic = sp.name.starts_with("Speaker ");
        let renaming = self.vp.renaming == Some(id) && self.voice_ui.naming.is_none();
        let name_el: gpui::AnyElement = if renaming {
            div()
                .flex_1()
                .min_w(px(0.))
                .child(self.vp.rename.clone())
                .into_any_element()
        } else {
            // The name is cut with an ellipsis in the 330 px panel: the tooltip holds the whole
            // name (0.3.9, AU carry-over 1.2). The outer element owns the hover.
            div()
                .id(SharedString::from(format!("re-speaker-name-{id}")))
                .flex_1()
                .min_w(px(0.))
                .tooltip(crate::ui::tooltip::tip(sp.name.clone(), Vec::new()))
                .child(
                    ellipsis_text(SharedString::from(sp.name.clone()))
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .into_any_element()
        };
        let can_play = s.voice.segments.iter().any(|g| g.speaker == id);
        let play = row_icon(
            t,
            SharedString::from(format!("re-speaker-play-{id}")),
            "play",
            tr!("Play a sample of {name}", name = sp.name.clone()),
        );
        let play = if can_play {
            play.on_click(cx.listener(move |this, _, _, cx| this.speaker_play_sample(id, cx)))
                .into_any_element()
        } else {
            play.opacity(0.4).cursor_default().into_any_element()
        };
        let rename = row_icon(
            t,
            SharedString::from(format!("re-speaker-rename-{id}")),
            "pencil",
            tr!("Rename {name}", name = sp.name.clone()),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.speaker_start_rename(id, cx);
            let focus = this.vp.rename.read(cx).focus.clone();
            window.focus(&focus, cx);
        }));
        let merge = row_icon(
            t,
            SharedString::from(format!("re-speaker-merge-{id}")),
            "merge",
            tr!("Merge {name} into another speaker", name = sp.name.clone()),
        );
        let merge_open = matches!(self.vp.merging, Some((f, _)) if f == id);
        let merge = if s.voice.speakers.len() > 1 {
            merge
                .when(merge_open, |d| {
                    d.bg(rgba_of(t.raised)).border_color(rgba_of(t.text_3))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.vp.renaming = None;
                    this.vp.merging = match this.vp.merging {
                        Some((f, _)) if f == id => None,
                        _ => Some((id, None)),
                    };
                    cx.notify();
                }))
                .into_any_element()
        } else {
            merge.opacity(0.4).cursor_default().into_any_element()
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(9.))
            .child(avatar(t, &sp.name, colour, 22.))
            .child(
                // The name on one line, the time and share under it: the row is only as wide as
                // the 330 px panel, and beside the three icons a name had room for a few letters.
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(div().flex().text_color(rgba_of(colour)).child(name_el))
                    .child(
                        div()
                            .mono()
                            .tnum()
                            .text_size(px(11.5))
                            .text_color(rgba_of(t.mist))
                            .child(SharedString::from(rules::share_label(
                                rules::talk_time(&s.voice.segments, id),
                                share,
                            ))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(0.))
                    .child(play)
                    .child(rename)
                    .child(merge),
            );
        let bar = div().h(px(4.)).rounded(px(2.)).bg(rgba_of(t.raised)).child(
            div()
                .h_full()
                .w(gpui::relative(share.clamp(0.0, 1.0)))
                .rounded(px(2.))
                .bg(rgba_of(colour)),
        );
        let (hover, focus) = (rgba_of(t.text), rgba_of(t.text));
        let name_link = (generic && !renaming).then(|| {
            div()
                .id(SharedString::from(format!("re-card-name-{id}")))
                .role(Role::Button)
                .aria_label(SharedString::from(tr!("Name this speaker")))
                .focusable()
                .tab_stop(true)
                .self_start()
                .text_size(px(12.))
                .text_color(rgba_of(speaker_colour(0)))
                .cursor_pointer()
                .hover(move |st| st.text_color(hover))
                .focus_visible(move |st| st.text_color(focus))
                .child(SharedString::from(tr!("Name this speaker")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.speaker_start_rename(id, cx);
                    let f = this.vp.rename.read(cx).focus.clone();
                    window.focus(&f, cx);
                }))
        });
        let error = renaming.then_some(self.vp.rename_error).flatten().map(|e| {
            div()
                .text_size(px(type_scale::CAPTION))
                .text_color(rgba_of(t.warning))
                .child(match e {
                    rules::NameError::Empty => tr!("Type a name."),
                    rules::NameError::TooLong => tr!("Use 60 characters or fewer."),
                    rules::NameError::Taken => tr!("Another speaker already has that name."),
                })
        });
        let merging = match self.vp.merging {
            Some((from, into)) if from == id => Some(self.merge_row(t, s, from, into, cx)),
            _ => None,
        };
        let _ = ix;
        div()
            .id(SharedString::from(format!("re-speaker-{id}")))
            .role(Role::ListItem)
            .px(px(12.))
            .py(px(10.))
            .flex()
            .flex_col()
            .gap(px(7.))
            .rounded(px(10.))
            .bg(rgba_of(t.ground))
            .child(head)
            .child(bar)
            .children(name_link)
            .children(error)
            .children(merging)
            .into_any_element()
    }

    /// The markers under the speakers: a bookmark, the label and the time; a click jumps there.
    pub(super) fn markers_list(
        &self,
        t: &Theme,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let out = s.model.output_map();
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .mt(px(6.))
            .child(
                div()
                    .mono()
                    .text_size(px(11.))
                    .text_color(rgba_of(t.faint))
                    .child(SharedString::from(tr_ctx!("audio panel", "MARKERS"))),
            )
            .child(
                div()
                    .mono()
                    .text_size(px(11.))
                    .text_color(rgba_of(t.faint))
                    .child(SharedString::from(tr_ctx!("audio panel", "M to add"))),
            );
        let rows: Vec<AnyElement> = s
            .voice
            .markers
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let at = m.at;
                let shown = clock(out.of(at));
                let label = if m.label.is_empty() {
                    tr_ctx!("marker", "Marker")
                } else {
                    m.label.clone()
                };
                let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
                div()
                    .id(SharedString::from(format!("re-marker-{i}")))
                    .role(Role::Button)
                    .aria_label(SharedString::from(tr!(
                        "Marker {label} at {time}",
                        label = label.clone(),
                        time = shown.clone()
                    )))
                    .focusable()
                    .tab_stop(true)
                    .h(px(30.))
                    .px(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .text_size(px(12.5))
                    .text_color(rgba_of(t.text_2))
                    .cursor_pointer()
                    .hover(move |st| st.bg(hover))
                    .focus_visible(move |st| st.border_color(focus))
                    .child(icon("bookmark", 13., t.mist))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .child(SharedString::from(label)),
                    )
                    .child(
                        div()
                            .mono()
                            .tnum()
                            .text_size(px(11.))
                            .text_color(rgba_of(t.faint))
                            .child(SharedString::from(shown)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.voice_seek(at, cx)))
                    .into_any_element()
            })
            .collect();
        let empty = rows.is_empty().then(|| {
            div()
                .py(px(6.))
                .text_size(px(12.))
                .text_color(rgba_of(t.mist))
                .child(SharedString::from(tr!(
                    "No markers yet. Press M to add one at the playhead."
                )))
        });
        div()
            .id("re-markers")
            .role(Role::List)
            .aria_label(SharedString::from(tr_ctx!("audio panel", "Markers")))
            .flex()
            .flex_col()
            .child(head)
            .children(rows)
            .children(empty)
            .into_any_element()
    }

    // ---- the menus of the transcript's toolbar --------------------------------------------

    /// The Save as drop-down: TXT, SRT and VTT of the language shown, and the audio file.
    pub(super) fn save_as_menu(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let mut menu = menu_panel(t, "re-save-menu", tr!("Save the transcript as"), 232.)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.voice_ui.note_closed("save");
                this.menu_close(cx)
            }));
        for fmt in SAVE_FORMATS {
            let id = format!("re-tr-{}", fmt.label().to_lowercase());
            menu = menu.child(
                menu_row(
                    t,
                    SharedString::from(id),
                    Some("download"),
                    fmt.label().to_owned(),
                    Some(format!(".{}", fmt.label().to_lowercase())),
                    true,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.voice_ui.menu = None;
                    this.voice_export(fmt, cx)
                })),
            );
        }
        menu = menu.child(menu_rule(t)).child(
            menu_row(
                t,
                "re-tr-audio",
                Some("file-headphone"),
                tr!("Audio file\u{2026}"),
                None,
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.voice_ui.menu = None;
                this.open_export_sheet(cx);
            })),
        );
        float_below(menu, 36., true)
    }

    /// The more drop-down: Re-generate (asks first) and the Speaker names switch.
    pub(super) fn more_menu(
        &self,
        t: &Theme,
        s: &Session,
        running: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let has_speakers = !s.voice.speakers.is_empty();
        let names_on = self.voice_ui.speaker_names && has_speakers;
        let id = self.id.clone().unwrap_or_default();
        let app = self.app.clone();
        let regen = menu_row(
            t,
            "re-tr-regen",
            Some("refresh-cw"),
            tr!("Re-generate\u{2026}"),
            None,
            !running,
        );
        let regen = if running {
            regen
        } else {
            regen.on_click(cx.listener(move |this, _, _, cx| {
                this.voice_ui.menu = None;
                let (app, cap) = (app.clone(), id.clone());
                cx.defer(move |cx| crate::ui::ai::open_regen(&app, &cap, cx));
                cx.notify();
            }))
        };
        let names = div()
            .h(px(34.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .text_color(rgba_of(if has_speakers { t.text_2 } else { t.faint }))
            .child(icon("users", 14., t.mist))
            .child(label_fill(tr!("Speaker names in SRT")))
            .child(
                switch(
                    t,
                    "re-tr-names",
                    tr!("Put the speakers\u{2019} names in the SRT file"),
                    names_on,
                    has_speakers,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.voice_ui.speaker_names = !this.voice_ui.speaker_names;
                    cx.notify();
                })),
            );
        let menu = menu_panel(t, "re-more-menu", tr!("More transcript actions"), 300.)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.voice_ui.note_closed("more");
                this.menu_close(cx)
            }))
            .child(regen)
            .child(menu_rule(t))
            .child(names);
        float_below(menu, 36., true)
    }

    pub(super) fn menu_close(&mut self, cx: &mut Context<Self>) {
        if self.voice_ui.menu.take().is_some() {
            cx.notify();
        }
    }

    /// What Re-generate replaces and what it keeps, drawn above the panel it opens.
    pub(super) fn regen_notice(&self, t: &Theme) -> AnyElement {
        div()
            .id("re-regen-notice")
            .role(Role::Status)
            .px(px(24.))
            .pt(px(10.))
            .flex()
            .items_start()
            .gap(px(8.))
            .text_size(px(type_scale::CAPTION))
            .text_color(rgba_of(t.text_3))
            .child(div().pt(px(1.)).child(icon("info", 14., t.mist)))
            .child(label_fill(SharedString::from(tr!(
                "Replaced: the words and their times. Kept: the speaker names, and your fixes wherever the same words are heard again."
            ))))
            .into_any_element()
    }

    // ---- the speed menu of the player row -------------------------------------------------

    /// The Speed button of the player row and its menu above it (the old Speed tab).
    pub(super) fn speed_control(
        &self,
        t: &Theme,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let m = &s.model;
        let chosen = m.selected_speed();
        let label = chosen.map_or_else(
            || tr_ctx!("player", "Speed"),
            |(f, _)| crate::recedit::geom::speed_label(f),
        );
        let open = self.voice_ui.speed_open;
        let btn = small_button_with_icon(t, "re-speed", &label, Some("gauge"))
            .aria_label(SharedString::from(tr!("Playback speed of the selection")))
            .when(open, |d| d.bg(rgba_of(t.raised)))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.voice_ui.just_closed("speed") {
                    return;
                }
                this.voice_ui.speed_open = !this.voice_ui.speed_open;
                cx.notify();
            }));
        let menu = open.then(|| float_above(self.speed_menu(t, s, cx), 40., false));
        div()
            .relative()
            .flex_none()
            .child(btn)
            .children(menu)
            .into_any_element()
    }

    fn speed_menu(&self, t: &Theme, s: &Session, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        use crate::recedit::inspector::{audio_note, keep_audio_applies, SPEEDS};
        let m = &s.model;
        let chosen = m.selected_speed();
        let has_target = matches!(
            m.selection,
            crate::recedit::Selection::Segment(_) | crate::recedit::Selection::Range(_)
        );
        let mut row = segmented(t, "re-speeds", &tr!("Playback speed"));
        for f in SPEEDS {
            let active = chosen.is_some_and(|(c, _)| (c - f).abs() < 1e-9);
            let keep = chosen.is_some_and(|(_, k)| k);
            let seg = segment(
                t,
                SharedString::from(format!("re-speed-{f}")),
                &crate::recedit::geom::speed_label(f),
                active,
            )
            .px(px(8.))
            .min_w(px(40.));
            row = row.child(if has_target {
                seg.on_click(cx.listener(move |this, _, _, cx| this.do_speed(f, keep, cx)))
                    .into_any_element()
            } else {
                seg.opacity(0.45).cursor_default().into_any_element()
            });
        }
        let note: String = match chosen {
            Some((f, k)) => audio_note(f, k),
            None if has_target => tr!("Pick a speed for the selected range."),
            None => tr!("Select a segment on the timeline to change its speed."),
        };
        let keep_row = chosen
            .filter(|(f, _)| keep_audio_applies(*f))
            .map(|(f, k)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(label_fill(tr!("Keep audio")))
                    .child(
                        switch(t, "re-keep-audio", tr!("Keep audio"), k, true)
                            .on_click(cx.listener(move |this, _, _, cx| this.do_speed(f, !k, cx))),
                    )
            });
        div()
            .id("re-speed-menu")
            .occlude()
            .role(Role::Group)
            .aria_label(SharedString::from(tr!("Playback speed")))
            .w(px(300.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.surface_2))
            .shadow_lg()
            .text_size(px(13.))
            .text_color(rgba_of(t.text_2))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.voice_ui.speed_open {
                    this.voice_ui.note_closed("speed");
                    this.voice_ui.speed_open = false;
                    cx.notify();
                }
            }))
            .child(row)
            .children(keep_row)
            .child(
                div()
                    .text_size(px(type_scale::CAPTION))
                    .text_color(rgba_of(t.mist))
                    .child(SharedString::from(note)),
            )
    }

    // ---- misheard words -------------------------------------------------------------------

    /// The turn and the text of list row `row`, with the caption lines (cached reads).
    fn turn_of_row(
        &self,
        s: &Session,
        row: usize,
    ) -> Option<(
        std::rc::Rc<Vec<cm_ai::caption::CaptionLine>>,
        crate::recedit::transcript_view::TurnText,
    )> {
        let (lines, turns, rows) = self.voice_turns(s);
        let Row::Turn(ti) = rows.get(row).copied()? else {
            return None;
        };
        let texts = self.voice_turn_texts(s, &lines, &turns);
        Some((lines, texts.get(ti)?.clone()))
    }

    /// A click (or Enter) on a word that might be misheard: the small editor opens under it.
    pub(super) fn misheard_open(&mut self, row: usize, span: usize, cx: &mut Context<Self>) {
        let Some(s) = self.loaded() else { return };
        let Some((lines, tt)) = self.turn_of_row(s, row) else {
            return;
        };
        let Some(info) = tools::misheard_of(&tt, span, &lines) else {
            return;
        };
        let word = info.word.clone();
        self.vp
            .fix
            .update(cx, |f, cx| f.load(&word, CaretAt::End, cx));
        self.voice_ui.misheard = Some(MisheardOpen { row, span, info });
        self.voice_ui.word_cursor = Some(WordPos { row, span });
        cx.notify();
    }

    pub(super) fn misheard_close(&mut self, cx: &mut Context<Self>) {
        if self.voice_ui.misheard.take().is_some() {
            cx.notify();
        }
    }

    /// "Play 2:14": the word with a second either side, stopping by itself.
    pub(super) fn misheard_play(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.voice_ui.misheard.as_ref() else {
            return;
        };
        let (from, to) = (m.info.start, m.info.end);
        let pad = MediaTime::from_secs_f64(tools::PLAY_AROUND_S).unwrap_or(MediaTime::ZERO);
        let begin = MediaTime::from_ticks((from.ticks() - pad.ticks()).max(0));
        if let Some(s) = self.session() {
            s.model.seek(begin);
            s.model.playing = true;
            s.pacer.stop();
        }
        self.voice_ui.hear_stop = Some(MediaTime::from_ticks(to.ticks() + pad.ticks()));
        cx.notify();
    }

    /// "Fix this one" (`all` false) or "Fix all N": `fix_transcript_words` as the user.
    pub(super) fn misheard_fix(&mut self, all: bool, cx: &mut Context<Self>) {
        let Some(m) = self.voice_ui.misheard.clone() else {
            return;
        };
        let typed = self.vp.fix.read(cx).text().trim().to_owned();
        if self.voice_ui.editing || !tools::fix_allowed(&m.info.word, &typed) {
            return;
        }
        let (Some(id), Some(client)) = (self.id.clone(), crate::ui::ai::client_of(&self.app, cx))
        else {
            return;
        };
        self.voice_ui.editing = true;
        let at = (!all).then_some(m.info.start);
        let word = m.info.word.clone();
        let app = self.app.clone();
        cx.spawn(async move |this, cx| {
            let res = client
                .fix_transcript_words(&id, &word, &typed, at, None)
                .await;
            this.update(cx, |this, cx| {
                this.voice_ui.editing = false;
                if this.edit_finished(res, &app, cx) {
                    this.voice_ui.misheard = None;
                }
            })
            .ok();
        })
        .detach();
    }

    /// After a fix or a replace: read the lines again, say how many words changed or why not.
    fn edit_finished(
        &mut self,
        res: Result<crate::ai::client::EditCount, crate::ai::client::AiError>,
        app: &gpui::Entity<crate::ui::app::AppModel>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.ai.reload = true;
        self.voice_ui.stale = true;
        self.voice_ui.cache.borrow_mut().take();
        let ok = res.is_ok();
        match res {
            Ok(c) => {
                // One undo step was made: the editor's Undo (and the Cmd/Ctrl+Z key) takes it back.
                if c.replaced > 0 {
                    if let Some(s) = self.session() {
                        s.model.can_undo = true;
                    }
                }
                let msg = tools::replaced_note(c.replaced);
                let app = app.clone();
                cx.defer(move |cx| {
                    crate::ui::app::push_toast(
                        &app,
                        crate::toast::ToastSpec::new(crate::toast::ToastKind::Success, msg),
                        cx,
                    )
                });
            }
            Err(e) => {
                let (msg, app) = (e.message.clone(), app.clone());
                cx.defer(move |cx| {
                    crate::ui::app::push_toast(
                        &app,
                        crate::flows::error_toast_live(
                            || tr!("Couldn\u{2019}t change the transcript"),
                            msg.clone(),
                        ),
                        cx,
                    )
                });
            }
        }
        cx.notify();
        ok
    }

    /// The small editor of board A2: the heading, the word to correct, Play, Fix this one, Fix all
    /// N and what a fix does.
    pub(super) fn misheard_popover(
        &self,
        t: &Theme,
        s: &Session,
        m: &MisheardOpen,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let out = s.model.output_map();
        let time = clock(out.of(m.info.start));
        let tx = tools::misheard_texts(&time, m.info.all);
        let typed = self.vp.fix.read(cx).text().trim().to_owned();
        let allowed = tools::fix_allowed(&m.info.word, &typed) && !self.voice_ui.editing;
        let all_on = tools::offers_fix_all(m.info.all);
        let one = button_with_icon(t, "re-fix-one", tx.fix_one.clone(), kind_of(!all_on), None)
            .h(px(32.));
        let one = if allowed {
            one.on_click(cx.listener(|this, _, _, cx| this.misheard_fix(false, cx)))
                .into_any_element()
        } else {
            one.opacity(0.45).cursor_default().into_any_element()
        };
        let all = all_on.then(|| {
            let b = button_with_icon(
                t,
                "re-fix-all",
                tx.fix_all.clone(),
                ButtonKind::Primary,
                None,
            )
            .h(px(32.));
            if allowed {
                b.on_click(cx.listener(|this, _, _, cx| this.misheard_fix(true, cx)))
                    .into_any_element()
            } else {
                b.opacity(0.45).cursor_default().into_any_element()
            }
        });
        div()
            .id("re-misheard")
            .occlude()
            .role(Role::Group)
            .aria_label(SharedString::from(tx.heading.clone()))
            .mt(px(6.))
            .w(px(300.))
            .max_w_full()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(9.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.surface_2))
            .shadow_lg()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.misheard_close(cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(rgba_of(t.warning))
                    .child(icon("circle-alert", 13., t.warning))
                    .child(label_fill(SharedString::from(tx.heading.clone()))),
            )
            .child(self.vp.fix.clone())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        small_button_with_icon(t, "re-fix-play", &tx.play, Some("play"))
                            .on_click(cx.listener(|this, _, _, cx| this.misheard_play(cx))),
                    )
                    .child(div().flex_1())
                    .child(one)
                    .children(all),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(rgba_of(t.faint))
                    .child(label_fill(SharedString::from(tx.note))),
            )
            .into_any_element()
    }

    // ---- the keyboard in the transcript ---------------------------------------------------

    /// The words of every row of the list that has some, for stepping from word to word.
    fn row_words(&self, s: &Session) -> Vec<tools::RowWords> {
        let (lines, turns, rows) = self.voice_turns(s);
        let texts = self.voice_turn_texts(s, &lines, &turns);
        rows.iter()
            .enumerate()
            .filter_map(|(ri, r)| {
                let Row::Turn(ti) = r else { return None };
                let tt = texts.get(*ti)?;
                (!tt.spans.is_empty()).then(|| tools::RowWords {
                    row: ri,
                    words: tt.spans.len(),
                    misheard: tools::misheard_spans(tt),
                })
            })
            .collect()
    }

    /// Arrows move from word to word while the list has the keyboard; Enter plays from the word
    /// or opens the editor on a misheard one; Cmd/Ctrl+Alt+Down and Up jump to the next and the
    /// previous misheard word. Returns whether the key was used.
    pub(super) fn list_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &ev.keystroke;
        let secondary = match crate::shortcuts::Platform::current() {
            crate::shortcuts::Platform::Mac => k.modifiers.platform,
            _ => k.modifiers.control,
        };
        let plain = !k.modifiers.shift && !k.modifiers.alt && !secondary && !k.modifiers.control;
        let Some(s) = self.loaded() else { return false };
        let rows = self.row_words(s);
        let from = self.voice_ui.word_cursor;
        // AU-9: Shift+arrows select words, Delete or Backspace cuts them, Esc clears.
        let bare_shift =
            k.modifiers.shift && !k.modifiers.alt && !secondary && !k.modifiers.control;
        match k.key.as_str() {
            "right" | "left" if bare_shift => {
                let to = tools::step_word(&rows, from, k.key == "right");
                let Some(to) = to else { return true };
                let anchor = self
                    .voice_ui
                    .word_sel
                    .map_or(from.unwrap_or(to), |w| w.anchor);
                self.voice_ui.word_sel = Some(WordSel { anchor, head: to });
                self.voice_ui.word_cursor = Some(to);
                self.voice_ui.follow_off.set(true);
                self.voice_ui.scroll.scroll_to_item(to.row);
                cx.notify();
                return true;
            }
            "delete" | "backspace" if plain && self.voice_ui.word_sel.is_some() => {
                self.words_cut(cx);
                return true;
            }
            "escape" if plain && self.voice_ui.word_sel.is_some() => {
                self.words_clear(cx);
                return true;
            }
            _ => {}
        }
        let to = match k.key.as_str() {
            "right" if plain => tools::step_word(&rows, from, true),
            "left" if plain => tools::step_word(&rows, from, false),
            "down" if secondary && k.modifiers.alt => tools::step_misheard(&rows, from, true),
            "up" if secondary && k.modifiers.alt => tools::step_misheard(&rows, from, false),
            "enter" if plain => {
                let Some(p) = from else { return false };
                let Some((lines, tt)) = self.turn_of_row(s, p.row) else {
                    return false;
                };
                if tools::misheard_of(&tt, p.span, &lines).is_some() {
                    self.misheard_open(p.row, p.span, cx);
                    let f = self.vp.fix.read(cx).focus.clone();
                    window.focus(&f, cx);
                } else if let Some(sp) = tt.spans.get(p.span) {
                    self.voice_play_from(sp.start, cx);
                }
                return true;
            }
            _ => return false,
        };
        let Some(p) = to else { return true };
        self.voice_ui.word_cursor = Some(p);
        self.voice_ui.follow_off.set(true);
        self.voice_ui.scroll.scroll_to_item(p.row);
        cx.notify();
        true
    }

    // ---- edit by transcript (AU-9) ---------------------------------------------------------

    /// A click on a word with Shift held (or the first Shift+arrow): selects from the word the
    /// cursor was on to this one.
    pub(super) fn word_pick(&mut self, row: usize, span: usize, cx: &mut Context<Self>) {
        let p = WordPos { row, span };
        let anchor = self
            .voice_ui
            .word_sel
            .map(|w| w.anchor)
            .or(self.voice_ui.word_cursor)
            .unwrap_or(p);
        self.voice_ui.word_sel = Some(WordSel { anchor, head: p });
        self.voice_ui.word_cursor = Some(p);
        self.voice_ui.follow_off.set(true);
        cx.notify();
    }

    pub(super) fn words_clear(&mut self, cx: &mut Context<Self>) {
        if self.voice_ui.word_sel.take().is_some() {
            cx.notify();
        }
    }

    /// The selected words with their times, in reading order.
    pub(super) fn picked_words(&self, s: &Session) -> Vec<wc::Timed> {
        let Some(sel) = self.voice_ui.word_sel else {
            return Vec::new();
        };
        let rows = self.row_words(s);
        wc::selected(&rows, &sel)
            .into_iter()
            .filter_map(|p| {
                let (_, tt) = self.turn_of_row(s, p.row)?;
                let sp = tt.spans.get(p.span)?;
                Some(wc::Timed {
                    start: sp.start,
                    end: sp.end,
                })
            })
            .collect()
    }

    /// What the selection comes to (words, seconds, how many are cut already).
    pub(super) fn picked(&self, s: &Session) -> Option<wc::Picked> {
        wc::picked(&self.picked_words(s), &s.model.list.cuts)
    }

    /// "Cut" (or Delete): `cut_transcript_words` over the selected words, one undo step.
    pub(super) fn words_cut(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id.clone() else { return };
        let req = {
            let Some(s) = self.loaded() else { return };
            let Some(p) = self.picked(s).filter(wc::Picked::can_cut) else {
                return;
            };
            wc::cut_request(&id, &p)
        };
        self.voice_ui.word_sel = None;
        self.send(vec![req], cx);
    }

    /// "Restore": brings back the cut words of the selection (`restore_segments`).
    pub(super) fn words_restore(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id.clone() else { return };
        let req = {
            let Some(s) = self.loaded() else { return };
            let Some(p) = self.picked(s).filter(wc::Picked::can_restore) else {
                return;
            };
            wc::restore_request(&id, &p)
        };
        self.voice_ui.word_sel = None;
        self.send(vec![req], cx);
    }

    /// What a screen reader says for the word the keyboard is on.
    pub(super) fn word_cursor_aria(&self, s: &Session) -> Option<String> {
        let p = self.voice_ui.word_cursor?;
        let (lines, tt) = self.turn_of_row(s, p.row)?;
        let sp = tt.spans.get(p.span)?;
        let word = tt.text.get(sp.range.clone())?;
        let time = clock(s.model.output_map().of(sp.start));
        let _ = lines;
        Some(tools::word_aria(
            tools::core_word(word),
            tools::is_misheard(sp.confidence),
            &time,
        ))
    }

    // ---- find and replace -----------------------------------------------------------------

    /// Cmd/Ctrl+F, or the search button.
    pub(super) fn find_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.voice_ui.find.open = true;
        let f = self.vp.find.read(cx).focus.clone();
        window.focus(&f, cx);
        self.find_changed(cx);
    }

    pub(super) fn find_close(&mut self, cx: &mut Context<Self>) {
        if self.voice_ui.find.open {
            self.voice_ui.find.open = false;
            self.voice_ui.find.current = None;
            cx.notify();
        }
    }

    /// The matches now, in reading order.
    pub(super) fn find_hits(&self, s: &Session, cx: &gpui::App) -> Vec<tools::Hit> {
        if !self.voice_ui.find.open {
            return Vec::new();
        }
        let (lines, _, _) = self.voice_turns(s);
        let q = self.vp.find.read(cx).text().to_owned();
        tools::find_hits(
            &lines,
            &q,
            self.voice_ui.find.match_case,
            self.voice_ui.find.whole_word,
        )
    }

    /// The query or an option changed: start on the first match at or after the line in view.
    pub(super) fn find_changed(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.loaded() else { return };
        let hits = self.find_hits(s, cx);
        let from = self
            .voice_ui
            .word_cursor
            .and_then(|p| self.line_of_cursor(s, p))
            .unwrap_or(0);
        self.voice_ui.find.current = tools::first_hit_from(&hits, from);
        self.find_show(&hits);
        cx.notify();
    }

    fn line_of_cursor(&self, s: &Session, p: WordPos) -> Option<usize> {
        let (_, tt) = self.turn_of_row(s, p.row)?;
        tt.line_bases.first().map(|(l, _)| *l)
    }

    /// Previous or next match, wrapping.
    pub(super) fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(s) = self.loaded() else { return };
        let hits = self.find_hits(s, cx);
        self.voice_ui.find.current =
            tools::step_hit(self.voice_ui.find.current, hits.len(), forward);
        self.find_show(&hits);
        cx.notify();
    }

    /// Scrolls the list to the turn of the current match.
    fn find_show(&self, hits: &[tools::Hit]) {
        let (Some(cur), Some(s)) = (self.voice_ui.find.current, self.loaded()) else {
            return;
        };
        let Some(hit) = hits.get(cur) else { return };
        let (lines, turns, rows) = self.voice_turns(s);
        let texts = self.voice_turn_texts(s, &lines, &turns);
        for (ri, r) in rows.iter().enumerate() {
            if let Row::Turn(ti) = r {
                if texts
                    .get(*ti)
                    .is_some_and(|tt| tt.line_bases.iter().any(|(l, _)| *l == hit.line))
                {
                    self.voice_ui.follow_off.set(true);
                    self.voice_ui.scroll.scroll_to_item(ri);
                    return;
                }
            }
        }
    }

    /// "Replace all": `replace_in_transcript` for every match, as the user.
    pub(super) fn find_replace_all(&mut self, cx: &mut Context<Self>) {
        let query = self.vp.find.read(cx).text().to_owned();
        let with = self.vp.replace.read(cx).text().to_owned();
        if self.voice_ui.editing || query.trim().is_empty() {
            return;
        }
        let (Some(id), Some(client)) = (self.id.clone(), crate::ui::ai::client_of(&self.app, cx))
        else {
            return;
        };
        self.voice_ui.editing = true;
        let (mc, ww) = (self.voice_ui.find.match_case, self.voice_ui.find.whole_word);
        let language = self.voice_ui.lang.clone();
        let app = self.app.clone();
        cx.spawn(async move |this, cx| {
            let res = client
                .replace_in_transcript(&id, &query, &with, mc, ww, None, language.as_deref())
                .await;
            this.update(cx, |this, cx| {
                this.voice_ui.editing = false;
                this.voice_ui.find.current = None;
                this.edit_finished(res, &app, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The find and replace bar (board A2): the query with "k of N" and the arrows, then the
    /// replacement with Replace all.
    pub(super) fn audio_find_bar(
        &self,
        t: &Theme,
        hits: &[tools::Hit],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tx = tools::find_texts();
        let query_empty = self.vp.find.read(cx).text().trim().is_empty();
        let count = tools::find_count(self.voice_ui.find.current, hits.len(), query_empty);
        let have = !hits.is_empty();
        let arrow = |id: &'static str,
                     glyph: &'static str,
                     aria: String,
                     fwd: bool,
                     cx: &mut Context<Self>| {
            let b = icon_button(t, id, glyph, aria, false, None);
            if have {
                b.on_click(cx.listener(move |this, _, _, cx| this.find_step(fwd, cx)))
                    .into_any_element()
            } else {
                b.opacity(0.45).cursor_default().into_any_element()
            }
        };
        let toggle = |id: &'static str, label: String, on: bool, cx: &mut Context<Self>| {
            small_button_with_icon(t, id, &label, None)
                .aria_toggled(if on {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .when(on, |d| d.bg(rgba_of(t.raised)).text_color(rgba_of(t.text)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if id == "re-find-case" {
                        this.voice_ui.find.match_case = !this.voice_ui.find.match_case;
                    } else {
                        this.voice_ui.find.whole_word = !this.voice_ui.find.whole_word;
                    }
                    this.find_changed(cx);
                }))
        };
        let replace_ok = have && !query_empty && !self.voice_ui.editing;
        let replace_all = small_button_with_icon(t, "re-replace-all", &tx.replace_all, None)
            .border_color(rgba_of(t.border))
            .text_color(rgba_of(t.text));
        let replace_all = if replace_ok {
            replace_all
                .on_click(cx.listener(|this, _, _, cx| this.find_replace_all(cx)))
                .into_any_element()
        } else {
            replace_all
                .opacity(0.45)
                .cursor_default()
                .into_any_element()
        };
        div()
            .id("re-find")
            .role(Role::Search)
            .aria_label(SharedString::from(tx.title.clone()))
            .mx(px(24.))
            .mb(px(8.))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.surface_2))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("search", 15., t.mist))
                    .child(div().flex_1().min_w(px(0.)).child(self.vp.find.clone()))
                    .child(
                        div()
                            .id("re-find-count")
                            .role(Role::Status)
                            .aria_label(SharedString::from(count.clone()))
                            .flex_none()
                            .mono()
                            .tnum()
                            .text_size(px(11.5))
                            .text_color(rgba_of(t.mist))
                            .child(SharedString::from(count)),
                    )
                    .child(arrow(
                        "re-find-prev",
                        "chevron-left",
                        tx.previous.clone(),
                        false,
                        cx,
                    ))
                    .child(arrow(
                        "re-find-next",
                        "chevron-right",
                        tx.next.clone(),
                        true,
                        cx,
                    ))
                    .child(
                        icon_button(t, "re-find-close", "x", tx.close.clone(), false, None)
                            .on_click(cx.listener(|this, _, _, cx| this.find_close(cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("replace", 15., t.mist))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(120.))
                            .child(self.vp.replace.clone()),
                    )
                    .child(toggle(
                        "re-find-case",
                        tx.case.clone(),
                        self.voice_ui.find.match_case,
                        cx,
                    ))
                    .child(toggle(
                        "re-find-word",
                        tx.whole_word.clone(),
                        self.voice_ui.find.whole_word,
                        cx,
                    ))
                    .child(replace_all),
            )
            .into_any_element()
    }

    // ---- Suggest title --------------------------------------------------------------------

    /// The small button next to the title and, when asked, its popover under it.
    pub(super) fn title_suggest(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let tx = tools::title_texts();
        let (hover, focus) = (rgba_of(t.text), rgba_of(t.text));
        let busy = matches!(self.voice_ui.title, TitleSuggest::Asking);
        let button = div()
            .id("re-suggest-title")
            .role(Role::Button)
            .aria_label(SharedString::from(tx.button_aria.clone()))
            .focusable()
            .tab_stop(true)
            .h(px(24.))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(5.))
            .rounded(px(6.))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_size(px(11.5))
            .text_color(rgba_of(t.mist))
            .cursor_pointer()
            .hover(move |s| s.text_color(hover))
            .focus_visible(move |s| s.border_color(focus))
            .child(icon("sparkles", 12., t.mist))
            .child(shrink_text(SharedString::from(tx.button.clone())))
            .on_click(cx.listener(move |this, _, window, cx| {
                if busy || this.voice_ui.just_closed("title") {
                    return;
                }
                this.title_ask(cx);
                let f = this.vp.suggest.read(cx).focus.clone();
                window.focus(&f, cx);
            }));
        let pop = self
            .voice_ui
            .title
            .open()
            .then(|| float_below(self.title_popover(t, &tx, cx), 28., false));
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(pop)
            .into_any_element()
    }

    fn title_popover(
        &self,
        t: &Theme,
        tx: &tools::TitleTexts,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let current = self.loaded().map(|s| s.title.clone()).unwrap_or_default();
        let typed = self.vp.suggest.read(cx).text().to_owned();
        let mut pop = div()
            .id("re-title-pop")
            .occlude()
            .role(Role::Group)
            .aria_label(SharedString::from(tx.heading.clone()))
            .w(px(340.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(9.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.surface_2))
            .shadow_lg()
            .text_size(px(13.))
            .text_color(rgba_of(t.text_2))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.voice_ui.note_closed("title");
                this.title_close(cx)
            }));
        let head = |glyph: &'static str, text: String, tint: Color| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(12.))
                .text_color(rgba_of(tint))
                .child(icon(glyph, 13., tint))
                .child(label_fill(SharedString::from(text)))
        };
        let cancel = |cx: &mut Context<Self>| {
            small_button_with_icon(t, "re-title-cancel", &tx.cancel, None)
                .on_click(cx.listener(|this, _, _, cx| this.title_close(cx)))
        };
        match &self.voice_ui.title {
            TitleSuggest::Idle => {}
            TitleSuggest::Asking => {
                pop = pop
                    .child(head("loader-circle", tx.asking.clone(), t.text_2))
                    .child(div().flex().justify_end().child(cancel(cx)));
            }
            TitleSuggest::Ready => {
                let allowed = tools::title_allowed(&current, &typed);
                let accept = button_with_icon(
                    t,
                    "re-title-accept",
                    tx.accept.clone(),
                    ButtonKind::Primary,
                    None,
                )
                .h(px(32.));
                let accept = if allowed {
                    accept
                        .on_click(cx.listener(|this, _, _, cx| this.title_accept(cx)))
                        .into_any_element()
                } else {
                    accept.opacity(0.45).cursor_default().into_any_element()
                };
                pop = pop
                    .child(head("sparkles", tx.heading.clone(), t.text_2))
                    .child(self.vp.suggest.clone())
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgba_of(t.faint))
                            .child(label_fill(SharedString::from(tx.note.clone()))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                small_button_with_icon(t, "re-title-again", &tx.again, None)
                                    .on_click(cx.listener(|this, _, _, cx| this.title_ask(cx))),
                            )
                            .child(div().flex_1())
                            .child(cancel(cx))
                            .child(accept),
                    );
            }
            TitleSuggest::NoModel => {
                let app = self.app.clone();
                pop = pop
                    .child(head("circle-alert", tx.no_model_title.clone(), t.warning))
                    .child(
                        div()
                            .text_size(px(type_scale::CAPTION))
                            .text_color(rgba_of(t.mist))
                            .child(label_fill(SharedString::from(tx.no_model_body.clone()))),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(cancel(cx))
                            .child(
                                small_button_with_icon(
                                    t,
                                    "re-title-open-ai",
                                    &tx.open_ai,
                                    Some("sparkles"),
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.voice_ui.title = TitleSuggest::Idle;
                                        let app = app.clone();
                                        cx.defer(move |cx| {
                                            crate::ui::app::set_route(
                                                &app,
                                                crate::ui::app::Route::Ai,
                                                cx,
                                            )
                                        });
                                        cx.notify();
                                    },
                                )),
                            ),
                    );
            }
            TitleSuggest::NoTranscript => {
                pop = pop
                    .child(head("captions", tx.no_transcript.clone(), t.text_2))
                    .child(div().flex().justify_end().child(cancel(cx)));
            }
            TitleSuggest::Failed(msg) => {
                pop = pop
                    .child(head("circle-alert", msg.clone(), t.warning))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(cancel(cx))
                            .child(
                                small_button_with_icon(t, "re-title-retry", &tx.again, None)
                                    .on_click(cx.listener(|this, _, _, cx| this.title_ask(cx))),
                            ),
                    );
            }
        }
        pop
    }

    /// The button was pressed: `suggest_title` as the user. Nothing runs before this.
    pub(super) fn title_ask(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id.clone() else { return };
        if !self.ai.has_transcript {
            self.voice_ui.title = TitleSuggest::NoTranscript;
            cx.notify();
            return;
        }
        let Some(client) = crate::ui::ai::client_of(&self.app, cx) else {
            return;
        };
        self.voice_ui.title = TitleSuggest::Asking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = client.suggest_title(&id).await;
            this.update(cx, |this, cx| {
                // The popover was closed meanwhile: the answer is dropped.
                if this.voice_ui.title != TitleSuggest::Asking {
                    return;
                }
                this.voice_ui.title = match res {
                    Ok(title) => {
                        this.vp
                            .suggest
                            .update(cx, |f, cx| f.load(&title, CaretAt::End, cx));
                        TitleSuggest::Ready
                    }
                    Err(e) if e.is_no_text_model() => TitleSuggest::NoModel,
                    Err(e) if e.code.as_deref() == Some("not_found") => TitleSuggest::NoTranscript,
                    Err(e) => TitleSuggest::Failed(e.message),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn title_close(&mut self, cx: &mut Context<Self>) {
        if self.voice_ui.title.open() {
            self.voice_ui.title = TitleSuggest::Idle;
            cx.notify();
        }
    }

    /// "Use this title": `rename_capture` as the user, with what is in the field.
    pub(super) fn title_accept(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id.clone() else { return };
        let typed = self.vp.suggest.read(cx).text().trim().to_owned();
        let current = self.loaded().map(|s| s.title.clone()).unwrap_or_default();
        if self.voice_ui.title != TitleSuggest::Ready || !tools::title_allowed(&current, &typed) {
            return;
        }
        self.voice_ui.title = TitleSuggest::Idle;
        let (app, me) = (self.app.clone(), cx.entity());
        cx.defer(move |cx| {
            let (app2, title) = (app.clone(), typed.clone());
            crate::ui::app::rename_capture(
                &app,
                &id,
                &typed,
                move |cx, err| match err {
                    None => me.update(cx, |this, cx| {
                        if let Some(s) = this.session() {
                            s.title = title.clone();
                        }
                        cx.notify();
                    }),
                    Some(msg) => crate::ui::app::push_toast(
                        &app2,
                        crate::flows::error_toast_live(
                            || tr!("Couldn\u{2019}t rename the recording"),
                            msg.clone(),
                        ),
                        cx,
                    ),
                },
                cx,
            )
        });
        cx.notify();
    }

    /// Esc closes the menus and popovers of this file, the last opened first. Returns whether
    /// one was open.
    pub(super) fn tools_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.voice_ui.misheard.is_some() {
            self.misheard_close(cx);
        } else if self.voice_ui.menu.is_some() {
            self.menu_close(cx);
        } else if self.voice_ui.speed_open {
            self.voice_ui.speed_open = false;
            cx.notify();
        } else if self.voice_ui.title.open() {
            self.title_close(cx);
        } else if self.voice_ui.find.open {
            self.find_close(cx);
        } else {
            return false;
        }
        true
    }
}

fn kind_of(primary: bool) -> ButtonKind {
    if primary {
        ButtonKind::Primary
    } else {
        ButtonKind::Secondary
    }
}
