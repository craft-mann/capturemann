//! The Ask tab of the editor (ASK-4, board A1 of the Ask AI design): questions about the one
//! recording that is open. The same `ask_library` action as the Ask page, limited to this
//! recording with `capture_ids`; each source seeks the playhead to its moment. The thread lives
//! in the editor and is dropped when another recording opens (saved chats are a later release).

use cm_i18n::tr;
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Role, SharedString, Subscription,
};

use crate::ai::ask::{self, AnswerView, AskState, CitationView};
use crate::ai::ask_chats::{ChatStore, SavedChat, SavedTurn};
use crate::recedit::voice;
use crate::theme::{type_scale, Color, Theme};
use crate::ui::app::{self, Route};
use crate::ui::components::{icon, shrink_text};
use crate::ui::paint::rgba_of;
use crate::ui::preview_label::{self, PreviewFeature};
use crate::ui::settings::widgets::{caption, small_button};
use crate::ui::text_field::{TextField, TextFieldEvent};

use super::tabs::{panel, Inspector};
use super::{RecordingEditor, Session};

fn now_ms() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}

/// "2026-12-30 21:05" in the computer's time zone.
fn when(ms: i64) -> String {
    let utc = time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    let local = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let t = utc.to_offset(local);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute()
    )
}

/// Starter questions on an empty thread (board A1: pills with a glyph): they fill the box and ask.
fn starters() -> [(&'static str, String); 4] {
    [
        ("check", tr!("What did we decide?")),
        ("user-round", tr!("Who owns each next step?")),
        ("circle-help", tr!("Anything still open?")),
        ("file-text", tr!("Summarize this recording.")),
    ]
}

/// More questions (0.4.2): a label for the pill and the question it asks. They are general, so
/// they fit any meeting; none names a person or a topic.
fn templates() -> [(&'static str, String, String); 6] {
    [
        (
            "list",
            tr!("Meeting summary"),
            tr!("Summarize this meeting in five bullet points."),
        ),
        (
            "check-check",
            tr!("Decisions"),
            tr!("List every decision that was made."),
        ),
        (
            "list-checks",
            tr!("Action items"),
            tr!("List the action items and who owns each one."),
        ),
        (
            "circle-help",
            tr!("Open questions"),
            tr!("Which questions are still open?"),
        ),
        (
            "triangle-alert",
            tr!("Risks and blockers"),
            tr!("What risks or blockers were mentioned?"),
        ),
        (
            "hash",
            tr!("Numbers and dates"),
            tr!("Which numbers, dates and amounts were mentioned?"),
        ),
    ]
}

/// One question and what became of it.
pub(super) struct Turn {
    pub question: String,
    pub state: AskState,
    /// The daemon's answer as returned, kept so the chat can be saved and opened again.
    pub raw: Option<serde_json::Value>,
}

pub(super) struct AskTab {
    pub input: Entity<TextField>,
    pub turns: Vec<Turn>,
    /// The status was asked for once for this editor.
    pub status_asked: std::cell::Cell<bool>,
    /// Saved chats of the open recording (0.4.2), newest first.
    pub store: ChatStore,
    pub history: Vec<SavedChat>,
    /// The id (start time, ms) of the chat on screen; none until its first question.
    pub chat: Option<i64>,
    pub show_history: bool,
    /// The extra question pills are open.
    pub more: bool,
    _sub: Subscription,
}

impl AskTab {
    pub(super) fn new(cx: &mut Context<RecordingEditor>) -> AskTab {
        let input = cx.new(|cx| {
            TextField::new(
                tr!("Ask about this recording"),
                tr!("Ask about this recording\u{2026}"),
                cx,
            )
            .without_icon()
            .height(36.)
        });
        let sub = cx.subscribe(&input, |this, input, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Submitted = ev {
                let q = input.read(cx).text().to_owned();
                this.ask_here(q, cx);
            }
        });
        AskTab {
            input,
            turns: Vec::new(),
            status_asked: std::cell::Cell::new(false),
            store: ChatStore::new(&cm_daemon::config::config_dir()),
            history: Vec::new(),
            chat: None,
            show_history: false,
            more: false,
            _sub: sub,
        }
    }

    /// The question box has the keyboard (the editor's shortcuts then stay out of the way).
    pub(super) fn field_focused(&self, window: &gpui::Window, cx: &gpui::App) -> bool {
        self.input.read(cx).focus.is_focused(window)
    }

    /// A new recording opened: no thread, no text.
    pub(super) fn reset(&mut self, cx: &mut Context<RecordingEditor>) {
        self.turns.clear();
        self.chat = None;
        self.show_history = false;
        self.more = false;
        self.input.update(cx, |f, cx| f.clear(cx));
    }
}

impl AskTab {
    /// A recording opened: its saved chats are read.
    pub(super) fn load_history(&mut self, capture_id: &str) {
        self.history = self.store.load(capture_id);
    }

    #[cfg(test)]
    pub(super) fn other_chats_len(&self) -> usize {
        self.other_chats().count()
    }

    /// The saved chats other than the one on screen.
    fn other_chats(&self) -> impl Iterator<Item = &SavedChat> {
        self.history
            .iter()
            .filter(|c| Some(c.started_ms) != self.chat)
    }
}

impl RecordingEditor {
    /// Keeps the answered turns of the chat on screen.
    pub(super) fn save_chat(&mut self, capture_id: &str) {
        let Some(started_ms) = self.ask.chat else {
            return;
        };
        let turns: Vec<SavedTurn> = self
            .ask
            .turns
            .iter()
            .filter_map(|t| {
                t.raw.clone().map(|answer| SavedTurn {
                    question: t.question.clone(),
                    answer,
                })
            })
            .collect();
        let chat = SavedChat { started_ms, turns };
        if self.ask.store.save(capture_id, &chat).is_ok() {
            self.ask.history = self.ask.store.load(capture_id);
        }
    }

    /// Opens a saved chat on screen; asking on goes on in it.
    pub(super) fn open_chat(&mut self, started_ms: i64) {
        let Some(c) = self.ask.history.iter().find(|c| c.started_ms == started_ms) else {
            return;
        };
        let turns = c
            .turns
            .iter()
            .map(|t| Turn {
                question: t.question.clone(),
                state: match AnswerView::from_answer(&t.question, &t.answer) {
                    Some(a) => AskState::Answered(a),
                    None => AskState::Failed {
                        reason: None,
                        text: tr!("The answer could not be read."),
                    },
                },
                raw: Some(t.answer.clone()),
            })
            .collect();
        self.ask.turns = turns;
        self.ask.chat = Some(started_ms);
        self.ask.show_history = false;
    }

    /// Asks `question` about the open recording; the answer lands in the thread.
    pub(super) fn ask_here(&mut self, question: String, cx: &mut Context<Self>) {
        let question = question.trim().to_owned();
        let (Some(id), false) = (self.id.clone(), question.is_empty()) else {
            return;
        };
        if self
            .ask
            .turns
            .last()
            .is_some_and(|t| matches!(t.state, AskState::Asking(_)))
        {
            return;
        }
        let Some(client) = crate::ui::ai::client_of(&self.app, cx) else {
            return;
        };
        self.ask.input.update(cx, |f, cx| f.clear(cx));
        self.ask.show_history = false;
        if self.ask.chat.is_none() {
            self.ask.chat = Some(now_ms());
        }
        self.ask.turns.push(Turn {
            question: question.clone(),
            state: AskState::Asking(question.clone()),
            raw: None,
        });
        let at = self.ask.turns.len() - 1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = client.ask_capture(&id, &question).await;
            let _ = this.update(cx, |this, cx| {
                // Another recording opened while this ran: the thread is not this one's.
                if this.id.as_deref() != Some(id.as_str()) {
                    return;
                }
                let mut raw = None;
                let state = match res {
                    Ok(v) => match AnswerView::from_answer(&question, &v) {
                        Some(a) => {
                            raw = Some(v);
                            AskState::Answered(a)
                        }
                        None => AskState::Failed {
                            reason: None,
                            text: tr!("The answer could not be read."),
                        },
                    },
                    Err(e) => AskState::Failed {
                        reason: e.reason.clone(),
                        text: ask::failure_text(&e),
                    },
                };
                if let Some(turn) = this.ask.turns.get_mut(at) {
                    if turn.question == question {
                        turn.state = state;
                        turn.raw = raw;
                    }
                }
                this.save_chat(&id);
                cx.notify();
            });
        })
        .detach();
    }

    /// A 32 px bordered icon button of the panel header (board A1: history, new chat).
    fn ask_head_button(
        &self,
        t: &Theme,
        id: impl Into<gpui::ElementId>,
        glyph: &'static str,
        label: String,
    ) -> gpui::Stateful<gpui::Div> {
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(SharedString::from(label))
            .focusable()
            .tab_stop(true)
            .size(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.surface))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .focus_visible(move |s| s.border_color(focus))
            .child(icon(glyph, 14., t.text_2))
    }

    /// The speaker's dot (their colour, their initial) on a source chip; none when the
    /// recording has no speaker of that name.
    fn ask_speaker_dot(&self, s: &Session, name: &str) -> Option<AnyElement> {
        let ix = s.voice.speakers.iter().position(|sp| sp.name == name)?;
        let colour: Color = voice::speaker_colour(ix);
        Some(
            div()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(rgba_of(colour))
                .text_color(rgba_of(Theme::DARK.ink))
                .text_size(px(9.))
                .font_weight(FontWeight::BOLD)
                .child(SharedString::from(voice::initial(name)))
                .into_any_element(),
        )
    }

    /// One source chip (board A1): speaker dot, play glyph, the time in mono; a click moves the
    /// playhead there. The quote is the tooltip text of the chip's accessible name.
    fn ask_source(
        &self,
        t: &Theme,
        s: &Session,
        c: &CitationView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ms = c.start_ms;
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        let dot = c
            .speaker
            .as_deref()
            .and_then(|name| self.ask_speaker_dot(s, name));
        div()
            .id(SharedString::from(format!("re-ask-source-{}-{}", c.n, ms)))
            .role(Role::Button)
            .aria_label(SharedString::from(tr!(
                "Go to {moment} in this recording",
                moment = c.moment()
            )))
            .aria_description(SharedString::from(c.quote.clone()))
            .focusable()
            .tab_stop(true)
            .h(px(24.))
            .flex()
            .items_center()
            .gap(px(5.))
            .pl(px(if dot.is_some() { 4. } else { 8. }))
            .pr(px(8.))
            .rounded(px(7.))
            .border_1()
            .border_color(rgba_of(t.line))
            .text_size(px(11.5))
            .cursor_pointer()
            .hover(move |st| st.bg(hover))
            .focus_visible(move |st| st.border_color(focus))
            .children(dot)
            .child(icon("play", 9., t.text))
            .child(
                div()
                    .font_family(crate::ui::paint::MONO_FONT)
                    .child(SharedString::from(c.moment())),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.seek_ms(ms, cx)))
            .into_any_element()
    }

    /// A quiet text button under an answer (Copy, Ask again).
    fn ask_action(
        &self,
        t: &Theme,
        id: SharedString,
        glyph: &'static str,
        label: String,
    ) -> gpui::Stateful<gpui::Div> {
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(SharedString::from(label.clone()))
            .focusable()
            .tab_stop(true)
            .h(px(26.))
            .px(px(7.))
            .flex()
            .items_center()
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_size(px(11.5))
            .text_color(rgba_of(t.mist))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .focus_visible(move |s| s.border_color(focus))
            .child(icon(glyph, 13., t.mist))
    }

    /// The assistant's mark beside an answer: a 26 px chip in the agent tint with the glyph.
    fn ask_mark(&self, t: &Theme) -> AnyElement {
        div()
            .size(px(26.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(rgba_of(t.agent.with_alpha(31)))
            .child(icon("cm-ask", 14., t.agent_text))
            .into_any_element()
    }

    fn ask_turn(
        &self,
        t: &Theme,
        s: &Session,
        i: usize,
        turn: &Turn,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The question: a bubble at the right, its lower right corner square.
        let bubble = div()
            .id(SharedString::from(format!("re-ask-q-{i}")))
            .self_end()
            .max_w(gpui::relative(0.8))
            .px(px(14.))
            .py(px(10.))
            .rounded_tl(px(14.))
            .rounded_tr(px(14.))
            .rounded_bl(px(14.))
            .rounded_br(px(4.))
            .bg(rgba_of(t.raised))
            .text_size(px(14.))
            .child(SharedString::from(turn.question.clone()));
        // The answer: the mark and a card, its upper left corner square.
        let card = |border: Color, inner: Vec<AnyElement>| {
            div()
                .flex()
                .gap(px(10.))
                .child(self.ask_mark(t))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .px(px(14.))
                        .py(px(12.))
                        .rounded_tl(px(4.))
                        .rounded_tr(px(14.))
                        .rounded_bl(px(14.))
                        .rounded_br(px(14.))
                        .bg(rgba_of(t.ground))
                        .border_1()
                        .border_color(rgba_of(border))
                        .children(inner),
                )
                .into_any_element()
        };
        let answer = match &turn.state {
            AskState::Idle => None,
            AskState::Asking(_) => Some(card(
                t.border,
                vec![div()
                    .id(SharedString::from(format!("re-ask-working-{i}")))
                    .role(Role::Status)
                    .child(caption(t, tr!("Reading this recording\u{2026}")))
                    .into_any_element()],
            )),
            AskState::Failed { reason, text } => {
                let needs_setup = matches!(
                    reason.as_deref(),
                    Some("ask_library_off" | "no_text_model" | "no_embedding_model")
                );
                let app = self.app.clone();
                let mut inner = vec![div()
                    .id(SharedString::from(format!("re-ask-failed-{i}")))
                    .role(Role::Alert)
                    .text_size(px(type_scale::UI))
                    .text_color(rgba_of(t.warning))
                    .child(SharedString::from(text.clone()))
                    .into_any_element()];
                if needs_setup {
                    inner.push(
                        small_button(t, "re-ask-open-ai", &tr!("Open AI models"))
                            .on_click(
                                cx.listener(move |_, _, _, cx| app::set_route(&app, Route::Ai, cx)),
                            )
                            .into_any_element(),
                    );
                }
                Some(card(t.warning.with_alpha(89), inner))
            }
            AskState::Answered(a) => {
                let q = turn.question.clone();
                let mut inner: Vec<AnyElement> = Vec::new();
                let border = if a.found {
                    t.border
                } else {
                    t.warning.with_alpha(89)
                };
                if !a.found {
                    inner.push(
                        div()
                            .id(SharedString::from(format!("re-ask-notfound-{i}")))
                            .role(Role::Status)
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(rgba_of(t.warning))
                            .child(icon("text-search", 13., t.warning))
                            .child(shrink_text(tr!("Not found in this recording")))
                            .into_any_element(),
                    );
                } else {
                    inner.push(
                        div()
                            .id(SharedString::from(format!("re-ask-answer-{i}")))
                            .role(Role::Status)
                            .text_size(px(14.))
                            .line_height(px(22.))
                            .child(SharedString::from(a.plain_text()))
                            .into_any_element(),
                    );
                }
                let text_to_copy = a.plain_text();
                let mut row = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .children(a.citations.iter().map(|c| self.ask_source(t, s, c, cx)));
                if a.found {
                    row = row.child(
                        div()
                            .ml_auto()
                            .flex()
                            .gap(px(2.))
                            .child(
                                self.ask_action(
                                    t,
                                    SharedString::from(format!("re-ask-copy-{i}")),
                                    "copy",
                                    tr!("Copy"),
                                )
                                .on_click(cx.listener(
                                    move |_, _, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            text_to_copy.clone(),
                                        ))
                                    },
                                )),
                            )
                            .child(
                                self.ask_action(
                                    t,
                                    SharedString::from(format!("re-ask-again-{i}")),
                                    "refresh-cw",
                                    tr!("Ask again"),
                                )
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.ask_here(q.clone(), cx)),
                                ),
                            ),
                    );
                }
                inner.push(row.into_any_element());
                if a.dropped > 0 {
                    inner.push(
                        caption(
                            t,
                            tr!(
                                "{n} statement(s) were left out because their source did not check out.",
                                n = a.dropped
                            ),
                        )
                        .into_any_element(),
                    );
                }
                Some(card(border, inner))
            }
        };
        div()
            .id(SharedString::from(format!("re-ask-turn-{i}")))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(bubble)
            .children(answer)
            .into_any_element()
    }

    /// A starter question (board A1): a 28 px pill with a 12 px glyph.
    fn ask_starter(
        &self,
        t: &Theme,
        i: usize,
        glyph: &'static str,
        text: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        let q = text.clone();
        div()
            .id(SharedString::from(format!("re-ask-starter-{i}")))
            .role(Role::Button)
            .aria_label(SharedString::from(text.clone()))
            .focusable()
            .tab_stop(true)
            .h(px(28.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded_full()
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.surface))
            .text_size(px(12.))
            .text_color(rgba_of(t.text_2))
            .cursor_pointer()
            .hover(move |st| st.bg(hover))
            .focus_visible(move |st| st.border_color(focus))
            .child(icon(glyph, 12., t.text_2))
            .child(shrink_text(SharedString::from(text)))
            .on_click(cx.listener(move |this, _, _, cx| this.ask_here(q.clone(), cx)))
            .into_any_element()
    }

    /// The pill that opens or closes the extra questions.
    fn ask_more_pill(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        let label = if self.ask.more {
            tr!("Fewer questions")
        } else {
            tr!("More questions")
        };
        div()
            .id("re-ask-more")
            .role(Role::Button)
            .aria_label(SharedString::from(label.clone()))
            .focusable()
            .tab_stop(true)
            .h(px(28.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded_full()
            .border_1()
            .border_color(rgba_of(t.line))
            .text_size(px(12.))
            .text_color(rgba_of(t.text_2))
            .cursor_pointer()
            .hover(move |st| st.bg(hover))
            .focus_visible(move |st| st.border_color(focus))
            .child(icon(
                if self.ask.more {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                12.,
                t.text_2,
            ))
            .child(shrink_text(SharedString::from(label)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.ask.more = !this.ask.more;
                cx.notify();
            }))
            .into_any_element()
    }

    /// One extra question: a short label that asks the longer question.
    fn ask_template(
        &self,
        t: &Theme,
        i: usize,
        glyph: &'static str,
        label: String,
        question: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        div()
            .id(SharedString::from(format!("re-ask-template-{i}")))
            .role(Role::Button)
            .aria_label(SharedString::from(question.clone()))
            .focusable()
            .tab_stop(true)
            .h(px(28.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded_full()
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.surface))
            .text_size(px(12.))
            .text_color(rgba_of(t.text_2))
            .cursor_pointer()
            .hover(move |st| st.bg(hover))
            .focus_visible(move |st| st.border_color(focus))
            .child(icon(glyph, 12., t.text_2))
            .child(shrink_text(SharedString::from(label)))
            .on_click(cx.listener(move |this, _, _, cx| this.ask_here(question.clone(), cx)))
            .into_any_element()
    }

    /// One saved chat in the history: the first question, when and how many questions; a click
    /// opens it, the bin removes it.
    fn ask_history_row(
        &self,
        t: &Theme,
        i: usize,
        c: &SavedChat,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        let at = c.started_ms;
        let title = c.title().to_owned();
        let n = c.turns.len();
        let meta = format!(
            "{} \u{b7} {}",
            when(at),
            cm_i18n::trn!("{n} question", "{n} questions", n)
        );
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .id(SharedString::from(format!("re-ask-chat-{i}")))
                    .role(Role::Button)
                    .aria_label(SharedString::from(format!("{title}, {meta}")))
                    .focusable()
                    .tab_stop(true)
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(10.))
                    .py(px(7.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgba_of(t.line))
                    .bg(rgba_of(t.surface))
                    .cursor_pointer()
                    .hover(move |st| st.bg(hover))
                    .focus_visible(move |st| st.border_color(focus))
                    .child(
                        div()
                            .text_size(px(type_scale::UI))
                            .text_color(rgba_of(t.text))
                            .child(shrink_text(SharedString::from(title))),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgba_of(t.text_2))
                            .child(shrink_text(SharedString::from(meta))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_chat(at);
                        cx.notify();
                    })),
            )
            .child(
                self.ask_head_button(
                    t,
                    SharedString::from(format!("re-ask-chat-del-{i}")),
                    "trash-2",
                    tr!("Delete this chat"),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(id) = this.id.clone() {
                        let _ = this.ask.store.remove(&id, at);
                        this.ask.history = this.ask.store.load(&id);
                    }
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    /// The Ask AI tab's panel (board A1).
    pub(super) fn ask_panel(&self, t: &Theme, s: &Session, cx: &mut Context<Self>) -> AnyElement {
        if !self.ask.status_asked.get() {
            self.ask.status_asked.set(true);
            let app = self.app.clone();
            cx.defer(move |cx| crate::ui::ai_ask::refresh_status(&app, cx));
        }
        let status = self.app.read(cx).ask.status.clone();
        let busy = self
            .ask
            .turns
            .last()
            .is_some_and(|t| matches!(t.state, AskState::Asking(_)));
        let ready = status.enabled && status.model_installed;
        let mut body: Vec<AnyElement> = Vec::new();
        // The tag, "Stays on this computer" (green) and New chat, in one row.
        body.push(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(preview_label::label(
                    t,
                    preview_label::Size::S,
                    PreviewFeature::AskLibrary,
                    None,
                    Some(self.app.clone()),
                ))
                .child(
                    div()
                        .h(px(22.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .rounded_full()
                        .border_1()
                        .border_color(rgba_of(t.success.with_alpha(102)))
                        .text_size(px(11.))
                        .text_color(rgba_of(t.success))
                        .child(icon("laptop", 11., t.success))
                        .child(shrink_text(tr!("Stays on this computer"))),
                )
                .child({
                    let has_history = ready && self.ask.other_chats().next().is_some();
                    let has_turns = !self.ask.turns.is_empty();
                    div()
                        .ml_auto()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .children(has_history.then(|| {
                            self.ask_head_button(t, "re-ask-history", "history", tr!("History"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ask.show_history = !this.ask.show_history;
                                    cx.notify();
                                }))
                        }))
                        .children((has_turns || self.ask.show_history).then(|| {
                            self.ask_head_button(
                                t,
                                "re-ask-new",
                                "message-square-plus",
                                tr!("New chat"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                // The chat on screen is already saved; a new one starts empty.
                                let id = this.id.clone();
                                this.ask.reset(cx);
                                if let Some(id) = id {
                                    this.ask.load_history(&id);
                                }
                                cx.notify();
                            }))
                        }))
                })
                .into_any_element(),
        );
        if !ready {
            // Off, or the search model is missing: say which, with the one button.
            let app = self.app.clone();
            let line = if status.enabled {
                tr!("Search needs its model. Download the search model in AI models, then ask.")
            } else {
                tr!("Ask AI is off. Turn it on in AI models.")
            };
            body.push(
                div()
                    .id("re-ask-setup")
                    .role(Role::Status)
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(type_scale::UI))
                            .child(SharedString::from(line)),
                    )
                    .child(
                        small_button(t, "re-ask-open-ai", &tr!("Open AI models")).on_click(
                            cx.listener(move |_, _, _, cx| app::set_route(&app, Route::Ai, cx)),
                        ),
                    )
                    .into_any_element(),
            );
        } else if self.ask.show_history {
            let rows: Vec<AnyElement> = self
                .ask
                .other_chats()
                .enumerate()
                .map(|(i, c)| self.ask_history_row(t, i, c, cx))
                .collect();
            body.push(
                div()
                    .id("re-ask-history-list")
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .children(rows)
                    .into_any_element(),
            );
        } else if self.ask.turns.is_empty() {
            body.push(
                caption(
                    t,
                    tr!("Answers come only from this recording\u{2019}s transcript, with a time for every point. Nothing leaves this computer."),
                )
                .into_any_element(),
            );
        } else {
            body.push(
                div()
                    .id("re-ask-thread")
                    .role(Role::Log)
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .children(
                        self.ask
                            .turns
                            .iter()
                            .enumerate()
                            .map(|(i, turn)| self.ask_turn(t, s, i, turn, cx)),
                    )
                    .into_any_element(),
            );
        }
        let input = self.ask.input.clone();
        let (ink, white) = (t.primary_fg, t.primary_bg);
        let send = div()
            .id("re-ask-go")
            .role(Role::Button)
            .aria_label(SharedString::from(tr!("Send")))
            .focusable()
            .tab_stop(true)
            .size(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(9.))
            .bg(rgba_of(white))
            .cursor_pointer()
            .child(icon("arrow-up", 16., ink))
            .on_click(cx.listener(move |this, _, _, cx| {
                let q = this.ask.input.read(cx).text().to_owned();
                this.ask_here(q, cx);
            }));
        let mut foot: Vec<AnyElement> = Vec::new();
        if ready && !busy {
            if self.ask.turns.is_empty() {
                foot.push(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .children(
                            starters()
                                .into_iter()
                                .enumerate()
                                .map(|(i, (g, q))| self.ask_starter(t, i, g, q, cx)),
                        )
                        .child(self.ask_more_pill(t, cx))
                        .children(self.ask.more.then(|| {
                            div().w_full().flex().flex_wrap().gap(px(6.)).children(
                                templates()
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, (g, label, q))| {
                                        self.ask_template(t, i, g, label, q, cx)
                                    }),
                            )
                        }))
                        .into_any_element(),
                );
            }
            foot.push(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w(px(0.)).child(input))
                    .child(send)
                    .into_any_element(),
            );
        }
        let foot = if foot.len() > 1 {
            vec![div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(10.))
                .children(foot)
                .into_any_element()]
        } else {
            foot
        };
        panel(
            t,
            Inspector::Ask,
            tr!("Answers only from this recording"),
            body,
            foot,
        )
    }
}
