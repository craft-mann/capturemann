//! The Ask page (ASK-4, `specs/features/22-ask-library.md`): one box, the answer with numbered
//! sources that open the recording at their moment, the not-found state with the nearest
//! recordings, and plain words (and one button) when something is missing. A page of the library
//! group with the shared toolbar and the Preview label.

use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Render, Role, SharedString,
    Subscription, Window,
};

use cm_i18n::{tr, tr_ctx};

use crate::ai::ask::{AnswerView, AskState, CitationView, NearestView};
use crate::theme::{scale, type_scale, Theme};
use crate::ui::ai_ask as ops;
use crate::ui::app::{self, AppModel, Route};
use crate::ui::components::{
    button_with_icon, card, crumb_link, icon, page_toolbar_tagged, ButtonKind,
};
use crate::ui::paint::rgba_of;
use crate::ui::preview_label::{self, PreviewFeature};
use crate::ui::settings::widgets::{caption, small_button};
use crate::ui::studio::ThemeGlobal;
use crate::ui::text_field::{TextField, TextFieldEvent};

pub struct AskPage {
    app: Entity<AppModel>,
    input: Entity<TextField>,
    _subs: Vec<Subscription>,
}

/// Opens recording `capture_id` with the playhead at `start_ms`.
pub fn open_moment(app: &Entity<AppModel>, capture_id: &str, start_ms: i64, cx: &mut gpui::App) {
    app.update(cx, |m, _| {
        m.open_seek = Some((capture_id.to_owned(), start_ms));
    });
    app::set_route(app, Route::RecordingEditor(capture_id.to_owned()), cx);
}

impl AskPage {
    pub fn new(app: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextField::new(
                tr!("Your question"),
                tr!("What did we decide about pricing last month?"),
                cx,
            )
            .clearable()
        });
        let subs = vec![
            cx.subscribe(&input, |this, input, ev: &TextFieldEvent, cx| {
                if let TextFieldEvent::Submitted = ev {
                    let q = input.read(cx).text().to_owned();
                    ops::ask(&this.app, q, cx);
                }
            }),
            cx.observe(&app, |_, _, cx| cx.notify()),
        ];
        AskPage {
            app,
            input,
            _subs: subs,
        }
    }

    fn sources(&self, t: &Theme, a: &AnswerView, cx: &mut Context<Self>) -> AnyElement {
        let mut col = div()
            .id("ask-sources")
            .role(Role::List)
            .aria_label(SharedString::from(tr!("Sources")))
            .flex()
            .flex_col()
            .gap(px(8.));
        for c in &a.citations {
            col = col.child(self.source_row(t, c, cx));
        }
        col.into_any_element()
    }

    fn source_row(&self, t: &Theme, c: &CitationView, cx: &mut Context<Self>) -> AnyElement {
        let (app, id, ms) = (self.app.clone(), c.capture_id.clone(), c.start_ms);
        let who = c
            .speaker
            .as_ref()
            .map(|s| format!(" \u{b7} {s}"))
            .unwrap_or_default();
        div()
            .id(SharedString::from(format!("ask-source-{}", c.n)))
            .role(Role::Button)
            .aria_label(SharedString::from(tr!(
                "Open {title} at {moment}",
                title = c.title.clone(),
                moment = c.moment()
            )))
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .p(px(10.))
            .rounded(px(scale::RADIUS_MD))
            .border_1()
            .border_color(rgba_of(t.border))
            .hover({
                let raised = rgba_of(t.raised);
                move |s| s.bg(raised)
            })
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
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
                            .child(SharedString::from(format!(
                                "{} \u{b7} {}{}",
                                c.title,
                                c.moment(),
                                who
                            ))),
                    )
                    .child(icon("play", 14., t.mist)),
            )
            .child(caption(
                t,
                SharedString::from(format!("\u{201c}{}\u{201d}", c.quote)),
            ))
            .on_click(cx.listener(move |_, _, _, cx| open_moment(&app, &id, ms, cx)))
            .into_any_element()
    }

    fn nearest(&self, t: &Theme, list: &[NearestView], cx: &mut Context<Self>) -> AnyElement {
        let mut col = div().flex().flex_col().gap(px(6.));
        for (i, n) in list.iter().enumerate() {
            let (app, id, ms) = (self.app.clone(), n.capture_id.clone(), n.start_ms);
            col = col.child(
                small_button(
                    t,
                    SharedString::from(format!("ask-nearest-{i}")),
                    &format!("{} \u{b7} {}", n.title, crate::ai::ask::clock(n.start_ms)),
                )
                .on_click(cx.listener(move |_, _, _, cx| open_moment(&app, &id, ms, cx))),
            );
        }
        col.into_any_element()
    }

    fn result(&self, t: &Theme, state: &AskState, cx: &mut Context<Self>) -> AnyElement {
        match state {
            AskState::Idle => caption(
                t,
                tr!("Ask in your own words. The answer comes from your transcripts, on this computer, and every statement links to the moment it was said."),
            )
            .into_any_element(),
            AskState::Asking(_) => div()
                .id("ask-working")
                .role(Role::Status)
                .child(caption(t, tr!("Reading your recordings\u{2026}")))
                .into_any_element(),
            AskState::Failed { reason, text } => {
                let needs_setup = matches!(
                    reason.as_deref(),
                    Some("ask_library_off" | "no_text_model" | "no_embedding_model")
                );
                let app = self.app.clone();
                div()
                    .id("ask-failed")
                    .role(Role::Alert)
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(type_scale::UI))
                            .text_color(rgba_of(t.warning))
                            .child(SharedString::from(text.clone())),
                    )
                    .children(needs_setup.then(|| {
                        small_button(t, "ask-open-ai", &tr!("Open AI models"))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                app::set_route(&app, Route::Ai, cx)
                            }))
                    }))
                    .into_any_element()
            }
            AskState::Answered(a) => {
                let mut col = div().flex().flex_col().gap(px(14.));
                if a.found {
                    col = col
                        .child(
                            div()
                                .id("ask-answer")
                                .role(Role::Status)
                                .text_size(px(type_scale::BODY))
                                .child(SharedString::from(a.plain_text())),
                        )
                        .child(self.sources(t, a, cx));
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
                            .id("ask-not-found")
                            .role(Role::Status)
                            .text_size(px(type_scale::BODY))
                            .child(tr!("Not found in your recordings")),
                    );
                    if !a.nearest.is_empty() {
                        col = col
                            .child(caption(t, tr!("The closest recordings:")))
                            .child(self.nearest(t, &a.nearest, cx));
                    }
                }
                col.into_any_element()
            }
        }
    }
}

