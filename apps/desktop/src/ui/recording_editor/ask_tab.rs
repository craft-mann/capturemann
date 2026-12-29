//! The Ask tab of the editor (ASK-4, board A1 of the Ask AI design): questions about the one
//! recording that is open. The same `ask_library` action as the Ask page, limited to this
//! recording with `capture_ids`; each source seeks the playhead to its moment. The thread lives
//! in the editor and is dropped when another recording opens (saved chats are a later release).

use cm_i18n::{tr, tr_ctx};
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Role, SharedString, Subscription,
};

use crate::ai::ask::{self, AnswerView, AskState, CitationView};
use crate::theme::{type_scale, Theme};
use crate::ui::app::{self, Route};
use crate::ui::components::{button_with_icon, icon, ButtonKind};
use crate::ui::paint::rgba_of;
use crate::ui::preview_label::{self, PreviewFeature};
use crate::ui::settings::widgets::{caption, small_button};
use crate::ui::text_field::{TextField, TextFieldEvent};

use super::tabs::{panel, Inspector};
use super::RecordingEditor;

/// Starter questions on an empty thread: plain sentences that fill the box and ask.
fn starters() -> [String; 3] {
    [
        tr!("What did we decide?"),
        tr!("Who owns each next step?"),
        tr!("Summarize this recording."),
    ]
}

/// One question and what became of it.
pub(super) struct Turn {
    pub question: String,
    pub state: AskState,
}

pub(super) struct AskTab {
    pub input: Entity<TextField>,
    pub turns: Vec<Turn>,
    /// The status was asked for once for this editor.
    pub status_asked: std::cell::Cell<bool>,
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
            _sub: sub,
        }
    }

    /// A new recording opened: no thread, no text.
    pub(super) fn reset(&mut self, cx: &mut Context<RecordingEditor>) {
        self.turns.clear();
        self.input.update(cx, |f, cx| f.clear(cx));
    }
}

impl RecordingEditor {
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
        self.ask.turns.push(Turn {
            question: question.clone(),
            state: AskState::Asking(question.clone()),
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
                let state = match res {
                    Ok(v) => match AnswerView::from_answer(&question, &v) {
                        Some(a) => AskState::Answered(a),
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
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ask_source(&self, t: &Theme, c: &CitationView, cx: &mut Context<Self>) -> AnyElement {
        let ms = c.start_ms;
        let who = c
            .speaker
            .as_ref()
            .map(|s| format!(" \u{b7} {s}"))
            .unwrap_or_default();
        let hover = rgba_of(t.raised);
        div()
            .id(SharedString::from(format!("re-ask-source-{}-{}", c.n, ms)))
            .role(Role::Button)
            .aria_label(SharedString::from(tr!(
                "Go to {moment} in this recording",
                moment = c.moment()
            )))
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .p(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgba_of(t.border))
            .hover(move |s| s.bg(hover))
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(type_scale::UI))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(SharedString::from(format!("[{}]", c.n))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .child(SharedString::from(format!("{}{}", c.moment(), who))),
                    )
                    .child(icon("play", 13., t.mist)),
            )
            .child(caption(
                t,
                SharedString::from(format!("\u{201c}{}\u{201d}", c.quote)),
            ))
            .on_click(cx.listener(move |this, _, _, cx| this.seek_ms(ms, cx)))
            .into_any_element()
    }

    fn ask_turn(&self, t: &Theme, i: usize, turn: &Turn, cx: &mut Context<Self>) -> AnyElement {
        let mut col = div()
            .id(SharedString::from(format!("re-ask-turn-{i}")))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(type_scale::UI))
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(turn.question.clone())),
            );
        match &turn.state {
            AskState::Idle => {}
            AskState::Asking(_) => {
                col = col.child(
                    div()
                        .id(SharedString::from(format!("re-ask-working-{i}")))
                        .role(Role::Status)
                        .child(caption(t, tr!("Reading this recording\u{2026}"))),
                );
            }
            AskState::Failed { reason, text } => {
                let needs_setup = matches!(
                    reason.as_deref(),
                    Some("ask_library_off" | "no_text_model" | "no_embedding_model")
                );
                let app = self.app.clone();
                col = col
                    .child(
                        div()
                            .id(SharedString::from(format!("re-ask-failed-{i}")))
                            .role(Role::Alert)
                            .text_size(px(type_scale::UI))
                            .text_color(rgba_of(t.warning))
                            .child(SharedString::from(text.clone())),
                    )
                    .children(needs_setup.then(|| {
                        small_button(t, "re-ask-open-ai", &tr!("Open AI models")).on_click(
                            cx.listener(move |_, _, _, cx| app::set_route(&app, Route::Ai, cx)),
                        )
                    }));
            }
            AskState::Answered(a) => {
                if a.found {
                    col = col.child(
                        div()
                            .id(SharedString::from(format!("re-ask-answer-{i}")))
                            .role(Role::Status)
                            .text_size(px(type_scale::BODY))
                            .child(SharedString::from(a.plain_text())),
                    );
                    if !a.citations.is_empty() {
                        col =
                            col.child(
                                div().flex().flex_col().gap(px(6.)).children(
                                    a.citations.iter().map(|c| self.ask_source(t, c, cx)),
                                ),
                            );
                    }
                    if a.dropped > 0 {
                        col = col.child(caption(
                            t,
                            tr!(
                                "{n} statement(s) were left out because their source did not check out.",
                                n = a.dropped
                            ),
                        ));
                    }
                } else {
                    col = col.child(
                        div()
                            .id(SharedString::from(format!("re-ask-notfound-{i}")))
                            .role(Role::Status)
                            .text_size(px(type_scale::BODY))
                            .child(tr!("Not found in this recording")),
                    );
                }
            }
        }
        col.into_any_element()
    }

    /// The Ask tab's panel.
    pub(super) fn ask_panel(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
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
        body.push(preview_label::label(
            t,
            preview_label::Size::S,
            PreviewFeature::AskLibrary,
            None,
            Some(self.app.clone()),
        ));
        if !ready {
            // Off, or the search model is missing: say which, with the one button.
            let app = self.app.clone();
            let line = if status.enabled {
                tr!("Search needs its model. Download the search model in AI models, then ask.")
            } else {
                tr!("Ask your recordings is off. Turn it on in AI models.")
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
        } else if self.ask.turns.is_empty() {
            body.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(caption(
                        t,
                        tr!("Answers come only from this recording\u{2019}s transcript, with a time for every point. Nothing leaves this computer."),
                    ))
                    .children(starters().into_iter().enumerate().map(|(i, q)| {
                        let q2 = q.clone();
                        small_button(t, SharedString::from(format!("re-ask-starter-{i}")), &q)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.ask_here(q2.clone(), cx)
                            }))
                    }))
                    .into_any_element(),
            );
        } else {
            for (i, turn) in self.ask.turns.iter().enumerate() {
                body.push(self.ask_turn(t, i, turn, cx));
            }
        }
        let input = self.ask.input.clone();
        let send = button_with_icon(
            t,
            "re-ask-go",
            tr_ctx!("button", "Ask"),
            ButtonKind::Primary,
            Some("sparkles"),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            let q = this.ask.input.read(cx).text().to_owned();
            this.ask_here(q, cx);
        }));
        let foot = if ready && !busy {
            vec![
                div().flex_1().min_w(px(0.)).child(input).into_any_element(),
                send.into_any_element(),
            ]
        } else {
            Vec::new()
        };
        panel(
            t,
            Inspector::Ask,
            tr!("Questions about this recording"),
            body,
            foot,
        )
    }
}
