//! The Transcript tab of an audio recording (VOC-2, redesign V4): the wide panel with the language
//! switcher (the original and each translation) and "Translate...", the turns with their speaker,
//! time chip and "overlap" chip, the marker dividers between them, the line under the playhead
//! highlighted and kept in view, and the footer with TXT, SRT and VTT and the Speaker names switch.
//! The grouping is in `crate::recedit::voice` (unit tested). Not seen by eye yet
//! (`tests/manual/VOC-2.md`).
//!
//! Reading only: the lines are edited in the Captions tab of a screen recording and by the
//! caption tools; editing them here is a later step (TODO(design): the board draws no edit
//! affordance).

use std::time::Instant;

use cm_i18n::{tr, tr_ctx};
use gpui::{
    div, prelude::*, px, AnyElement, Context, FontWeight, HighlightStyle, InteractiveText,
    KeyDownEvent, Role, SharedString, Stateful, StyledText,
};

use super::audio_view::{avatar, speakers_label, Naming, TranscriptMenu};
use super::tabs::{hint, Inspector};
use super::{RecordingEditor, Session};
use crate::ai::caption_view::follow_target;
use crate::ai::client::CaptionFormat;
use crate::recedit::transcript_tools as tools;
use crate::recedit::transcript_tools::WordPos;
use crate::recedit::transcript_view::{
    self as tv, colour_names, follow_texts, naming_texts, Follow, Shade,
};
use crate::recedit::voice::{
    self, clock, language_name, speaker_colour, translate_choices, turns_of_speaker, Row,
};
use crate::recedit::word_cut as wc;
use crate::theme::{scale, type_scale, Theme};
use crate::ui::components::{
    button_with_icon, ellipsis_text, icon, icon_button, label_fill, ButtonKind,
};
use crate::ui::kit::{callout, Tone};
use crate::ui::paint::{rgba_of, TextExt};
use crate::ui::scroll::fill_scroll;
use crate::ui::settings::widgets::{segment, segment_with_icon, segmented, small_button_with_icon};

/// What `turn_row` needs to know about the row it draws besides the turn.
pub(super) struct TurnCtx<'a> {
    pub row: usize,
    pub live: bool,
    /// Find matches in the paragraph: the range and whether it is the current one.
    pub marks: &'a [(std::ops::Range<usize>, bool)],
    /// The word the keyboard is on in this turn.
    pub cursor: Option<usize>,
    /// AU-9: the words of this turn selected to cut, and the words already cut.
    pub selected: Vec<usize>,
    pub struck: Vec<usize>,
}

