//! The live transcript on the audio HUD (VOC-3, boards L1 and L2): the Live button, the panel,
//! the window growing for it, and the poll that feeds it. What it shows is decided in
//! `recording::live_panel`.

use std::time::{Duration, Instant};

use cm_i18n::{tr, tr_ctx, trn};
use gpui::{
    div, prelude::*, px, AnyElement, Context, FontWeight, MouseButton, Role, SharedString, Task,
    Window,
};
use serde_json::json;

use super::{hud_button_with, HudView, FILL};
use crate::recording::geometry::{self, resize_hud};
use crate::recording::hud_layout;
use crate::recording::live_panel::{self, Body, Line, Status};
use crate::theme::{scale, type_scale, Theme};
use crate::ui::components::{button, dot, icon, shrink_text, ButtonKind};
use crate::ui::paint::{rgba_of, TextExt};
use crate::ui::preview_label::{self, PreviewFeature};
use crate::ui::recording as rec;

/// How often the lines are asked for. A phrase is read well within this.
const POLL: Duration = Duration::from_millis(500);
/// How many polls between two looks at the power source.
const BATTERY_EVERY: u32 = 20;

fn live_icon() -> &'static str {
    "captions"
}

/// Asks for the lines while an audio recording runs. Ends with the view.
pub(super) fn follow(window: &mut Window, cx: &mut Context<HudView>) -> Task<()> {
    cx.spawn_in(window, async move |this, cx| {
        let mut polls = 0u32;
        let mut on_battery = false;
        loop {
            cx.background_executor().timer(POLL).await;
            let Ok(asked) = this.update(cx, |this, cx| {
                let hud = &this.rec.read(cx).hud;
                let id = hud.is_audio().then(|| hud.recording_id.clone()).flatten();
                id.map(|id| (id, this.app.read(cx).backend.clone()))
            }) else {
                break;
            };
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
                    if this.live.update(answer, on_battery, Instant::now()) {
                        this.fit_window(window, cx);
                        cx.notify();
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
}

impl HudView {
    /// Whether the panel is on screen: open, with a button, and the bar not collapsed.
    pub(super) fn panel_wanted(&self) -> bool {
        self.live.open && self.live.has_button() && !self.collapsed
    }

    pub(super) fn bar_w(&self, cx: &Context<Self>) -> f64 {
        let (audio, agent) = self.bar_kind(cx);
        hud_layout::bar_width_live(
            audio,
            self.collapsed,
            agent.as_deref(),
            self.live.has_button(),
        )
    }

    /// The strip and the bar of the window as it is now, whatever the panel does.
    pub(super) fn bar_window(&self, now: &geometry::Rect) -> geometry::Rect {
        match self.panel_above {
            Some(above) => live_panel::closed_rect(now, above),
            None => *now,
        }
    }

    /// Gives the window the width of the bar and the room of the panel. The bar stays where it
    /// is: the panel grows above it, or below when it is near the top.
    pub(super) fn fit_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((x, y, w, h)) = crate::platform_window::frame(window) else {
            return;
        };
        let now = geometry::Rect::new(x, y, w, h);
        let closed = self.bar_window(&now);
        let Some(display) = self.home_display(&closed, cx) else {
            return;
        };
        let bounds = rec::hud_bounds(&display);
        let width = self.bar_w(cx);
        let bar = if (width - closed.w).abs() > 0.5 {
            resize_hud(&closed, width, &bounds)
        } else {
            closed
        };
        let (to, above) = if self.panel_wanted() {
            let (open, above) = live_panel::open_rect(&bar, &bounds);
            (open, Some(above))
        } else {
            (bar, None)
        };
        self.panel_above = above;
        if (to.x - now.x).abs() > 0.5
            || (to.y - now.y).abs() > 0.5
            || (to.w - now.w).abs() > 0.5
            || (to.h - now.h).abs() > 0.5
        {
            Self::move_window(window, to, cx);
        }
    }

    fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.live.open = !self.live.open;
        self.hint = None;
        self.fit_window(window, cx);
        cx.notify();
    }

    pub(super) fn live_button(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let open = self.live.open;
        let label = if open {
            tr!("Hide live transcript")
        } else {
            tr!("Show live transcript")
        };
        hud_button_with(t, "hud-live", &label, open, true, t.raised)
            .aria_expanded(open)
            .w(px(live_panel::LIVE_BUTTON_W as f32))
            .gap(px(6.))
            .text_size(px(13.))
            .text_color(rgba_of(t.text))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_panel(window, cx)))
            .child(icon(live_icon(), 18., t.text))
            .child(tr_ctx!("recording hud", "Live"))
            .child(dot(
                if self.live.reading() {
                    t.success
                } else {
                    t.mist
                },
                6.,
            ))
            .into_any_element()
    }

    /// The panel, as wide as the bar.
    pub(super) fn live_panel_view(
        &self,
        t: &Theme,
        paused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (pill_text, pill_dot) = match self.live.status(paused) {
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
            );

        let body = div().flex_1().min_h_0().flex().flex_col().gap(px(2.));
        let body = match self.live.body() {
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
                                    let id = this.rec.read(cx).hud.recording_id.clone();
                                    let app = this.app.clone();
                                    if let Some(id) = id {
                                        cx.defer(move |cx| rec::wait_until_stop(&app, id, cx));
                                    }
                                })),
                        )
                        .child(
                            panel_button(t, "hud-live-keep", tr!("Keep reading"), ButtonKind::Secondary)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.live.keep_reading();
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
                            let app = this.app.clone();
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
                    .map(|(i, l)| self.line_row(t, i, l, cx))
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
                body.children(rows).child(div().flex_1()).child(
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
            .w(px(self.bar_w(cx) as f32))
            .h(px(live_panel::PANEL_H as f32))
            .flex_none()
            .p(px(hud_layout::PAD as f32))
            .flex()
            .flex_col()
            .gap(px(4.))
            .rounded(px(scale::RADIUS_XL))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(FILL))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .into_any_element()
    }

    /// One line: a button that adds a marker at its time (AC5); once marked, Undo takes it back.
    fn line_row(&self, t: &Theme, i: usize, line: &Line, cx: &mut Context<Self>) -> AnyElement {
        let marked = self.live.is_marked(line);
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
            .h(px(44.))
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
                    panel_button(t, ("hud-live-undo", i), tr!("Undo"), ButtonKind::Secondary)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.live.set_marked(at_ms, false);
                            cx.notify();
                            let app = this.app.clone();
                            cx.defer(move |cx| rec::mark_line(&app, at_ms, true, cx));
                        })),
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
                    this.live.set_marked(at_ms, true);
                    cx.notify();
                    let app = this.app.clone();
                    cx.defer(move |cx| rec::mark_line(&app, at_ms, false, cx));
                }))
                .into_any_element()
        }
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
        .flex_1()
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