impl Render for AskPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.global::<ThemeGlobal>().0;
        let (state, status) = {
            let m = self.app.read(cx);
            (m.ask.state.clone(), m.ask.status.clone())
        };
        // The first look at this page reads the status (the AI page does the same).
        if !self.app.read(cx).ask.requested {
            self.app.update(cx, |m, _| m.ask.requested = true);
            let app = self.app.clone();
            cx.defer(move |cx| ops::refresh_status(&app, cx));
        }
        let (app_back, app_ask) = (self.app.clone(), self.app.clone());
        let input = self.input.clone();
        let asking = matches!(state, AskState::Asking(_));
        let toolbar = page_toolbar_tagged(
            &t,
            "ask-toolbar",
            tr!("Ask your recordings"),
            crumb_link(
                &t,
                "ask-crumb",
                tr_ctx!("breadcrumb", "Library /"),
                tr!("Back to the library"),
            )
            .on_click(
                cx.listener(move |_, _, _, cx| app::set_route(&app_back, Route::Library, cx)),
            ),
            SharedString::from(tr_ctx!("page title", "Ask your recordings")),
            Some(preview_label::label(
                &t,
                preview_label::Size::M,
                PreviewFeature::AskLibrary,
                None,
                Some(self.app.clone()),
            )),
            Vec::new(),
        );
        let ask_button = button_with_icon(
            &t,
            "ask-go",
            tr!("Ask"),
            ButtonKind::Primary,
            Some("sparkles"),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            let q = this.input.read(cx).text().to_owned();
            ops::ask(&app_ask, q, cx);
        }));
        div()
            .id("ask-page")
            .size_full()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(
                div().id("ask-body").flex_1().overflow_y_scroll().child(
                    div()
                        .max_w(px(760.))
                        .mx_auto()
                        .px(px(24.))
                        .py(px(28.))
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(div().flex_1().min_w(px(0.)).child(input))
                                .child(ask_button),
                        )
                        .children((!status.ready() && !asking).then(|| caption(&t, status.line())))
                        .child(card(&t).p(px(18.)).child(self.result(&t, &state, cx))),
                ),
            )
    }
}
