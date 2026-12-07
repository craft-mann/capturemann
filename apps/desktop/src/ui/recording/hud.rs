//! The recording HUD (DESIGN 5.2, REC-5): a floating bar, radius 16, padding 6, gap 6, 44 px
//! buttons with radius 11. Order: Stop, timer, divider, Pause, Mic (five-bar meter), Webcam, Draw
//! (disabled), divider, Restart, Discard (Restart sits just left of Discard, decision OD-4).
//!
//! The window is the bar under a 36 px transparent strip that carries the agent chip, the health
//! chip and the hover hint (tooltips would be clipped by a window this small). It opens without
//! taking focus from the app being recorded (a non-activating panel; a click on it makes it key,
//! after which Tab reaches the buttons), is always on top and draggable, and is excluded from
//! capture. During the 60 fps self-test (REC-3) it shrinks to Stop and a "Testing 60 fps" chip. Dragging uses the native window move; after the drag settles the bar
//! snaps to an edge and its position is remembered per display (REC-5.AC4).
//!
//! The bar's background and the timer are the grip (a press on a button never starts a drag).
//! The last button collapses the bar to Stop, the timer and Pause, and expands it again
//! (REC-5.AC16); the state is remembered in `recording.hud_collapsed`. Once a second the HUD
//! checks that it still sits wholly on a connected display and goes back to its place on one when
//! a display was removed or rearranged (REC-5.AC17).

mod live;

use std::time::{Duration, Instant};

use cm_i18n::{tr, tr_ctx};
use gpui::{
    div, prelude::*, px, Context, Entity, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    Render, Role, SharedString, Subscription, Task, Window,
};

use crate::recording::drag::DragState;
use crate::recording::geometry::{self, hud_fully_visible, resize_hud, snap_hud};
use crate::recording::hud_layout::{self, HudControl, HudItem};
use crate::recording::live_panel::{self, LivePanel};
use crate::recording::model::{mic_bars, Health, Phase};
use crate::shortcuts::ShortcutAction;
use crate::theme::{scale, type_scale, Color, Theme};
use crate::ui::app::AppModel;
use crate::ui::components::{dot, ellipsis_text, icon, keycaps};
use crate::ui::kit::{pill, Tone};
use crate::ui::paint::{rgba_of, ui_features, TextExt, UI_FONT};
use crate::ui::recording::{self as rec, live_view, RecState, HUD_BAR};
use crate::ui::text_field::{TextField, TextFieldEvent};

/// HUD fill: `rgba(17,17,19,0.96)` (the kit; no blur, DESIGN 4 native caveat).
const FILL: Color = crate::theme::derived::HUD_FILL;
/// How long after the last move the HUD settles and snaps.
const SETTLE: Duration = Duration::from_millis(300);
/// How often the HUD checks that it is still on a connected display (REC-5.AC17).
const DISPLAY_WATCH: Duration = Duration::from_secs(1);

/// The hover hint of a HUD control. Kept as an id and turned into text when the strip is drawn,
/// so a language switch changes it with the rest of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HudHint {
    CancelTest,
    Stop,
    Resume,
    Pause,
    MicMute,
    MicUnmute,
    MicOff,
    WebcamOff,
    HideBubble,
    ShowBubble,
    Draw,
    Restart,
    Discard,
    Marker,
    Collapse,
    Expand,
}

impl HudHint {
    fn text(self) -> String {
        match self {
            HudHint::CancelTest => tr!("Cancel the 60 fps test"),
            HudHint::Stop => tr!("Stop recording"),
            HudHint::Resume => tr_ctx!("recording hud", "Resume"),
            HudHint::Pause => tr_ctx!("recording hud", "Pause"),
            HudHint::MicMute => tr!("Mute microphone"),
            HudHint::MicUnmute => tr!("Unmute microphone"),
            HudHint::MicOff => tr!("Microphone is off for this recording"),
            HudHint::WebcamOff => tr!("Webcam off for this recording"),
            HudHint::HideBubble => tr!("Hide webcam bubble"),
            HudHint::ShowBubble => tr!("Show webcam bubble"),
            HudHint::Draw => tr!("Draw \u{2014} Coming soon"),
            HudHint::Restart => tr!("Restart \u{2014} discard this take and start over"),
            HudHint::Discard => tr!("Discard this take"),
            HudHint::Marker => tr!("Mark this moment"),
            HudHint::Collapse => hud_layout::collapse_label(false),
            HudHint::Expand => hud_layout::collapse_label(true),
        }
    }
}

/// The text of every HUD hover hint (for the pseudo-locale net in `i18n_net_tests`).
#[cfg(test)]
pub(crate) fn all_hints() -> Vec<String> {
    use HudHint::*;
    [
        CancelTest, Stop, Resume, Pause, MicMute, MicUnmute, MicOff, WebcamOff, HideBubble,
        ShowBubble, Draw, Restart, Discard, Marker, Collapse, Expand,
    ]
    .into_iter()
    .map(HudHint::text)
    .collect()
}

