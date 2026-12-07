//! The live transcript panel (VOC-3, boards L1 and L2) and the poll that feeds it, shared by the
//! floating HUD and, on Linux, the recording banner. What it shows is decided in
//! `recording::live_panel`.

use std::time::{Duration, Instant};

use cm_i18n::{tr, tr_ctx, trn};
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FontWeight, MouseButton, Role, SharedString,
    Task, Window,
};
use serde_json::json;

use crate::recording::hud_layout;
use crate::recording::live_panel::{self, Body, Line, LivePanel, Status};
use crate::recording::model::Phase;
use crate::theme::{scale, type_scale, Color, Theme};
use crate::ui::app::AppModel;
use crate::ui::components::{button, dot, icon, shrink_text, ButtonKind};
use crate::ui::paint::{rgba_of, TextExt};
use crate::ui::preview_label::{self, PreviewFeature};
use crate::ui::recording::{self as rec, RecState};

/// How often the lines are asked for. A phrase is read well within this.
const POLL: Duration = Duration::from_millis(500);
/// How many polls between two looks at the power source.
const BATTERY_EVERY: u32 = 20;

/// A view that shows the panel.
pub(super) trait LiveHost: Sized + 'static {
    fn live(&self) -> &LivePanel;
    fn live_mut(&mut self) -> &mut LivePanel;
    fn app(&self) -> Entity<AppModel>;
    fn rec(&self) -> Entity<RecState>;
    /// The button or the panel appeared, left or changed.
    fn live_changed(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

/// How the panel sits where it is.
#[derive(Debug, Clone, Copy)]
pub(super) struct Look {
    pub fill: Color,
    /// In the HUD's own window: its width and a fixed height, so the window does not jump.
    /// `None`: inside a page, as wide as there is and only as high as its lines.
    pub window: Option<f32>,
}

impl Look {
    fn row_height(self) -> f32 {
        if self.window.is_some() {
            44.
        } else {
            32.
        }
    }
}

pub(super) fn live_icon() -> &'static str {
    "captions"
}