impl RecordingEditor {
    pub(super) fn transcript_panel(
        &self,
        t: &Theme,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ai = &self.ai;
        let id = self.id.clone().unwrap_or_default();
        let shell = |body: Vec<AnyElement>| {
            super::tabs::panel(
                t,
                Inspector::Transcript,
                tr!("Whole recording"),
                body,
                Vec::new(),
            )
        };
        if ai.loading && !ai.has_transcript {
            return shell(vec![
                hint(t, "captions", tr!("Loading\u{2026}")).into_any_element()
            ]);
        }
        if !ai.has_transcript {
            // A run is on its way (the automatic one after a recording, or a click): say so, and
            // that nothing needs pressing, instead of the "No transcript yet" of an idle tab.
            let running = self.app.read(cx).transcribe.status_text(&id).is_some();
            let has_partial = self.app.read(cx).transcribe.partial_of(&id).is_some();
            let message = if running && has_partial {
                // The first part exists (AI-1.AC11): "appears here when it's done" is no longer true.
                tr!(
                    "The transcript is being written on {this_computer}. The first part is below \
                     and the rest follows by itself. Speaker labels follow when it is complete.",
                    this_computer = crate::platform_text::this_computer()
                )
            } else if running {
                tr!(
                    "The transcript is being written on {this_computer}. A long recording takes several \
                     minutes. You don\u{2019}t need to press anything: it appears here when it\u{2019}s \
                     done, and speaker labels follow.",
                    this_computer = crate::platform_text::this_computer()
                )
            } else {
                tr!(
                    "No transcript yet. Transcribe the recording to read it here; it runs on \
                     {this_computer}.",
                    this_computer = crate::platform_text::this_computer()
                )
            };
            // The first part of a long run, read-only, grows here while the rest is made.
            crate::ui::ai_view::prime_transcript_info(&self.app, &id, cx);
            let seek = |secs: f64| -> crate::ui::ai_view::ClickFn {
                let at = cm_core::MediaTime::from_secs_f64(secs)
                    .unwrap_or(cm_core::MediaTime::from_ticks(0));
                Box::new(cx.listener(move |this, _, _, cx| this.voice_seek(at, cx)))
            };
            let partial =
                crate::ui::ai_view::partial_transcript(t, &self.app, &id, "re", Some(&seek), cx);
            let mut body = vec![hint(t, "captions", message).into_any_element()];
            body.extend(partial);
            body.push(crate::ui::ai_view::transcribe_row(
                t, &self.app, &id, "re", cx,
            ));
            return shell(body);
        }
        // Re-generate: another model or language can give a better transcript, so the tab offers
        // the details page's panel (model, language, what it replaces). The summary of the stored
        // transcript says whether the user edited the captions.
        crate::ui::ai_view::prime_transcript_info(&self.app, &id, cx);
        let (running, draft, installed, edited) = {
            let m = self.app.read(cx);
            (
                m.transcribe.status_text(&id),
                m.transcribe.regen_of(&id).cloned(),
                m.ai.installed_models()
                    .into_iter()
                    .map(|i| (i.id.clone(), i.label.clone(), i.active))
                    .collect::<Vec<_>>(),
                matches!(
                    m.transcribe.transcripts.state(&id),
                    Some(crate::ai::summary::TranscriptState::Present(i)) if i.edited
                ),
            )
        };
        let regen_panel = draft.filter(|_| running.is_none()).map(|d| {
            div()
                .px(px(20.))
                .py(px(12.))
                .child(crate::ui::recording::transcript_card::regen_panel(
                    t, &self.app, &id, "re-tr", &d, &installed, edited,
                ))
        });
        let ui = &self.voice_ui;
        let (lines, turns, rows) = self.voice_turns(s);
        let sound_rows = self.sound_rows(s, &lines);
        let playhead = s.model.playhead;
        let live_turn = voice::turn_at(&turns, playhead);
        let follow = if ui.follow_off.get() {
            Follow::Off
        } else {
            Follow::On
        };

        // ---- following the playhead (AU-2): until the user scrolls by hand
        if let Some(i) = live_turn.and_then(|ti| rows.iter().position(|r| *r == Row::Turn(ti))) {
            if follow == Follow::On {
                if let Some(r) = follow_target(Some(i), ui.followed.get()) {
                    ui.scroll.scroll_to_item(r);
                    ui.followed.set(Some(r));
                }
            }
        } else {
            ui.followed.set(None);
        }

        // ---- header (design board A1): one row with the title and what it holds ("English . 2
        // speakers . 6:10"), the language group with Translate inside it, the search button, Save
        // as and the more menu; the follow row under it. The two menus drop down from their
        // buttons; the list takes the rest of the height.
        let own_language = self.transcript_language();
        let n_speakers = s.voice.speakers.len();
        let sub = [
            (!own_language.is_empty()).then(|| language_name(&own_language)),
            speakers_label(n_speakers),
            Some(clock(s.model.output_duration())),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{00B7} ");
        let switcher = self.language_switcher(t, s, &own_language, cx);
        let menu = ui.menu;
        let toggle_menu = |which: TranscriptMenu| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                let kind = if which == TranscriptMenu::Save {
                    "save"
                } else {
                    "more"
                };
                // The click that closed the menu from outside must not open it again.
                if this.voice_ui.just_closed(kind) {
                    return;
                }
                this.voice_ui.menu = if this.voice_ui.menu == Some(which) {
                    None
                } else {
                    Some(which)
                };
                cx.notify();
            })
        };
        let search = icon_button(
            t,
            "re-find-open",
            "search",
            tools::find_texts().title,
            ui.find.open,
            Some(match crate::shortcuts::Platform::current() {
                crate::shortcuts::Platform::Mac => vec!["\u{2318}".to_owned(), "F".to_owned()],
                // i18n-ignore (key names)
                _ => vec!["Ctrl".to_owned(), "F".to_owned()],
            }),
        )
        .on_click(cx.listener(|this, _, window, cx| {
            if this.voice_ui.find.open {
                this.find_close(cx);
            } else {
                this.find_open(window, cx);
            }
        }));
        let save_as = small_button_with_icon(t, "re-tr-save", &tr!("Save as"), Some("download"))
            .aria_label(SharedString::from(tr!("Save the transcript as")))
            .when(menu == Some(TranscriptMenu::Save), |d| {
                d.bg(rgba_of(t.raised))
            })
            .child(icon("chevron-down", 13., t.mist))
            .on_click(toggle_menu(TranscriptMenu::Save));
        let more = icon_button(
            t,
            "re-tr-more",
            "ellipsis",
            tr!("More"),
            menu == Some(TranscriptMenu::More),
            None,
        )
        .on_click(toggle_menu(TranscriptMenu::More));
        let save_cell = div()
            .relative()
            .flex_none()
            .child(save_as)
            .children((menu == Some(TranscriptMenu::Save)).then(|| self.save_as_menu(t, cx)));
        let more_cell = div().relative().flex_none().child(more).children(
            (menu == Some(TranscriptMenu::More))
                .then(|| self.more_menu(t, s, running.is_some(), cx)),
        );

        // ---- the rows
        let out = s.model.output_map();
        let texts = self.voice_turn_texts(s, &lines, &turns);
        let hits = self.find_hits(s, cx);
        let any_misheard = texts.iter().any(|tt| !tools::misheard_spans(tt).is_empty());
        let header = div()
            .flex_none()
            .px(px(24.))
            .pt(px(12.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(8.))
                    .gap_y(px(8.))
                    .child(
                        div()
                            .id("re-panel-title-re-tab-transcript")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label(Inspector::Transcript.label())
                            .flex_none()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(Inspector::Transcript.label()),
                    )
                    .child(
                        div()
                            .min_w(px(0.))
                            .text_size(px(12.5))
                            .text_color(rgba_of(t.mist))
                            .child(ellipsis_text(SharedString::from(sub))),
                    )
                    .child(div().flex_1())
                    .child(switcher)
                    .child(search)
                    .child(save_cell)
                    .child(more_cell),
            )
            .children(
                ui.translate_open
                    .then(|| self.translate_chooser(t, s, &own_language, cx)),
            )
            // A new transcript is being written (Re-generate, or an automatic run).
            .children(
                running
                    .clone()
                    .map(|text| hint(t, "loader-circle", text).into_any_element()),
            );
        let follow_row = div()
            .flex_none()
            .px(px(24.))
            .pb(px(6.))
            .child(self.follow_row(t, follow, s.model.playing, any_misheard, cx));
        let find_bar = ui.find.open.then(|| self.audio_find_bar(t, &hits, cx));
        let word_bar = self.picked(s).map(|p| self.word_cut_bar(t, &p, cx));
        let cursor_row = ui.word_cursor.map(|p| p.row);
        let list_rows: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(ri, r)| match r {
                Row::Marker(i) => {
                    let m = &s.voice.markers[*i];
                    marker_row(t, ri, &m.label, m.at)
                }
                Row::Sound(i) => self.sound_row(t, s, ri, &sound_rows[*i], cx),
                Row::Turn(i) => {
                    let turn = &turns[*i];
                    let tt = &texts[*i];
                    let live = live_turn == Some(*i);
                    let marks: Vec<(std::ops::Range<usize>, bool)> = hits
                        .iter()
                        .enumerate()
                        .filter_map(|(hi, h)| {
                            tools::hit_in_turn(tt, &lines, h)
                                .map(|r| (r, ui.find.current == Some(hi)))
                        })
                        .collect();
                    let cursor = (cursor_row == Some(ri)).then(|| ui.word_cursor.map(|p| p.span));
                    let selected: Vec<usize> = ui
                        .word_sel
                        .map(|w| {
                            (0..tt.spans.len())
                                .filter(|&sp| w.has(WordPos { row: ri, span: sp }))
                                .collect()
                        })
                        .unwrap_or_default();
                    let struck: Vec<usize> = tt
                        .spans
                        .iter()
                        .enumerate()
                        .filter(|(_, sp)| {
                            wc::is_cut(
                                &wc::Timed {
                                    start: sp.start,
                                    end: sp.end,
                                },
                                &s.model.list.cuts,
                            )
                        })
                        .map(|(i, _)| i)
                        .collect();
                    self.turn_row(
                        t,
                        s,
                        TurnCtx {
                            row: ri,
                            live,
                            marks: &marks,
                            cursor: cursor.flatten(),
                            selected,
                            struck,
                        },
                        turn,
                        tt,
                        &out,
                        cx,
                    )
                }
            })
            .collect();
        let mut list: Stateful<gpui::Div> = div()
            .id("re-transcript-list")
            .role(Role::List)
            .aria_label(tr!("Transcript"))
            .px(px(14.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .border_1()
            .border_color(gpui::transparent_black())
            .children(list_rows);
        // Per-word keyboard access: Tab reaches the list, the arrows move from word to word,
        // Enter plays from the word or opens the misheard-word editor.
        if let Some(handle) = &ui.list_focus {
            let focus = rgba_of(t.border);
            list = list
                .track_focus(handle)
                .focus_visible(move |st| st.border_color(focus))
                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                    if this.list_key(ev, window, cx) {
                        cx.stop_propagation();
                    }
                }));
            if let Some(d) = self.word_cursor_aria(s) {
                list = list.aria_description(SharedString::from(d));
            }
        }
        let list = if lines.is_empty() {
            list.child(div().p(px(20.)).child(hint(
                t,
                "captions",
                tr!("There are no lines in this language yet."),
            )))
        } else {
            list
        };
        // A wheel or trackpad scroll over the list is the user's: following stops (AU-2).
        let (last_manual, follow_off) = (ui.last_manual.clone(), ui.follow_off.clone());
        let list = fill_scroll(t, &ui.scroll, list, move || {
            last_manual.set(Some(Instant::now()));
            follow_off.set(true);
        });

        div()
            .id("re-panel-re-tab-transcript")
            .role(Role::Group)
            .aria_label(SharedString::from(tr!(
                "{title} panel",
                title = Inspector::Transcript.label()
            )))
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(follow_row)
            .children(find_bar)
            .children(word_bar)
            .children(regen_panel.is_some().then(|| self.regen_notice(t)))
            .children(regen_panel)
            .child(list)
            .into_any_element()
    }

    /// AU-9: the bar over the list while words are selected: how many, Cut, Restore, Clear.
    fn word_cut_bar(&self, t: &Theme, p: &wc::Picked, cx: &mut Context<Self>) -> AnyElement {
        let tx = wc::bar_texts(p);
        let cut = small_button_with_icon(t, "re-words-cut", &tx.cut, Some("scissors"))
            .aria_label(SharedString::from(tr!(
                "Cut the selected words from the audio"
            )))
            .when(!p.can_cut(), |d| d.opacity(0.45))
            .on_click(cx.listener(|this, _, _, cx| this.words_cut(cx)));
        let restore =
            small_button_with_icon(t, "re-words-restore", &tx.restore, Some("archive-restore"))
                .aria_label(SharedString::from(tr!("Bring the cut words back")))
                .on_click(cx.listener(|this, _, _, cx| this.words_restore(cx)));
        let clear = small_button_with_icon(t, "re-words-clear", &tx.clear, None)
            .on_click(cx.listener(|this, _, _, cx| this.words_clear(cx)));
        div()
            .id("re-words-bar")
            .role(Role::Group)
            .aria_label(SharedString::from(tx.summary.clone()))
            .flex_none()
            .mx(px(24.))
            .mb(px(6.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgba_of(t.warning.with_alpha(60)))
            .bg(rgba_of(t.warning.with_alpha(14)))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(px(13.))
                    .child(SharedString::from(tx.summary)),
            )
            .child(cut)
            .children(p.can_restore().then_some(restore))
            .child(clear)
            .into_any_element()
    }

    /// The language the recording was transcribed in (empty when the daemon did not say).
    pub(super) fn transcript_language(&self) -> String {
        self.ai.transcript_language.clone().unwrap_or_default()
    }

    /// "English | Translate..." (board A1): the languages the transcript is in, and Translate as
    /// the last entry of the same group.
    fn language_switcher(
        &self,
        t: &Theme,
        s: &Session,
        own: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = self.voice_ui.lang.clone();
        let chip = |code: Option<String>, name: String| {
            let active = current == code;
            let key = code.clone().unwrap_or_default();
            segment(
                t,
                SharedString::from(format!("re-lang-{key}")),
                &name,
                active,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.voice_ui.lang = code.clone();
                this.voice_ui.followed.set(None);
                cx.notify();
            }))
        };
        let own_name = if own.is_empty() {
            tr_ctx!("language", "Original")
        } else {
            language_name(own)
        };
        let mut group =
            segmented(t, "re-lang", &tr!("Transcript language")).child(chip(None, own_name));
        for (code, _) in &s.voice.translations {
            group = group.child(chip(Some(code.clone()), language_name(code)));
        }
        for code in &self.voice_ui.translating {
            if s.voice.lines_for(code).is_none() {
                group = group.child(
                    div()
                        .px(px(12.))
                        .text_size(px(type_scale::UI))
                        .text_color(rgba_of(t.mist))
                        .child(SharedString::from(tr!(
                            "{language} \u{2026}",
                            language = language_name(code)
                        ))),
                );
            }
        }
        let busy = !self.voice_ui.translating.is_empty();
        let translate = segment_with_icon(
            t,
            "re-translate",
            &tr!("Translate\u{2026}"),
            self.voice_ui.translate_open,
            Some("languages"),
        )
        .when(busy, |d| d.opacity(0.5))
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.voice_ui.translating.is_empty() {
                this.voice_ui.translate_open = !this.voice_ui.translate_open;
                cx.notify();
            }
        }));
        group.child(translate).into_any_element()
    }

    /// The Translate panel (V5): the target language, the engine the daemon will pick (Whisper from
    /// the audio into English, else the text model line by line), the glossary note, then Cancel
    /// and Translate. Without a text model a language other than English cannot be translated
    /// (`translate_captions` would answer `no_text_model`), and into English Whisper needs Large v3
    /// or Medium (`translation_model_missing`); in both cases the panel says so, with a link to the
    /// AI page, and Translate is off instead of failing into a toast.
    fn translate_chooser(
        &self,
        t: &Theme,
        s: &Session,
        own: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices = translate_choices(own, &s.voice);
        let Some(pick) = self
            .vp
            .translate_pick
            .filter(|p| choices.contains(p))
            .or_else(|| choices.first().copied())
        else {
            return div().into_any_element();
        };
        let english = pick == "en";
        let text = self.text_state(cx);
        // Known before the click, so a missing model is drawn here and not met as a toast.
        let whisper = self.app.read(cx).ai.whisper_translate();
        let missing = if english {
            match whisper {
                crate::ai::models::WhisperTranslate::Missing { active, large_mb } => Some((
                    tr!("Large v3 isn\u{2019}t installed"),
                    translation_model_note(active, large_mb),
                )),
                _ => None,
            }
        } else if text == super::report_tab::TextState::Missing {
            Some((
                tr!(
                    "{language} needs a text model",
                    language = language_name(pick)
                ),
                tr!(
                    "Whisper only translates into English. Choose a text model on {this_computer} \
                     on the AI page.",
                    this_computer = crate::platform_text::this_computer()
                ),
            ))
        } else {
            None
        };
        let blocked = missing.is_some();
        let from = if own.is_empty() {
            tr!("Times are kept")
        } else {
            tr!(
                "From {language} \u{00B7} times are kept",
                language = language_name(own)
            )
        };
        let chips = choices.iter().map(|&code| {
            segment(
                t,
                SharedString::from(format!("re-translate-{code}")),
                &language_name(code),
                code == pick,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.vp.translate_pick = Some(code);
                cx.notify();
            }))
        });
        let engine = if english {
            (
                "audio-lines",
                tr!("Whisper, from the audio"),
                tr!(
                    "Fully offline, no text model needed. It uses Large v3 or Medium; Large v3 \
                     Turbo can\u{2019}t translate."
                ),
            )
        } else {
            (
                "languages",
                tr!("Text model, line by line"),
                match &text {
                    super::report_tab::TextState::Ready(model) => tr!(
                        "{model} on {this_computer}. Any language; each line keeps its start and end.",
                        model = model.clone(),
                        this_computer = crate::platform_text::this_computer()
                    ),
                    _ => tr!("Any language; each line keeps its start and end."),
                },
            )
        };
        let engine_card = div()
            .id("re-translate-engine")
            .p(px(12.))
            .flex()
            .items_start()
            .gap(px(10.))
            .rounded(px(scale::RADIUS_MD))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.ground))
            .child(div().pt(px(2.)).child(icon(engine.0, 16., t.text_2)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(type_scale::UI))
                            .font_weight(FontWeight::MEDIUM)
                            .child(engine.1),
                    )
                    .child(
                        div()
                            .text_size(px(type_scale::CAPTION))
                            .text_color(rgba_of(t.mist))
                            .child(engine.2),
                    ),
            );
        let app = self.app.clone();
        let warn = missing.map(|(title, body)| {
            callout(
                t,
                Tone::Brass,
                "triangle-alert",
                title,
                Some(body.into()),
                Some(
                    small_button_with_icon(
                        t,
                        "re-translate-open-ai",
                        &tr!("Open AI page"),
                        Some("sparkles"),
                    )
                    .on_click(move |_, _, cx| {
                        let app = app.clone();
                        cx.defer(move |cx| {
                            crate::ui::app::set_route(&app, crate::ui::app::Route::Ai, cx)
                        });
                    })
                    .into_any_element(),
                ),
            )
        });
        let go = button_with_icon(
            t,
            "re-translate-go",
            tr!("Translate"),
            ButtonKind::Primary,
            Some("languages"),
        );
        let go = if blocked {
            go.opacity(0.45).cursor_default().into_any_element()
        } else {
            go.on_click(cx.listener(move |this, _, _, cx| this.voice_translate(pick, cx)))
                .into_any_element()
        };
        div()
            .id("re-translate-choices")
            .role(Role::Group)
            .aria_label(tr!("Translate transcript"))
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(14.))
            .rounded(px(scale::RADIUS_MD))
            .border_1()
            .border_color(rgba_of(t.border))
            .bg(rgba_of(t.surface))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(icon("languages", 18., t.text_2))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(tr!("Translate transcript")),
                            )
                            .child(
                                div()
                                    .text_size(px(type_scale::CAPTION))
                                    .text_color(rgba_of(t.mist))
                                    .child(from),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(type_scale::CAPTION))
                    .text_color(rgba_of(t.mist))
                    .child(tr!("To")),
            )
            .child(segmented(t, "re-translate-to", &tr!("Translate to")).children(chips))
            .child(
                div()
                    .text_size(px(type_scale::CAPTION))
                    .text_color(rgba_of(t.mist))
                    .child(tr!("Engine \u{00B7} chosen for you")),
            )
            .child(engine_card)
            .children(warn)
            .children((!english).then(|| {
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .text_size(px(13.))
                    .text_color(rgba_of(t.text_3))
                    .child(div().pt(px(2.)).child(icon("type", 16., t.mist)))
                    .child(label_fill(tr!("Terms in your glossary stay as written.")))
            }))
            .child(
                // True since edits to a translation are undo steps and survive a re-translate
                // (AI-5.AC5).
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .text_size(px(13.))
                    .text_color(rgba_of(t.text_3))
                    .child(div().pt(px(2.)).child(icon("pencil", 16., t.mist)))
                    .child(label_fill(tr!(
                        "Lines you edit in a translation are kept when you translate again."
                    ))),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button_with_icon(
                            t,
                            "re-translate-cancel",
                            tr_ctx!("button", "Cancel"),
                            ButtonKind::Secondary,
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.voice_ui.translate_open = false;
                            cx.notify();
                        })),
                    )
                    .child(go),
            )
            .into_any_element()
    }

    /// "Following playback" and the hint under the language switcher (AU-2); a click on the chip
    /// that says "Follow playback" follows again.
    fn follow_row(
        &self,
        t: &Theme,
        follow: Follow,
        playing: bool,
        misheard: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let texts = follow_texts(follow, playing, misheard);
        let chip = texts.chip.map(|label| {
            let c = div()
                .id("re-follow-chip")
                .role(if texts.chip_resumes {
                    Role::Button
                } else {
                    Role::Status
                })
                .aria_label(SharedString::from(label.clone()))
                .h(px(24.))
                .px(px(9.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .rounded(px(scale::RADIUS_PILL))
                .border_1()
                .border_color(rgba_of(t.border))
                .bg(rgba_of(t.ground))
                .text_size(px(11.5))
                .text_color(rgba_of(t.text_3))
                .child(
                    div()
                        .size(px(6.))
                        .rounded(px(3.))
                        .bg(rgba_of(if texts.chip_resumes { t.mist } else { t.text })),
                )
                .child(SharedString::from(label));
            if texts.chip_resumes {
                let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
                c.focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .focus_visible(move |s| s.border_color(focus))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.voice_ui.follow_off.set(false);
                        this.voice_ui.followed.set(None);
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                c.into_any_element()
            }
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .children(chip)
            .child(
                div()
                    .min_w(px(0.))
                    .text_size(px(11.5))
                    .text_color(rgba_of(t.faint))
                    .child(label_fill(SharedString::from(texts.hint))),
            )
            .into_any_element()
    }

    /// One turn (board A1, AU-2, AU-3): the avatar, the name in the speaker's colour and the
    /// start time (a click jumps there), "Name this speaker" while the name is the generic one,
    /// and the words as one paragraph of 17 px text. The playing turn has the speaker's colour on
    /// its edge; its played words are bright, the word being said is marked and the rest is
    /// dimmer. A click on a word plays from there, except on a word that might be misheard (a
    /// dotted line under it): that opens the small editor under the paragraph. Find matches are
    /// marked, and the word the keyboard is on is outlined. The time shown is the time on the
    /// output, so it moves with the cuts.
    #[allow(clippy::too_many_arguments)]
    fn turn_row(
        &self,
        t: &Theme,
        s: &Session,
        c: TurnCtx<'_>,
        turn: &voice::Turn,
        tt: &tv::TurnText,
        out: &crate::recedit::model::OutputMap,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let TurnCtx {
            row,
            live,
            marks,
            cursor,
            selected,
            struck,
        } = c;
        let who = turn.speaker.map(|id| (id, s.voice.name_of(id)));
        let colour = turn.speaker.map_or(t.mist, |id| s.voice.colour_of(id));
        let start = turn.start;
        let shown_time = clock(out.of(start));
        let time = div()
            .id(SharedString::from(format!("re-turn-time-{row}")))
            .role(Role::Button)
            .aria_label(SharedString::from(tr!(
                "Jump to {time}",
                time = shown_time.clone()
            )))
            .focusable()
            .tab_stop(true)
            .mono()
            .tnum()
            .text_size(px(11.5))
            .text_color(rgba_of(t.faint))
            .cursor_pointer()
            .hover({
                let c = rgba_of(t.text);
                move |st| st.text_color(c)
            })
            .focus_visible({
                let c = rgba_of(t.text);
                move |st| st.text_color(c)
            })
            .child(SharedString::from(shown_time))
            .on_click(cx.listener(move |this, _, _, cx| this.voice_seek(start, cx)));
        let generic = who
            .as_ref()
            .is_some_and(|(_, name)| name.starts_with("Speaker "));
        let name_link = who.as_ref().filter(|_| generic).map(|(id, _)| {
            let (id, slot) = (*id, s.voice.slot_of(*id));
            let (hover, focus) = (rgba_of(t.text), rgba_of(t.text));
            div()
                .id(SharedString::from(format!("re-name-speaker-{row}")))
                .role(Role::Button)
                .aria_label(naming_texts(0).link)
                .focusable()
                .tab_stop(true)
                .text_size(px(12.))
                .text_color(rgba_of(speaker_colour(0)))
                .cursor_pointer()
                .hover(move |st| st.text_color(hover))
                .focus_visible(move |st| st.text_color(focus))
                .child(SharedString::from(naming_texts(0).link))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.naming_open(id, slot, row, cx);
                    let focus = this.vp.rename.read(cx).focus.clone();
                    window.focus(&focus, cx);
                }))
        });
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(who.as_ref().map(|(_, name)| {
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgba_of(colour))
                    .child(SharedString::from(name.clone()))
            }))
            .children(name_link)
            .child(time)
            .children(turn.overlap.then(|| {
                div()
                    .px(px(8.))
                    .py(px(1.))
                    .rounded(px(999.))
                    .border_1()
                    .border_color(rgba_of(t.warning.with_alpha(45)))
                    .bg(rgba_of(t.warning.with_alpha(10)))
                    .text_size(px(11.5))
                    .text_color(rgba_of(t.warning))
                    .child(tr_ctx!("transcript turn", "overlap"))
            }));
        let along = live
            .then(|| tv::read_along(tt, (turn.start, turn.end), s.model.playhead))
            .flatten();
        let live = along.is_some();
        let hsla = |c: crate::theme::Color| gpui::Hsla::from(rgba_of(c));
        let shaded: Vec<(std::ops::Range<usize>, HighlightStyle)> = along
            .as_ref()
            .map(|a| {
                tv::shades(tt.text.len(), a)
                    .into_iter()
                    .map(|(range, shade)| {
                        let style = match shade {
                            Shade::Played => HighlightStyle {
                                color: Some(hsla(t.text)),
                                ..Default::default()
                            },
                            Shade::Current => HighlightStyle {
                                color: Some(hsla(t.text)),
                                background_color: Some(hsla(colour.with_alpha(56))),
                                ..Default::default()
                            },
                            Shade::Ahead => HighlightStyle {
                                color: Some(hsla(t.mist)),
                                ..Default::default()
                            },
                        };
                        (range, style)
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Words that might be misheard: the dotted line of the board (a wavy line in the warning
        // tone: the text system has no dotted one).
        let misheard_spans = tools::misheard_spans(tt);
        let dotted: Vec<(std::ops::Range<usize>, HighlightStyle)> = misheard_spans
            .iter()
            .filter_map(|&i| {
                let r = tt.spans.get(i)?.range.clone();
                let r = tools::core_range(&tt.text, r);
                Some((
                    r,
                    HighlightStyle {
                        underline: Some(gpui::UnderlineStyle {
                            thickness: px(2.),
                            color: Some(hsla(t.warning)),
                            wavy: true,
                        }),
                        ..Default::default()
                    },
                ))
            })
            .collect();
        let found: Vec<(std::ops::Range<usize>, HighlightStyle)> = marks
            .iter()
            .map(|(r, current)| {
                (
                    r.clone(),
                    HighlightStyle {
                        background_color: Some(hsla(t.warning.with_alpha(if *current {
                            120
                        } else {
                            60
                        }))),
                        ..Default::default()
                    },
                )
            })
            .collect();
        let cursor_mark: Vec<(std::ops::Range<usize>, HighlightStyle)> = cursor
            .and_then(|i| tt.spans.get(i))
            .map(|sp| {
                (
                    sp.range.clone(),
                    HighlightStyle {
                        background_color: Some(hsla(t.raised)),
                        ..Default::default()
                    },
                )
            })
            .into_iter()
            .collect();
        // AU-9: words to cut get the accent background, cut words are struck through and dim.
        let picked_marks: Vec<(std::ops::Range<usize>, HighlightStyle)> = selected
            .iter()
            .filter_map(|&i| tt.spans.get(i))
            .map(|sp| {
                (
                    sp.range.clone(),
                    HighlightStyle {
                        background_color: Some(hsla(t.warning.with_alpha(70))),
                        ..Default::default()
                    },
                )
            })
            .collect();
        let struck_marks: Vec<(std::ops::Range<usize>, HighlightStyle)> = struck
            .iter()
            .filter_map(|&i| tt.spans.get(i))
            .map(|sp| {
                (
                    sp.range.clone(),
                    HighlightStyle {
                        color: Some(hsla(t.faint)),
                        strikethrough: Some(gpui::StrikethroughStyle {
                            thickness: px(1.5),
                            color: Some(hsla(t.faint)),
                        }),
                        ..Default::default()
                    },
                )
            })
            .collect();
        let mut styled = StyledText::new(SharedString::from(tt.text.clone()));
        if !(shaded.is_empty()
            && dotted.is_empty()
            && found.is_empty()
            && cursor_mark.is_empty()
            && picked_marks.is_empty()
            && struck_marks.is_empty())
        {
            styled = styled.with_highlights(gpui::combine_highlights(
                gpui::combine_highlights(
                    gpui::combine_highlights(shaded, dotted),
                    gpui::combine_highlights(found, cursor_mark),
                ),
                gpui::combine_highlights(struck_marks, picked_marks),
            ));
        }
        let ranges: Vec<std::ops::Range<usize>> =
            tt.clicks.iter().map(|(r, _)| r.clone()).collect();
        let times: Vec<cm_core::MediaTime> = tt.clicks.iter().map(|(_, at)| *at).collect();
        // For each click target: the word that might be misheard under it, if any.
        let misheard_at: Vec<Option<usize>> = tt
            .clicks
            .iter()
            .map(|(r, _)| {
                tt.spans
                    .iter()
                    .position(|s| s.range == *r && tools::is_misheard(s.confidence))
            })
            .collect();
        // For each click target: the word (index in `spans`) under it, if any.
        let word_of_click: Vec<Option<usize>> = tt
            .clicks
            .iter()
            .map(|(r, _)| tt.spans.iter().position(|s| s.range == *r))
            .collect();
        let entity = cx.entity();
        let paragraph =
            InteractiveText::new(SharedString::from(format!("re-turn-text-{row}")), styled)
                .on_click(ranges, move |ix, window, cx| {
                    let Some(at) = times.get(ix).copied() else {
                        return;
                    };
                    let span = misheard_at.get(ix).copied().flatten();
                    // AU-9: Shift+click selects words to cut instead of playing.
                    if window.modifiers().shift {
                        let word = word_of_click.get(ix).copied().flatten();
                        if let Some(word) = word {
                            entity.update(cx, |this, cx| this.word_pick(row, word, cx));
                            return;
                        }
                    }
                    entity.update(cx, |this, cx| match span {
                        Some(span) => {
                            this.misheard_open(row, span, cx);
                            let f = this.vp.fix.read(cx).focus.clone();
                            window.focus(&f, cx);
                        }
                        None => this.voice_play_from(at, cx),
                    });
                });
        let naming = self
            .voice_ui
            .naming
            .filter(|n| n.row == row && self.vp.renaming == Some(n.speaker))
            .map(|n| self.naming_popover(t, s, n, cx));
        let misheard = self
            .voice_ui
            .misheard
            .as_ref()
            .filter(|m| m.row == row)
            .map(|m| self.misheard_popover(t, s, m, cx));
        let avatar_el = who.as_ref().map(|(_, name)| avatar(t, name, colour, 26.));
        div()
            .id(SharedString::from(format!("re-turn-{row}")))
            .role(Role::ListItem)
            .px(px(16.))
            .py(px(12.))
            .flex()
            .gap(px(14.))
            .rounded(px(12.))
            .border_l(px(3.))
            .border_color(if live {
                rgba_of(colour)
            } else {
                gpui::transparent_black().into()
            })
            .when(live, |d| d.bg(rgba_of(t.raised.with_alpha(55))))
            .children(avatar_el.map(|a| div().flex_none().child(a)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(head)
                    .children(naming)
                    .child(
                        div()
                            .text_size(px(17.))
                            .line_height(px(27.5))
                            .text_color(rgba_of(if live { t.mist } else { t.text }))
                            .cursor_pointer()
                            .child(paragraph),
                    )
                    .children(misheard),
            )
            .into_any_element()
    }

    /// Plays from `at` (a click on a word): the transcript follows again from there.
    pub(super) fn voice_play_from(&mut self, at: cm_core::MediaTime, cx: &mut Context<Self>) {
        self.voice_ui.follow_off.set(false);
        self.voice_ui.followed.set(None);
        if let Some(s) = self.session() {
            s.model.seek(at);
            s.model.playing = true;
            s.pacer.stop();
            s.geom.reveal(at);
        }
        cx.notify();
    }

    /// "Name this speaker": the field, the six colours, what a rename does and Cancel and Save
    /// (AU-3). Saving is `set_speakers` with a rename, the same action an agent uses.
    fn naming_popover(
        &self,
        t: &Theme,
        s: &Session,
        n: Naming,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (_, turns, _) = self.voice_turns(s);
        let texts = naming_texts(turns_of_speaker(&turns, n.speaker));
        let names = colour_names();
        let swatches = (0..voice::SPEAKER_SLOTS).map(|slot| {
            let on = slot == n.slot;
            let c = speaker_colour(slot);
            let focus = rgba_of(t.text);
            div()
                .id(SharedString::from(format!("re-naming-colour-{slot}")))
                .role(Role::RadioButton)
                .aria_label(SharedString::from(names[slot].clone()))
                .aria_toggled(if on {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .focusable()
                .tab_stop(true)
                .size(px(22.))
                .flex_none()
                .rounded(px(11.))
                .border_2()
                .border_color(if on {
                    rgba_of(t.text)
                } else {
                    gpui::transparent_black().into()
                })
                .cursor_pointer()
                .focus_visible(move |st| st.border_color(focus))
                .child(div().size_full().rounded(px(11.)).bg(rgba_of(c)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(n) = this.voice_ui.naming.as_mut() {
                        n.slot = slot;
                    }
                    cx.notify();
                }))
        });
        let error = self.vp.rename_error.map(|e| {
            div()
                .text_size(px(type_scale::CAPTION))
                .text_color(rgba_of(t.warning))
                .child(match e {
                    crate::recedit::voice_panels::NameError::Empty => tr!("Type a name."),
                    crate::recedit::voice_panels::NameError::TooLong => {
                        tr!("Use 60 characters or fewer.")
                    }
                    crate::recedit::voice_panels::NameError::Taken => {
                        tr!("Another speaker already has that name.")
                    }
                })
        });
        let id = n.speaker;
        div()
            .id("re-naming")
            .role(Role::Group)
            .aria_label(SharedString::from(texts.heading.clone()))
            .max_w(px(340.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .rounded(px(scale::RADIUS_MD))
            .border_1()
            .border_color(rgba_of(t.border))
            .bg(rgba_of(t.ground))
            .child(
                div()
                    .text_size(px(type_scale::CAPTION))
                    .text_color(rgba_of(t.text_2))
                    .child(SharedString::from(texts.heading)),
            )
            .child(self.vp.rename.clone())
            .children(error)
            .child(div().flex().items_center().gap(px(8.)).children(swatches))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("re-naming-count")
                            .role(Role::Status)
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(type_scale::CAPTION))
                            .text_color(rgba_of(t.mist))
                            .child(label_fill(SharedString::from(texts.renames))),
                    )
                    .child(
                        button_with_icon(
                            t,
                            "re-naming-cancel",
                            tr_ctx!("button", "Cancel"),
                            ButtonKind::Secondary,
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.naming_cancel(cx))),
                    )
                    .child(
                        button_with_icon(
                            t,
                            "re-naming-save",
                            tr_ctx!("button", "Save"),
                            ButtonKind::Primary,
                            None,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.speaker_commit_rename(id, cx)),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// Opens "Name this speaker" under the turn `row`, with an empty field and the speaker's
    /// colour picked.
    pub(super) fn naming_open(
        &mut self,
        speaker: u32,
        slot: usize,
        row: usize,
        cx: &mut Context<Self>,
    ) {
        self.speaker_start_rename(speaker, cx);
        self.vp.rename.update(cx, |f, cx| {
            f.load("", crate::ui::text_field::CaretAt::End, cx)
        });
        self.voice_ui.naming = Some(Naming { speaker, slot, row });
        cx.notify();
    }

    /// Cancel and Esc.
    pub(super) fn naming_cancel(&mut self, cx: &mut Context<Self>) {
        self.voice_ui.naming = None;
        self.vp.renaming = None;
        self.vp.rename_error = None;
        cx.notify();
    }

    /// The colour chosen when naming: kept for this recording as an app-only view setting (no
    /// tool; the names themselves go through `set_speakers`).
    pub(super) fn naming_apply_colour(
        &mut self,
        speaker: u32,
        slot: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.id.clone() else { return };
        let Some(s) = self.session() else { return };
        s.voice.set_slot(speaker, slot);
        let slots = s.voice.colour_slots.clone();
        let current = self.app.read(cx).backend.settings.snapshot();
        let value = voice::colours_into_setting(&current, &id, &slots);
        let app = self.app.clone();
        cx.defer(move |cx| {
            crate::ui::app::set_setting(&app, voice::SETTING_SPEAKER_COLOURS, value, cx)
        });
        cx.notify();
    }

    /// One sound entry (M2i): the speaker heard over it and the time chip like a turn, the
    /// bracketed label dimmed (no italics), and no way to edit it as words.
    fn sound_row(
        &self,
        t: &Theme,
        s: &Session,
        row: usize,
        sound: &crate::ai::sounds::SoundRow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let who = sound
            .speaker
            .map(|id| (s.voice.name_of(id), s.voice.slot_of(id)));
        let start = sound.start;
        let text = crate::ai::sounds::label(sound.kind);
        div()
            .id(SharedString::from(format!("re-sound-{row}")))
            .role(Role::ListItem)
            .aria_label(SharedString::from(tr!(
                "{sound} at {time}",
                sound = text.clone(),
                time = clock(start)
            )))
            .px(px(20.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_b_1()
            .border_color(rgba_of(t.row_divider()))
            .children(who.as_ref().map(|(name, ix)| {
                div()
                    .flex_none()
                    .child(avatar(t, name, speaker_colour(*ix), 28.))
            }))
            .child(
                div()
                    .id(SharedString::from(format!("re-sound-time-{row}")))
                    .role(Role::Button)
                    .aria_label(SharedString::from(tr!(
                        "Jump to {time}",
                        time = clock(start)
                    )))
                    .flex_none()
                    .mono()
                    .tnum()
                    .text_size(px(12.5))
                    .text_color(rgba_of(t.mist))
                    .cursor_pointer()
                    .child(SharedString::from(clock(start)))
                    .on_click(cx.listener(move |this, _, _, cx| this.voice_seek(start, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(px(14.5))
                    .text_color(rgba_of(t.faint))
                    .child(SharedString::from(text)),
            )
            .into_any_element()
    }

    /// TXT, SRT or VTT of the language shown, written to the recording's `exports/` folder; SRT
    /// has the speakers' names when the switch is on.
    pub(super) fn voice_export(&mut self, format: CaptionFormat, cx: &mut Context<Self>) {
        let (Some(id), Some(client)) = (self.id.clone(), crate::ui::ai::client_of(&self.app, cx))
        else {
            return;
        };
        let lang = self.voice_ui.lang.clone();
        let names = self.voice_ui.speaker_names;
        let timestamps = self.app.read(cx).transcribe.txt_timestamps;
        let app = self.app.clone();
        cx.spawn(async move |_this, cx| {
            let res = client
                .export_captions_for(&id, format, timestamps, lang.as_deref(), names)
                .await;
            cx.update(|cx| {
                let spec = match res {
                    Ok(path) => crate::toast::ToastSpec::new(
                        crate::toast::ToastKind::Success,
                        tr!("{format} saved", format = format.label()),
                    )
                    .body(path.display().to_string())
                    .button(
                        crate::platform_text::here(crate::platform_text::Term::ShowLabel),
                        crate::toast::ToastAction::RevealPath(path.display().to_string()),
                    ),
                    Err(e) => crate::flows::error_toast_live(
                        || tr!("Couldn\u{2019}t save the transcript file"),
                        e.message.clone(),
                    ),
                };
                crate::ui::app::push_toast(&app, spec, cx);
            });
        })
        .detach();
    }
}

/// A marker between turns: a bookmark glyph, the label, the time and a hairline.
/// What to do when Whisper has no model that can translate (V5): says which active model only
/// transcribes, and what to install; nothing is downloaded from here.
fn translation_model_note(active: Option<String>, large_mb: Option<u32>) -> String {
    let size = large_mb.map(crate::ai::models::size_label);
    match (active, size) {
        (Some(model), Some(size)) => tr!(
            "Your active model, {model}, only transcribes. Install Large v3 ({size}) or Medium \
             on the AI page to translate to English.",
            model = model,
            size = size
        ),
        (Some(model), None) => tr!(
            "Your active model, {model}, only transcribes. Install Large v3 or Medium on the AI \
             page to translate to English.",
            model = model
        ),
        (None, Some(size)) => tr!(
            "Install Large v3 ({size}) or Medium on the AI page to translate to English.",
            size = size
        ),
        (None, None) => tr!("Install Large v3 or Medium on the AI page to translate to English."),
    }
}

fn marker_row(t: &Theme, row: usize, label: &str, at: cm_core::MediaTime) -> AnyElement {
    div()
        .id(SharedString::from(format!("re-marker-row-{row}")))
        .role(Role::ListItem)
        .aria_label(SharedString::from(tr!(
            "Marker {label} at {time}",
            label = label,
            time = clock(at)
        )))
        .px(px(20.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(13.))
        .text_color(rgba_of(t.text_2))
        .child(icon("bookmark", 14., t.mist))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(SharedString::from(if label.is_empty() {
                    tr_ctx!("marker", "Marker")
                } else {
                    label.to_owned()
                })),
        )
        .child(
            div()
                .mono()
                .tnum()
                .text_size(px(12.))
                .text_color(rgba_of(t.mist))
                .child(SharedString::from(clock(at))),
        )
        .child(div().flex_1().h(px(1.)).bg(rgba_of(t.row_divider())))
        .into_any_element()
}