pub struct HudView {
    app: Entity<AppModel>,
    rec: Entity<RecState>,
    hint: Option<(HudHint, Vec<String>)>,
    /// The user started a drag; the next settled move is theirs (and is remembered).
    drag: DragState,
    settle: Option<Task<()>>,
    /// The audio HUD's "Add a label (optional)" field after a marker (VOC-1, board V2).
    label: Entity<TextField>,
    /// The key focus of the bar: `M` adds a marker while the HUD is focused.
    focus: FocusHandle,
    /// The marker whose prompt the field was last cleared for.
    prompt_for: Option<i64>,
    /// The bar is the short one (REC-5.AC16); read from `recording.hud_collapsed` at open.
    collapsed: bool,
    _subs: Vec<Subscription>,
    /// The once-a-second display check (REC-5.AC17).
    _watch: Task<()>,
    /// The live transcript (VOC-3) and, while its panel is on screen, whether it is above the bar.
    live: LivePanel,
    panel_above: Option<bool>,
    /// X11 drag in progress: the pointer and the window corner where it began (root pixels).
    x11_drag: Option<(f64, f64, i32, i32)>,
    _live: Task<()>,
}

impl HudView {
    pub fn new(
        app: Entity<AppModel>,
        rec: Entity<RecState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let label = cx.new(|cx| {
            TextField::new(tr!("Marker label"), tr!("Add a label (optional)"), cx)
                .without_icon()
                .height(26.)
        });
        let subs = vec![
            cx.observe(&rec, |this, rec, cx| {
                // A new marker prompt starts with an empty field.
                let prompt = rec.read(cx).hud.marker_prompt.map(|p| p.at_ms);
                if prompt != this.prompt_for {
                    this.prompt_for = prompt;
                    this.label.update(cx, |f, cx| f.clear(cx));
                }
                cx.notify()
            }),
            cx.observe_window_bounds(window, |this, window, cx| this.moved(window, cx)),
            cx.subscribe(&label, |this, field, ev: &TextFieldEvent, cx| match ev {
                TextFieldEvent::Submitted => {
                    let text = field.read(cx).text().to_owned();
                    let at = this.rec.read(cx).hud.marker_prompt.map(|p| p.at_ms);
                    let app = this.app.clone();
                    cx.defer(move |cx| {
                        if let Some(at) = at {
                            rec::label_marker(&app, at, &text, cx);
                        }
                        rec::close_marker_prompt(&app, cx);
                    });
                }
                TextFieldEvent::Escaped => {
                    let app = this.app.clone();
                    cx.defer(move |cx| rec::close_marker_prompt(&app, cx));
                }
                TextFieldEvent::Changed(_) => {}
            }),
        ];
        let watch = cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(DISPLAY_WATCH).await;
            if this
                .update_in(cx, |this, window, cx| this.keep_on_screen(window, cx))
                .is_err()
            {
                break;
            }
        });
        let collapsed = rec::hud_collapsed(&app, cx);
        HudView {
            app,
            rec,
            hint: None,
            drag: DragState::default(),
            settle: None,
            label,
            focus: cx.focus_handle(),
            prompt_for: None,
            collapsed,
            _subs: subs,
            _watch: watch,
            live: LivePanel::default(),
            panel_above: None,
            x11_drag: None,
            _live: live_view::follow(window, cx),
        }
    }

    /// The display the HUD belongs to, as it is now: the recorded one (exact where point
    /// rectangles overlap) while it is connected, else the one holding `hud`.
    fn home_display(&self, hud: &geometry::Rect, cx: &Context<Self>) -> Option<geometry::Rect> {
        let recorded = self.rec.read(cx).display.map(|d| d.0);
        recorded
            .and_then(|id| rec::displays(cx).into_iter().find(|d| d.0 == id))
            .or_else(|| rec::display_for(cx, hud))
            .map(|d| d.1)
    }

    /// The bar's kind: audio or screen, and the agent that started the take.
    fn bar_kind(&self, cx: &Context<Self>) -> (bool, Option<String>) {
        let hud = &self.rec.read(cx).hud;
        (
            hud.is_audio(),
            hud.started_by_agent().map(|(client, _)| client.to_owned()),
        )
    }

    /// Where the window is, where the system says (not on Wayland).
    pub(super) fn window_frame(window: &Window) -> Option<geometry::Rect> {
        crate::platform_window::frame(window)
            .or_else(|| crate::platform_window::x11_frame(window))
            .map(|(x, y, w, h)| geometry::Rect::new(x, y, w, h))
    }

    /// Moves the window to `to` from a task: moving sends WM_WINDOWPOSCHANGED to GPUI
    /// synchronously on Windows, so not inside this window update (see `NativeWindow`). Linux has
    /// no such handle: X11 moves the window through the server, and the size changes in place (on
    /// Wayland the size is all an app can set).
    fn move_window(window: &mut Window, to: geometry::Rect, cx: &mut Context<Self>) {
        if let Some(n) = crate::platform_window::NativeWindow::for_frame(window) {
            cx.spawn(async move |_, _| n.set_frame(to.x, to.y, to.w, to.h))
                .detach();
            return;
        }
        let scale = f64::from(window.scale_factor()).max(0.1);
        crate::platform_window::x11_move_to(
            window,
            (to.x * scale).round() as i32,
            (to.y * scale).round() as i32,
        );
        cx.defer_in(window, move |_, window, _| {
            window.resize(gpui::size(px(to.w as f32), px(to.h as f32)));
        });
    }

    /// REC-5.AC16: collapse or expand the bar. The window takes the new width keeping the edge it
    /// was snapped to (else its centre), and the state and position are remembered.
    fn toggle_collapsed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        let collapsed = self.collapsed;
        let app = self.app.clone();
        cx.defer(move |cx| rec::remember_hud_collapsed(&app, collapsed, cx));
        // The hint under the pointer named the old action.
        self.hint = None;
        cx.notify();
        let Some(now) = Self::window_frame(window) else {
            self.fit_window(window, cx);
            return;
        };
        let now = self.bar_window(&now);
        let Some(display) = self.home_display(&now, cx) else {
            return;
        };
        let to = resize_hud(&now, self.bar_w(cx), &rec::hud_bounds(&display));
        // The panel goes with the short bar and comes back with the full one.
        self.fit_window(window, cx);
        let app = self.app.clone();
        cx.defer(move |cx| rec::remember_hud(&app, &display, &to, cx));
    }

    /// REC-5.AC17: when no connected display holds the whole HUD any more (one was unplugged or
    /// rearranged), put it back where it opens on its display: the remembered place, else the
    /// default one.
    fn keep_on_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .drag
            .is_live(Instant::now(), crate::platform_window::left_button_down())
        {
            return;
        }
        let Some(now) = Self::window_frame(window) else {
            return;
        };
        let all: Vec<geometry::Rect> = rec::displays(cx).into_iter().map(|d| d.1).collect();
        if all.is_empty() || hud_fully_visible(&now, &all) {
            return;
        }
        let Some(display) = self
            .home_display(&now, cx)
            .or_else(|| rec::pointer_display(cx).map(|d| d.1))
        else {
            return;
        };
        let (audio, agent) = self.bar_kind(cx);
        let to = rec::hud_rect_view(
            &self.app,
            &display,
            agent.as_deref(),
            audio,
            self.collapsed,
            cx,
        );
        // Back to its place as a bar; the next poll gives it the Live button and panel again.
        self.panel_above = None;
        self.live.open = false;
        Self::move_window(window, to, cx);
    }

    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let down = crate::platform_window::left_button_down();
        // Windows: the press on the grip is the system's (a title-bar press), so no mouse-down
        // reached the view; a bounds change with the button held is the drag itself.
        self.drag
            .observe_move(now, down, crate::platform_window::grip_press_is_native());
        if !self.drag.is_live(now, down) {
            return;
        }
        self.drag.moved(now);
        self.arm_settle(window, cx);
    }

    /// Settles the drag once the pointer has been still for [`SETTLE`].
    fn arm_settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            this.update_in(cx, |this, window, cx| {
                // Windows: the system's move loop runs until the button is released and puts the
                // window back under the pointer on its next move, so a snap before the release
                // could be undone (or fought): wait for the release.
                if crate::platform_window::grip_press_is_native()
                    && crate::platform_window::left_button_down()
                {
                    this.arm_settle(window, cx);
                } else {
                    this.settled(window, cx);
                }
            })
            .ok();
        }));
    }

    /// The drag ended: keep the HUD on its display, snap it to an edge, remember it.
    fn settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drag.clear();
        let Some(now) = Self::window_frame(window) else {
            return;
        };
        let Some(display) = self.home_display(&now, cx) else {
            return;
        };
        let snapped = snap_hud(&now, &rec::hud_bounds(&display));
        if (snapped.x - now.x).abs() > 0.5 || (snapped.y - now.y).abs() > 0.5 {
            Self::move_window(window, snapped, cx);
        }
        // What is remembered is the place of the bar, not of the open panel.
        let bar = self.bar_window(&snapped);
        let app = self.app.clone();
        cx.defer(move |cx| rec::remember_hud(&app, &display, &bar, cx));
    }

    fn set_hint(&mut self, hint: Option<(HudHint, Vec<String>)>, cx: &mut Context<Self>) {
        if hint != self.hint {
            self.hint = hint;
            cx.notify();
        }
    }
}

