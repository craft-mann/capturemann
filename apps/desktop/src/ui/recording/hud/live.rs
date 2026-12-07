//! The live transcript on the floating audio HUD (VOC-3, board L1): the Live button and the window
//! growing for the panel (`ui::recording::live_view`).

use cm_i18n::{tr, tr_ctx};
use gpui::{prelude::*, px, AnyElement, Context, Entity, Window};

use super::{hud_button_with, HudView};
use crate::recording::geometry::{self, resize_hud};
use crate::recording::hud_layout;
use crate::recording::live_panel::{self, LivePanel};
use crate::theme::Theme;
use crate::ui::app::AppModel;
use crate::ui::components::{dot, icon};
use crate::ui::paint::rgba_of;
use crate::ui::recording::live_view::{self, LiveHost};
use crate::ui::recording::{self as rec, RecState};

impl LiveHost for HudView {
    fn live(&self) -> &LivePanel {
        &self.live
    }

    fn live_mut(&mut self) -> &mut LivePanel {
        &mut self.live
    }

    fn app(&self) -> Entity<AppModel> {
        self.app.clone()
    }

    fn rec(&self) -> Entity<RecState> {
        self.rec.clone()
    }

    fn live_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fit_window(window, cx);
        cx.notify();
    }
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
        let Some(now) = Self::window_frame(window) else {
            self.fit_size(window, cx);
            return;
        };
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

    /// Wayland: an app cannot ask where its window is or move it, so only the size changes and
    /// the panel always grows below the bar.
    fn fit_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = window.bounds().size;
        let (w, h) = (
            f64::from(f32::from(size.width)),
            f64::from(f32::from(size.height)),
        );
        let closed_h = match self.panel_above {
            Some(_) => h - live_panel::PANEL_ROOM,
            None => h,
        };
        let wanted = self.panel_wanted();
        let to_w = self.bar_w(cx);
        let to_h = if wanted {
            closed_h + live_panel::PANEL_ROOM
        } else {
            closed_h
        };
        self.panel_above = wanted.then_some(false);
        if (to_w - w).abs() > 0.5 || (to_h - h).abs() > 0.5 {
            Self::move_window(window, geometry::Rect::new(0., 0., to_w, to_h), cx);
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
            .child(icon(live_view::live_icon(), 18., t.text))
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
}