/// Asks for the lines while an audio recording runs. Ends with the view.
pub(super) fn follow<H: LiveHost>(window: &mut Window, cx: &mut Context<H>) -> Task<()> {
    cx.spawn_in(window, async move |this, cx| {
        let mut polls = 0u32;
        // The recording the panel's state belongs to.
        let mut shown: Option<String> = None;
        let mut on_battery = false;
        loop {
            cx.background_executor().timer(POLL).await;
            let Ok(asked) = this.update(cx, |this, cx| {
                let rec = this.rec();
                let hud = &rec.read(cx).hud;
                let running = hud.is_audio()
                    && matches!(
                        hud.phase,
                        Phase::Recording | Phase::Paused | Phase::Resuming
                    );
                let id = running.then(|| hud.recording_id.clone()).flatten();
                id.map(|id| (id, this.app().read(cx).backend.clone()))
            }) else {
                break;
            };
            // Another recording, or none: nothing of the last one stays.
            let id_now = asked.as_ref().map(|(id, _)| id.clone());
            if id_now != shown {
                shown = id_now;
                if this
                    .update_in(cx, |this, window, cx| {
                        *this.live_mut() = LivePanel::default();
                        this.live_changed(window, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
            let Some((id, backend)) = asked else {
                continue;
            };
            let Some(daemon) = backend.daemon.clone() else {
                continue;
            };
            let look_at_power = polls.is_multiple_of(BATTERY_EVERY);
            polls = polls.wrapping_add(1);
            let got = backend
                .rt
                .spawn(async move {
                    let answer = crate::backend::Backend::call(
                        &daemon,
                        "get_live_transcript",
                        json!({ "recording_id": id }),
                    )
                    .await;
                    // Reading the power source can start a program: off the UI thread.
                    let power = if look_at_power {
                        tokio::task::spawn_blocking(cm_platform::power::on_battery)
                            .await
                            .ok()
                    } else {
                        None
                    };
                    (answer, power)
                })
                .await;
            let Ok((Ok(answer), power)) = got else {
                continue;
            };
            on_battery = power.unwrap_or(on_battery);
            if this
                .update_in(cx, |this, window, cx| {
                    let answer = live_panel::parse(&answer);
                    if this.live_mut().update(answer, on_battery, Instant::now()) {
                        this.live_changed(window, cx);
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
}

/// The panel: a header, the last lines or why there are none, and a footer.
pub(super) fn panel<H: LiveHost>(
    host: &H,
    t: &Theme,
    look: Look,
    paused: bool,
    cx: &mut Context<H>,
) -> AnyElement {
    let (pill_text, pill_dot) = match host.live().status(paused) {
        Status::Live => (tr_ctx!("recording hud", "Live"), t.success),
        Status::OnBattery => (tr_ctx!("recording hud", "On battery"), t.warning),
        Status::Behind => (tr_ctx!("recording hud", "Behind"), t.warning),
        Status::Paused => (tr_ctx!("recording hud", "Paused"), t.mist),
        Status::NotReading => (tr_ctx!("recording hud", "Not reading"), t.mist),
    };
    let header = div()
        .h(px(32.))
        .flex_none()
        .px(px(4.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .id("hud-live-status")
                .role(Role::Status)
                .aria_label(SharedString::from(pill_text.clone()))
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(9.))
                .h(px(22.))
                .rounded(px(scale::RADIUS_PILL))
                .border_1()
                .border_color(rgba_of(t.line))
                .text_size(px(type_scale::CAPTION))
                .child(dot(pill_dot, 6.))
                .child(shrink_text(pill_text)),
        )
        .child(preview_label::label(
            t,
            preview_label::Size::S,
            PreviewFeature::LiveTranscript,
            None,
            None,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(type_scale::CAPTION))
                .text_color(rgba_of(t.mist))
                .child(tr!("Microphone only")),
        )
        .child(
            panel_button(
                t,
                "hud-live-feedback",
                tr!("Send feedback"),
                ButtonKind::Secondary,
            )
            .on_click(|_, _, cx| {
                cx.defer(|cx| preview_label::send_feedback(PreviewFeature::LiveTranscript, cx));
            }),
        )
        .children(look.window.is_none().then(|| {
            panel_button(t, "hud-live-hide", tr!("Hide"), ButtonKind::Ghost).on_click(cx.listener(
                |this: &mut H, _, window, cx| {
                    this.live_mut().open = false;
                    this.live_changed(window, cx);
                },
            ))
        }));

    let fixed = look.window.is_some();
    // A growing body would collapse inside a panel that is only as high as its content.
    let body = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .when(fixed, |d| d.flex_1().min_h_0());
    let body = match host.live().body() {
            Body::Listening => body.child(note(
                t,
                tr!("Listening. Lines appear after each pause."),
                Some(tr!(
                    "With a headset, the other people on a call are not heard by the microphone and are not shown."
                )),
            )),
            Body::Battery => body
                .child(note(
                    t,
                    tr!("Reading while you record uses more power. The recording is not affected either way."),
                    None,
                ))
                .child(
                    centered_row()
                        .child(
                            panel_button(t, "hud-live-wait", tr!("Wait until Stop"), ButtonKind::Primary)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let id = this.rec().read(cx).hud.recording_id.clone();
                                    let app = this.app();
                                    if let Some(id) = id {
                                        cx.defer(move |cx| rec::wait_until_stop(&app, id, cx));
                                    }
                                })),
                        )
                        .child(
                            panel_button(t, "hud-live-keep", tr!("Keep reading"), ButtonKind::Secondary)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.live_mut().keep_reading();
                                    cx.notify();
                                })),
                        ),
                ),
            Body::NoModel => body
                .child(note(
                    t,
                    tr!("The live transcript needs the base or small speech model. This recording is not affected."),
                    None,
                ))
                .child(centered_row().child(
                    panel_button(t, "hud-live-models", tr!("Open AI models"), ButtonKind::Secondary)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let app = this.app();
                            cx.defer(move |cx| rec::open_ai_models(&app, cx));
                        })),
                )),
            Body::Waiting => body.child(note(
                t,
                tr!("The transcript will be made after you stop."),
                None,
            )),
            Body::Lines { lines, dropped } => {
                let rows: Vec<AnyElement> = lines
                    .iter()
                    .enumerate()
                    .map(|(i, l)| line_row(host, t, look, i, l, cx))
                    .collect();
                let (footer, color) = if dropped > 0 {
                    (
                        trn!(
                            "{n} phrase left out to protect the recording. The transcript after Stop has it.",
                            "{n} phrases left out to protect the recording. The transcript after Stop has them.",
                            dropped as usize
                        ),
                        t.warning,
                    )
                } else {
                    (
                        tr!("A draft. The transcript made after you stop replaces it."),
                        t.mist,
                    )
                };
                body.children(rows).when(fixed, |d| d.child(div().flex_1())).child(
                    div()
                        .px(px(8.))
                        .truncate()
                        .text_size(px(type_scale::CAPTION))
                        .text_color(rgba_of(color))
                        .child(SharedString::from(footer)),
                )
            }
        };

    div()
        .id("hud-live-panel")
        .role(Role::Group)
        .aria_label(tr!("Live transcript"))
        .map(|d| match look.window {
            Some(width) => d.w(px(width)).h(px(live_panel::PANEL_H as f32)),
            None => d.w_full().max_w(px(900.)).pb(px(10.)),
        })
        .flex_none()
        .p(px(hud_layout::PAD as f32))
        .flex()
        .flex_col()
        .gap(px(4.))
        .rounded(px(scale::RADIUS_XL))
        .border_1()
        .border_color(rgba_of(t.line))
        .bg(rgba_of(look.fill))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(header)
        .child(body)
        .into_any_element()
}

/// One line: a button that adds a marker at its time (AC5); once marked, Undo takes it back.
fn line_row<H: LiveHost>(
    host: &H,
    t: &Theme,
    look: Look,
    i: usize,
    line: &Line,
    cx: &mut Context<H>,
) -> AnyElement {
    let marked = host.live().is_marked(line);
    let at_ms = line.at_ms();
    let time = crate::recording::model::clock_text(at_ms);
    let name = if marked {
        tr!("Marker added at {time}", time = time.clone())
    } else {
        tr!("Add a marker at {time}", time = time.clone())
    };
    let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
    let row = div()
        .id(("hud-live-line", i))
        .h(px(look.row_height()))
        .flex_none()
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(scale::RADIUS_MD))
        .border_1()
        .border_color(gpui::transparent_black())
        .child(
            div()
                .flex_none()
                .mono()
                .tnum()
                .text_size(px(type_scale::CAPTION))
                .text_color(rgba_of(t.mist))
                .child(SharedString::from(time)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::NORMAL)
                .child(SharedString::from(line.text.clone())),
        );
    if marked {
        row.bg(rgba_of(t.raised))
            .child(icon(hud_layout::MARKER_ICON, 16., t.text))
            .child(
                panel_button(t, ("hud-live-undo", i), tr!("Undo"), ButtonKind::Secondary).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.live_mut().set_marked(at_ms, false);
                        cx.notify();
                        let app = this.app();
                        cx.defer(move |cx| rec::mark_line(&app, at_ms, true, cx));
                    }),
                ),
            )
            .into_any_element()
    } else {
        row.role(Role::Button)
            .aria_label(SharedString::from(name))
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .focus_visible(move |s| s.border_color(focus))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.live_mut().set_marked(at_ms, true);
                cx.notify();
                let app = this.app();
                cx.defer(move |cx| rec::mark_line(&app, at_ms, false, cx));
            }))
            .into_any_element()
    }
}

fn panel_button(
    t: &Theme,
    id: impl Into<gpui::ElementId>,
    label: String,
    kind: ButtonKind,
) -> gpui::Stateful<gpui::Div> {
    button(t, id, label, kind)
        .h(px(30.))
        .flex_none()
        .occlude()
        .text_size(px(type_scale::CAPTION))
}

fn centered_row() -> gpui::Div {
    div().flex().justify_center().gap(px(8.)).pb(px(12.))
}

/// A centred sentence, with a quieter second one.
fn note(t: &Theme, main: String, more: Option<String>) -> gpui::Div {
    div()
        .flex_grow(1.)
        .py(px(10.))
        .px(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .text_center()
        .child(
            div()
                .text_color(rgba_of(t.text_2))
                .child(SharedString::from(main)),
        )
        .children(more.map(|m| {
            div()
                .text_size(px(type_scale::CAPTION))
                .text_color(rgba_of(t.mist))
                .child(SharedString::from(m))
        }))
}