/// A 44 px HUD button: radius 11, optional `raised` fill for an active toggle, focus ring.
fn hud_button(
    t: &Theme,
    id: &'static str,
    label: &str,
    active: bool,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    hud_button_with(t, id, label, active, enabled, t.raised)
}

/// [`hud_button`] with its own hover fill (Stop brightens its `rec` instead).
fn hud_button_with(
    t: &Theme,
    id: &'static str,
    label: &str,
    active: bool,
    enabled: bool,
    hover_fill: Color,
) -> gpui::Stateful<gpui::Div> {
    let (hover, focus) = (rgba_of(hover_fill), rgba_of(t.text));
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(SharedString::from(label.to_owned()))
        .focusable()
        .tab_stop(true)
        .relative()
        .size(px(scale::TARGET))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(11.))
        .border_1()
        .border_color(gpui::transparent_black())
        .when(active, |d| d.bg(rgba_of(t.raised)))
        .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
        .when(!enabled, |d| d.cursor_default())
        .focus_visible(move |s| s.border_color(focus))
        // A click on a button is not the start of a window drag. `occlude` keeps the bar's drag
        // region (declared for Windows, REC-5.AC18) from also covering the button: the OS would
        // otherwise treat a press on it as a title-bar press and the click would never arrive.
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// The audio HUD's 14-bar mic meter (board V2): the skyline of `METER_SHAPE`, the first `lit`
/// bars drawn (grey, green from the tenth), the rest dim. Silence and a pause light none.
fn audio_meter(t: &Theme, lit: usize) -> gpui::Stateful<gpui::Div> {
    div()
        .id("hud-meter")
        .role(Role::Meter)
        .aria_label(tr!("Microphone level"))
        .w(px(hud_layout::METER_W as f32))
        .h(px(scale::TARGET))
        .flex_none()
        .flex()
        .items_center()
        .child(
            div()
                .h(px(hud_layout::METER_H as f32))
                .px(px(hud_layout::METER_PAD as f32))
                .flex()
                .items_end()
                .gap(px(hud_layout::METER_GAP as f32))
                .children(hud_layout::METER_SHAPE.iter().enumerate().map(|(i, h)| {
                    let color = if i >= lit {
                        t.line
                    } else if i >= 9 {
                        t.success
                    } else {
                        t.mist
                    };
                    div()
                        .w(px(hud_layout::METER_BAR_W as f32))
                        .h(px(f32::from(*h)))
                        .rounded(px(1.))
                        .bg(rgba_of(color))
                })),
        )
}

