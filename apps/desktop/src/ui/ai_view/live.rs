//! The "Fast live transcript" section of the AI page (N1): the recognizers of the fast engine,
//! each with its size, Download (names the size; the daemon asks for a confirmation with the
//! licence and the folder), progress and Remove. A child of `ai_view` so it can use the page's
//! pieces; the buttons' work is in `ui::ai_live`.

use gpui::{div, prelude::*, px, AnyElement, Context, Role, SharedString};

use cm_i18n::{tr, tr_ctx};

use super::voice::section_title;
use super::AiPage;
use crate::theme::Theme;
use crate::ui::ai_live as ops;
use crate::ui::components::{button_with_icon, card, ButtonKind};
use crate::ui::settings::widgets::{caption, small_button};

/// The name of a recognizer in the app's language (the daemon's label is English).
fn row_label(id: &str, fallback: &str) -> String {
    match id {
        "vi" => tr!("Vietnamese"),
        "en-es-it-pt" => tr!("English, Spanish, Italian, Portuguese"),
        _ => fallback.to_owned(),
    }
}

impl AiPage {
    pub(super) fn live_models_section(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (vm, wants_list) = {
            let m = self.app.read(cx);
            (m.live_models.clone(), !m.live_models.requested)
        };
        if wants_list {
            self.app.update(cx, |m, _| m.live_models.requested = true);
            let app = self.app.clone();
            cx.defer(move |cx| ops::refresh(&app, cx));
        }
        let mut body = div().flex().flex_col().gap(px(12.)).child(caption(
            t,
            tr!("A faster reader for the live transcript, on this computer. It reads Vietnamese, English, Spanish, Italian and Portuguese, and the live transcript goes back to the standard reader when the computer cannot keep up. Licence: Apache-2.0; trained on YODAS v3 (CC BY 3.0); Silero VAD (MIT)."),
        ));
        for row in &vm.rows {
            let id = row.id.clone();
            let mut line = div()
                .id(SharedString::from(format!("ai-live-row-{id}")))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(300.))
                        .child(SharedString::from(row_label(&row.id, &row.label))),
                );
            if vm.job_of(&id).is_some() {
                let (app, id2) = (self.app.clone(), id.clone());
                line = line.child(caption(t, tr!("Downloading\u{2026}"))).child(
                    small_button(
                        t,
                        SharedString::from(format!("ai-live-cancel-{id}")),
                        &tr!("Cancel"),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| ops::cancel_download(&app, &id2, cx))),
                );
            } else if !row.installed {
                let (app, id2) = (self.app.clone(), id.clone());
                line = line.child(
                    button_with_icon(
                        t,
                        SharedString::from(format!("ai-live-download-{id}")),
                        tr!("Download ({size} MB)", size = row.size_mb),
                        ButtonKind::Primary,
                        Some("download"),
                    )
                    .on_click(
                        cx.listener(move |_, _, _, cx| ops::start_download(&app, id2.clone(), cx)),
                    ),
                );
            } else {
                let (app, id2) = (self.app.clone(), id.clone());
                line = line.child(caption(t, tr!("Downloaded"))).child(
                    small_button(
                        t,
                        SharedString::from(format!("ai-live-remove-{id}")),
                        &tr_ctx!("speech model", "Remove"),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| ops::remove(&app, id2.clone(), cx))),
                );
            }
            body = body.child(line);
        }
        if let Some(note) = &vm.note {
            body = body.child(caption(t, SharedString::from(note.clone())));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(section_title(
                t,
                tr!("Fast live transcript"),
                tr!("Reads while you record"),
            ))
            .child(
                card(t)
                    .id("ai-live-models")
                    .role(Role::Group)
                    .aria_label(SharedString::from(tr!("Fast live transcript")))
                    .p(px(16.))
                    .child(body),
            )
            .into_any_element()
    }
}
