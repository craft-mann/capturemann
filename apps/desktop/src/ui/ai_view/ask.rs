//! The "Ask your recordings" section of the AI page (ASK-1, ASK-4): the switch, what the index
//! is doing, the search model's download and removal, and the way into the Ask page. A child of
//! `ai_view` so it can use the page's pieces; the words and rules are in `crate::ai::ask` and
//! the buttons' work in `ui::ai_ask`.

use gpui::{div, prelude::*, px, AnyElement, Context, Role, SharedString};

use cm_i18n::tr;

use super::voice::section_title;
use super::AiPage;
use crate::theme::Theme;
use crate::ui::ai_ask as ops;
use crate::ui::app::{self, Route};
use crate::ui::components::{button_with_icon, card, switch, ButtonKind};
use crate::ui::preview_label::{self, PreviewFeature};
use crate::ui::settings::widgets::{caption, small_button};

/// The size the Download button names (the search model is about 635 MB).
const MODEL_MB: u32 = 635;

impl AiPage {
    pub(super) fn ask_section(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (vm, wants_status) = {
            let m = self.app.read(cx);
            (m.ask.clone(), !m.ask.requested)
        };
        if wants_status {
            self.app.update(cx, |m, _| m.ask.requested = true);
            let app = self.app.clone();
            cx.defer(move |cx| ops::refresh_status(&app, cx));
        }
        let s = &vm.status;
        let on = s.enabled;
        let app = self.app.clone();
        let switch = switch(t, "ai-ask-library", tr!("Ask your recordings"), on, true)
            .on_click(cx.listener(move |_, _, _, cx| ops::set_enabled(&app, !on, cx)));
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(switch)
                            .child(preview_label::label(
                                t,
                                preview_label::Size::S,
                                PreviewFeature::AskLibrary,
                                None,
                                Some(self.app.clone()),
                            )),
                    ),
            )
            .child(caption(
                t,
                tr!("Ask a question and get an answer from your transcripts, with the moment of each statement. Everything runs on this computer."),
            ))
            .child(
                div()
                    .id("ai-ask-status")
                    .role(Role::Status)
                    .child(caption(t, s.line())),
            );
        // The search model: download (names the size), progress, remove.
        let mut row = div().flex().flex_wrap().items_center().gap(px(8.));
        if vm.download_job.is_some() {
            let app = self.app.clone();
            row = row
                .child(caption(t, tr!("Downloading the search model\u{2026}")))
                .child(
                    small_button(t, "ai-ask-cancel", &tr!("Cancel"))
                        .on_click(cx.listener(move |_, _, _, cx| ops::cancel_download(&app, cx))),
                );
        } else if !s.model_installed {
            let app = self.app.clone();
            row = row.child(
                button_with_icon(
                    t,
                    "ai-ask-download",
                    tr!("Download the search model ({size} MB)", size = MODEL_MB),
                    ButtonKind::Primary,
                    Some("download"),
                )
                .on_click(cx.listener(move |_, _, _, cx| ops::start_download(&app, cx))),
            );
        } else {
            let (app, app2) = (self.app.clone(), self.app.clone());
            if s.ready() {
                row = row.child(
                    button_with_icon(
                        t,
                        "ai-ask-open",
                        tr!("Ask a question"),
                        ButtonKind::Primary,
                        Some("sparkles"),
                    )
                    .on_click(
                        cx.listener(move |_, _, _, cx| app::set_route(&app2, Route::Ask, cx)),
                    ),
                );
            }
            row = row.child(
                small_button(t, "ai-ask-remove", &tr!("Remove the search model"))
                    .on_click(cx.listener(move |_, _, _, cx| ops::remove_model(&app, cx))),
            );
        }
        body = body.child(row);
        if let Some(note) = &vm.download_note {
            body = body.child(caption(t, SharedString::from(note.clone())));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(section_title(
                t,
                tr!("Ask your recordings"),
                tr!("Questions across your transcripts"),
            ))
            .child(
                card(t)
                    .id("ai-ask")
                    .role(Role::Group)
                    .aria_label(SharedString::from(tr!("Ask your recordings")))
                    .p(px(16.))
                    .child(body),
            )
            .into_any_element()
    }
}