fn divider(t: &Theme) -> gpui::Div {
    div().w(px(1.)).h(px(24.)).flex_none().bg(rgba_of(t.line))
}

/// The five-bar mic meter inside the Mic button (REC-5.AC15).
fn meter(t: &Theme, lit: u8, live: bool) -> gpui::Div {
    div()
        .absolute()
        .bottom(px(5.))
        .left(px(11.))
        .flex()
        .items_end()
        .gap(px(2.))
        .children((1..=5u8).map(|n| {
            let on = live && n <= lit;
            div()
                .w(px(3.))
                .h(px(2. + f32::from(n)))
                .rounded(px(1.))
                .bg(rgba_of(if on { t.text } else { t.line }))
        }))
}

impl Render for HudView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::overlay();
        let now = Instant::now();
        let (state, platform, shortcuts, reduced_motion) = {
            let r = self.rec.read(cx);
            let m = self.app.read(cx);
            (
                r.hud.clone(),
                m.platform,
                m.shortcuts.clone(),
                r.reduced_motion,
            )
        };
        let paused = state.is_paused();
        let live = matches!(state.phase, Phase::Recording | Phase::Paused);
        let acting = matches!(state.phase, Phase::Recording | Phase::Paused);
        let timer_text = state.timer_text(now);
        let key = |a: ShortcutAction| shortcuts.get(a).keycaps(platform);
        let audio = state.is_audio();
        let bubble_shown = state.camera_on() && !state.bubble_hidden;
        let mic_on = state.mic_on();
        let mic_btn = hud_layout::MicButton::new(mic_on, state.mic_is_muted(), live);
        let bars = mic_bars(if paused { None } else { state.mic_dbfs });

        // Pulse: the dot blinks once a second while recording, rests in `mist` while paused.
        // With reduced motion the dot does not blink (R4-13).
        let pulse_on = reduced_motion || state.recorded_ms(now) / 500 % 2 == 0;
        let dot_color = if paused {
            t.mist
        } else if pulse_on {
            t.rec
        } else {
            crate::theme::derived::REC_DIM
        };

        let app = self.app.clone();
        // Stop is dead while the take is being saved: a second click would only fail (R4-23).
        let can_stop = state.phase != Phase::Stopping;
        let stop_hint = if state.phase == Phase::SelfTest {
            HudHint::CancelTest
        } else {
            HudHint::Stop
        };
        let stop = hud_button_with(
            &t,
            "hud-stop",
            &stop_hint.text(),
            false,
            can_stop,
            t.rec_hover,
        )
        .bg(rgba_of(t.rec))
        .when(!can_stop, |d| d.opacity(0.5))
        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
            this.set_hint(over.then(|| (stop_hint, Vec::new())), cx);
        }))
        .when(can_stop, |d| {
            let app = app.clone();
            d.on_click(move |_, _, cx| {
                let app = app.clone();
                cx.defer(move |cx| rec::stop(&app, cx));
            })
        })
        // Stop is the only filled control: the kit's stop glyph and its label in ink.
        .w(px(hud_layout::STOP_W as f32))
        .gap(px(8.))
        .text_size(px(type_scale::UI))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba_of(t.on_rec))
        .child(icon(hud_layout::STOP_ICON, 16., t.on_rec))
        .child(hud_layout::stop_label());

        let timer = div()
            .id("hud-timer")
            .role(Role::Timer)
            .aria_label(SharedString::from(state.status_label(now)))
            .w(px(hud_layout::TIMER_W as f32))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(15.))
            .text_color(rgba_of(if paused { t.text_3 } else { t.text }))
            .mono()
            .tnum()
            .child(dot(dot_color, 8.))
            .child(SharedString::from(timer_text))
            // The timer is part of the grip (the bar below): dragging it moves the HUD.
            .cursor_grab();

        let pause_label = if paused {
            tr!("Resume recording")
        } else {
            tr!("Pause recording")
        };
        let pause = hud_button(
            &t,
            "hud-pause",
            &pause_label,
            false,
            state.phase != Phase::Resuming && live,
        )
        .on_hover(cx.listener({
            let keys = key(ShortcutAction::PauseRecording);
            move |this, over: &bool, _, cx| {
                this.set_hint(
                    over.then(|| {
                        (
                            if this.rec.read(cx).hud.is_paused() {
                                HudHint::Resume
                            } else {
                                HudHint::Pause
                            },
                            keys.clone(),
                        )
                    }),
                    cx,
                );
            }
        }))
        .on_click({
            let app = app.clone();
            move |_, _, cx| {
                let app = app.clone();
                cx.defer(move |cx| rec::toggle_pause(&app, cx));
            }
        })
        .child(icon(hud_layout::pause_icon(paused), 18., t.text));

        // Mic: a level meter and the mute toggle (AUD-6). The track keeps running; muted time is
        // silence in the files. Dead, with its reason as the hint, when the take has no mic.
        let mic_hint = if !mic_btn.has_mic {
            HudHint::MicOff
        } else if mic_btn.muted {
            HudHint::MicUnmute
        } else {
            HudHint::MicMute
        };
        let mic = hud_button(
            &t,
            "hud-mic",
            &mic_btn.label(),
            mic_btn.muted,
            mic_btn.enabled,
        )
        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
            this.set_hint(over.then(|| (mic_hint, Vec::new())), cx);
        }))
        .when(mic_btn.enabled, |d| {
            let app = app.clone();
            d.on_click(move |_, _, cx| {
                let app = app.clone();
                cx.defer(move |cx| rec::toggle_mic_mute(&app, cx));
            })
        })
        .child(div().mt(px(if audio { 0. } else { -5. })).child(icon(
            mic_btn.icon(),
            18.,
            if mic_btn.muted {
                t.rec_soft
            } else if mic_btn.off {
                t.mist
            } else {
                t.text
            },
        )))
        .when(mic_on && !mic_btn.muted && !audio, |d| {
            d.child(meter(&t, bars, true))
        });

        let cam_on = state.camera_on();
        let webcam_hint = if !cam_on {
            HudHint::WebcamOff
        } else if bubble_shown {
            HudHint::HideBubble
        } else {
            HudHint::ShowBubble
        };
        let webcam = hud_button(&t, "hud-webcam", &webcam_hint.text(), bubble_shown, cam_on)
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                this.set_hint(over.then(|| (webcam_hint, Vec::new())), cx);
            }))
            .when(cam_on, |d| {
                let app = app.clone();
                d.on_click(move |_, _, cx| {
                    let app = app.clone();
                    cx.defer(move |cx| rec::toggle_bubble(&app, cx));
                })
            })
            .child(icon(
                hud_layout::camera_icon(cam_on),
                18.,
                if cam_on { t.text } else { t.mist },
            ));

        // Draw is REC-9 (P2): disabled with the hint "Coming soon"; activating it does nothing.
        let draw = hud_button(
            &t,
            "hud-draw",
            &tr!("Draw on screen, coming soon"),
            false,
            false,
        )
        .aria_description(tr!("Coming soon"))
        .on_hover(cx.listener(|this, over: &bool, _, cx| {
            this.set_hint(over.then(|| (HudHint::Draw, Vec::new())), cx);
        }))
        .child(icon(hud_layout::DRAW_ICON, 18., t.mist));

        let restart = hud_button(&t, "hud-restart", &tr!("Restart recording"), false, acting)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.set_hint(over.then(|| (HudHint::Restart, Vec::new())), cx);
            }))
            .when(acting, |d| {
                let app = app.clone();
                d.on_click(move |_, _, cx| {
                    let app = app.clone();
                    cx.defer(move |cx| rec::ask_discard(&app, true, cx));
                })
            })
            .child(icon(
                hud_layout::RESTART_ICON,
                18.,
                if acting { t.text_2 } else { t.mist },
            ));

        let discard = hud_button(&t, "hud-discard", &tr!("Discard recording"), false, acting)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.set_hint(over.then(|| (HudHint::Discard, Vec::new())), cx);
            }))
            .when(acting, |d| {
                let app = app.clone();
                d.on_click(move |_, _, cx| {
                    let app = app.clone();
                    cx.defer(move |cx| rec::ask_discard(&app, false, cx));
                })
            })
            // The destructive control has the red icon (kit); disabled it rests in `mist`.
            .child(icon(
                hud_layout::DISCARD_ICON,
                18.,
                if acting { t.rec_soft } else { t.mist },
            ));

        if state.phase == Phase::SelfTest {
            return self.selftest_view(&t, stop, &state, cx).into_any_element();
        }
        // The agent chip sits inline at the end of the bar when an agent started the take.
        let agent = state
            .started_by_agent()
            .map(|(client, _)| client.to_owned());
        let chip = agent.as_deref().map(|client| {
            let w = hud_layout::agent_chip_width(client) as f32;
            div()
                .id("hud-agent-chip")
                .role(Role::Status)
                .aria_label(SharedString::from(tr!(
                    "Started by agent {client}",
                    client = client
                )))
                .w(px(w))
                .flex_none()
                .child(
                    pill(
                        &t,
                        Tone::Agent,
                        Some(hud_layout::AGENT_ICON),
                        hud_layout::agent_chip_text(client),
                    )
                    .w_full()
                    .px(px(10.))
                    .overflow_hidden()
                    .whitespace_nowrap(),
                )
        });
        // The slots in the model's order (`hud_layout::hud_items`).
        let (
            mut stop,
            mut timer,
            mut pause,
            mut mic,
            mut webcam,
            mut draw,
            mut restart,
            mut discard,
        ) = (
            Some(stop.into_any_element()),
            Some(timer.into_any_element()),
            Some(pause.into_any_element()),
            Some(mic.into_any_element()),
            Some(webcam.into_any_element()),
            Some(draw.into_any_element()),
            Some(restart.into_any_element()),
            Some(discard.into_any_element()),
        );
        let mut chip = chip.map(IntoElement::into_any_element);
        // REC-5.AC16: the last button folds the bar to Stop, the timer and Pause, and back.
        let collapsed = self.collapsed;
        let collapse_hint = if collapsed {
            HudHint::Expand
        } else {
            HudHint::Collapse
        };
        let mut collapse = Some(
            hud_button(
                &t,
                "hud-collapse",
                &hud_layout::collapse_label(collapsed),
                false,
                true,
            )
            .aria_expanded(!collapsed)
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                this.set_hint(over.then(|| (collapse_hint, Vec::new())), cx);
            }))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_collapsed(window, cx)))
            .child(icon(hud_layout::collapse_icon(collapsed), 18., t.text_2))
            .into_any_element(),
        );
        // The audio bar's two own slots (VOC-1, board V2): the 14-bar meter and Marker.
        let mut meter_slot = audio.then(|| {
            audio_meter(
                &t,
                hud_layout::meter_lit(if paused { None } else { state.mic_dbfs }),
            )
            .into_any_element()
        });
        let marker_keys = key(ShortcutAction::AddMarker);
        let mut marker = audio.then(|| {
            let enabled = state.phase != Phase::Resuming && live;
            let keys = marker_keys.clone();
            hud_button_with(
                &t,
                "hud-marker",
                &hud_layout::marker_label(),
                false,
                enabled,
                t.raised,
            )
            .w(px(hud_layout::MARKER_W as f32))
            .gap(px(6.))
            .px(px(12.))
            .bg(rgba_of(t.segment_selected()))
            .text_size(px(13.))
            .text_color(rgba_of(t.text))
            .when(!enabled, |d| d.opacity(0.5))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                this.set_hint(over.then(|| (HudHint::Marker, keys.clone())), cx);
            }))
            .when(enabled, |d| {
                let app = app.clone();
                d.on_click(move |_, _, cx| {
                    let app = app.clone();
                    cx.defer(move |cx| rec::add_marker(&app, cx));
                })
            })
            .child(icon(hud_layout::MARKER_ICON, 18., t.text))
            .child(hud_layout::marker_label())
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgba_of(t.faint))
                    .mono()
                    .child(hud_layout::MARKER_KEY),
            )
            .into_any_element()
        });
        let mut live_slot = Some(self.live_button(&t, cx));
        let slots =
            hud_layout::hud_items_live(audio, collapsed, agent.is_some(), self.live.has_button())
                .into_iter()
                .filter_map(|item| match item {
                    HudItem::Divider => Some(divider(&t).into_any_element()),
                    HudItem::Control(c) => match c {
                        HudControl::Stop => stop.take(),
                        HudControl::Timer => timer.take(),
                        HudControl::Pause => pause.take(),
                        HudControl::Mic => mic.take(),
                        HudControl::Camera => webcam.take(),
                        HudControl::Draw => draw.take(),
                        HudControl::Restart => restart.take(),
                        HudControl::Discard => discard.take(),
                        HudControl::AgentChip => chip.take(),
                        HudControl::Meter => meter_slot.take(),
                        HudControl::Marker => marker.take(),
                        HudControl::Live => live_slot.take(),
                        HudControl::Collapse => collapse.take(),
                    },
                });
        let bar = div()
            .id("rec-hud")
            .role(Role::Toolbar)
            .aria_label(tr!("Recording controls"))
            .w(px(self.bar_w(cx) as f32))
            .h(px(HUD_BAR.1 as f32))
            .flex_none()
            .p(px(hud_layout::PAD as f32))
            .flex()
            .items_center()
            .gap(px(hud_layout::GAP as f32))
            .rounded(px(scale::RADIUS_XL))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(FILL))
            // The bar's background (and the timer, the meter and the chip on it) is the grip:
            // the buttons stop the press, so a click on one never starts a drag.
            .cursor_grab()
            // Windows moves a window only through a declared drag region (REC-5.AC18).
            .map(crate::platform_window::drag_grip)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| {
                    // X11: the bar is an override-redirect window, so the window manager never
                    // moves it; the app follows the pointer itself, as for Quick Capture.
                    if let (Some((x, y, _, _)), Some((ox, oy))) = (
                        crate::platform_window::x11_pointer(),
                        crate::platform_window::x11_window_origin(window),
                    ) {
                        this.x11_drag = Some((x, y, ox, oy));
                        return;
                    }
                    this.drag.press(Instant::now());
                    window.start_window_move();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, window, cx| {
                let Some((sx, sy, ox, oy)) = this.x11_drag else {
                    return;
                };
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.x11_drag = None;
                    this.settled(window, cx);
                    return;
                }
                if let Some((x, y, _, _)) = crate::platform_window::x11_pointer() {
                    crate::platform_window::x11_move_to(
                        window,
                        ox + (x - sx).round() as i32,
                        oy + (y - sy).round() as i32,
                    );
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if this.x11_drag.take().is_some() {
                        this.settled(window, cx);
                    } else {
                        this.drag.clear();
                    }
                }),
            )
            .children(slots);

        // The strip above the bar: hover hint, else the agent and health chips.
        let strip = {
            let base = div()
                .h(px(rec::HUD_STRIP as f32))
                .flex_none()
                .flex()
                .items_center()
                .pb(px(6.))
                .gap(px(8.));
            // The short bar has no room for the label prompt: the marker is set all the same.
            let prompt = state
                .marker_prompt_at(now)
                .filter(|_| audio && live && !collapsed);
            if let Some(p) = prompt {
                // "Marker at 12:48" and an optional label (board V2). The marker exists already;
                // Enter names it, Esc or the timeout leaves it as it is.
                base.child(
                    div()
                        .id("hud-marker-prompt")
                        .role(Role::Group)
                        .aria_label(tr!("Marker label"))
                        .h(px(32.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(scale::RADIUS_SM))
                        .border_1()
                        .border_color(rgba_of(t.line))
                        .bg(rgba_of(FILL))
                        .text_size(px(type_scale::CAPTION))
                        .text_color(rgba_of(t.text))
                        .child(icon(hud_layout::MARKER_ICON, 14., t.text))
                        .child(crate::ui::components::shrink_text(tr!("Marker at")))
                        .child(div().mono().tnum().child(SharedString::from(
                            crate::recording::model::clock_text(p.at_ms),
                        )))
                        .child(div().w(px(200.)).h(px(26.)).child(self.label.clone())),
                )
            } else if let Some((hint, keys)) = self.hint.clone() {
                let text = hint.text();
                base.child(
                    div()
                        .h(px(26.))
                        .max_w_full()
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(scale::RADIUS_XS))
                        .border_1()
                        .border_color(rgba_of(t.line))
                        .bg(rgba_of(FILL))
                        .text_size(px(type_scale::CAPTION))
                        .text_color(rgba_of(t.text_2))
                        .child(ellipsis_text(text))
                        .when(!keys.is_empty(), |d| d.child(keycaps(&t, &keys))),
                )
            } else {
                let health = state.health == Health::Degraded;
                let warning = state
                    .warnings
                    .last()
                    .map(|w| crate::daemon_text::warning_text(&w.message));
                base.when(health, |d| {
                    d.child(
                        div()
                            .id("hud-health-chip")
                            .role(Role::Status)
                            .aria_label(tr!("Recording is dropping frames"))
                            .h(px(26.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(px(scale::RADIUS_PILL))
                            .border_1()
                            .border_color(rgba_of(t.line))
                            .bg(rgba_of(FILL))
                            .text_color(rgba_of(t.text_2))
                            .text_size(px(type_scale::CAPTION))
                            .child(icon("triangle-alert", 12., t.warning))
                            .child(ellipsis_text(tr!("Dropping frames"))),
                    )
                })
                .when_some(warning.filter(|_| !health), |d, w| {
                    d.child(
                        div()
                            .id("hud-warning-chip")
                            .role(Role::Status)
                            .aria_label(SharedString::from(w.clone()))
                            .h(px(26.))
                            .max_w(px(360.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(px(scale::RADIUS_PILL))
                            .border_1()
                            .border_color(rgba_of(t.line))
                            .bg(rgba_of(FILL))
                            .text_color(rgba_of(t.text_2))
                            .text_size(px(type_scale::CAPTION))
                            .child(icon("triangle-alert", 12., t.warning))
                            .child(div().truncate().child(SharedString::from(w))),
                    )
                })
            }
        };

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                // M adds a marker while the bar has the focus and the label field does not
                // (VOC-1). The bar only has the focus after a click: it never takes it by itself.
                let k = &ev.keystroke;
                let plain = !(k.modifiers.platform
                    || k.modifiers.control
                    || k.modifiers.alt
                    || k.modifiers.shift);
                let typing = this.label.read(cx).focus.is_focused(window);
                if k.key == "m" && plain && !typing && this.rec.read(cx).hud.is_audio() {
                    let app = this.app.clone();
                    cx.defer(move |cx| rec::add_marker(&app, cx));
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .font_family(UI_FONT)
            .font_features(ui_features())
            .text_color(rgba_of(t.text))
            .text_size(px(type_scale::UI))
            .font_weight(FontWeight::NORMAL)
            .map(|d| {
                if !self.panel_wanted() {
                    return d.child(strip).child(bar);
                }
                let panel = div()
                    .flex_none()
                    .h(px(live_panel::PANEL_ROOM as f32))
                    .flex()
                    .flex_col();
                let look = live_view::Look {
                    fill: FILL,
                    width: self.bar_w(cx) as f32,
                };
                let view = live_view::panel(self, &t, look, paused, cx);
                if self.panel_above == Some(false) {
                    d.child(strip)
                        .child(bar)
                        .child(panel.justify_end().child(view))
                } else {
                    d.child(panel.justify_start().child(view))
                        .child(strip)
                        .child(bar)
                }
            })
            .into_any_element()
    }
}

impl HudView {
    /// The 60 fps self-test (REC-3): the screen is being captured, so the indicator shows around
    /// it and this small bar says so. Stop cancels the test and deletes its output.
    fn selftest_view(
        &self,
        t: &Theme,
        stop: gpui::Stateful<gpui::Div>,
        state: &crate::recording::model::HudState,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let left = state
            .selftest_remaining_s
            .map(|s| tr!("{secs} s left", secs = s.ceil().max(0.0) as i64));
        let label = match &left {
            Some(l) => tr!("Testing 60 fps \u{00B7} {left}", left = l),
            None => tr!("Testing 60 fps"),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .items_center()
            .font_family(UI_FONT)
            .font_features(ui_features())
            .text_color(rgba_of(t.text))
            .text_size(px(type_scale::UI))
            .child(
                div()
                    .id("rec-hud")
                    .role(Role::Toolbar)
                    .aria_label(tr!("60 fps test controls"))
                    .h(px(HUD_BAR.1 as f32))
                    .flex_none()
                    .p(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(px(scale::RADIUS_XL))
                    .border_1()
                    .border_color(rgba_of(t.line))
                    .bg(rgba_of(FILL))
                    .child(stop)
                    .child(
                        div()
                            .id("hud-selftest")
                            .role(Role::Status)
                            .aria_label(SharedString::from(label.clone()))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(15.))
                            .mono()
                            .tnum()
                            .child(dot(t.rec, 8.))
                            .child(SharedString::from(label)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cm_i18n::{with_language, Lang};

    /// I18N P2: the hover hints are ids rendered on demand. English is what the bar always said.
    #[test]
    fn hover_hints_render_in_the_current_language() {
        assert_eq!(HudHint::Stop.text(), "Stop recording");
        assert_eq!(HudHint::Pause.text(), "Pause");
        assert_eq!(HudHint::Draw.text(), "Draw \u{2014} Coming soon");
        assert_eq!(
            HudHint::Restart.text(),
            "Restart \u{2014} discard this take and start over"
        );
        let pseudo = with_language(Lang::EnXa, || HudHint::Discard.text());
        assert_ne!(pseudo, "Discard this take");
        assert!(pseudo.starts_with('['), "{pseudo}");
    }
}
