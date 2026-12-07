//! The only place that reaches below GPUI to the native window: hiding a window from screen
//! capture, making it click-through and moving it (REC-5, REC-6, CAM-1).
//!
//! * `exclude_from_capture`: `NSWindow.sharingType = none` on macOS, the belt-and-braces twin of the
//!   engine's own exclusion of this process's windows (`EngineOptions::own_pid`): the HUD, the
//!   countdown, the area indicator and the webcam bubble must never be in `screen.mp4`
//!   (REC-5.AC9, CAM-1.AC2). The library window is the one exception, captured on purpose
//!   (`capture_window_id`, REC-6.AC8). Windows would use `WDA_EXCLUDEFROMCAPTURE`; that path is not built yet.
//! * `click_through`: `ignoresMouseEvents`, for the area indicator that covers a display.
//! * `move_to` / `frame`: GPUI 0.3.9 can open a window at a position but cannot move one, and the
//!   HUD and the bubble snap after a drag.
//!
//! Coordinates are GPUI's: global points, origin top-left of the primary display, y down.

use gpui::{px, size, App, Bounds, TitlebarOptions, Window, WindowBounds, WindowOptions};

/// Whether the live webcam bubble window stays on screen during a take. The camera is recorded as
/// its own track and the bubble is composited at export (CAM-1.AC2), so a bubble that also lands in
/// `screen.mp4` would show twice. Where the windows cannot be kept out of the capture (Linux: the
/// desktop's share dialog records everything it shows), it is hidden while recording; the setup
/// bubble before the take is unaffected.
pub fn bubble_shown_while_recording() -> bool {
    !cfg!(target_os = "linux")
}

/// The application id of every window: the Wayland `app_id` and the X11 `WM_CLASS`. It must be
/// the name of the installed `.desktop` file (`dev.capturemann.app.desktop`) so GNOME and KDE
/// match a window to its launcher entry and icon. Ignored by macOS and Windows.
pub const APP_ID: &str = "dev.capturemann.app";

/// The ONE place a normal (decorated, movable, resizable) application window gets its options:
/// the Studio window. Sizes are logical px. On X11 and Wayland the window carries [`APP_ID`] and
/// the app icon; whether the title bar is drawn by the compositor or by the app is decided at
/// render time (`ui::csd`), because only the compositor's answer to the first configure says
/// (GNOME has no server-side decorations, KDE and most X11 window managers do).
pub fn normal_window_options(
    title: &str,
    size_px: (f32, f32),
    min_px: (f32, f32),
    cx: &App,
) -> WindowOptions {
    // Never larger than the display: a 1920x1080 screen at 150 % is 1280x720 logical px, and the
    // 1180x760 Studio window centred on it had its title bar above the top of the screen.
    let display = cx.primary_display().map(|d| {
        let b = d.bounds().size;
        (f32::from(b.width), f32::from(b.height))
    });
    let (w, h) = fit_to_display(size_px, min_px, display);
    let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.to_owned().into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        window_min_size: Some(size(px(min_px.0), px(min_px.1))),
        app_id: Some(APP_ID.into()),
        icon: imp::window_icon(),
        ..Default::default()
    }
}

/// Room kept free around a window on its display, in logical px: the taskbar, dock or top bar
/// and the window's own title bar (height), and a margin on both sides (width).
const DISPLAY_MARGIN: (f32, f32) = (32., 96.);

/// The size a window opens at: `wanted`, but not larger than the display minus [`DISPLAY_MARGIN`]
/// and never below `min` (a display smaller than the minimum size cannot help it). `None`: no
/// display known, `wanted` stands.
pub fn fit_to_display(
    wanted: (f32, f32),
    min: (f32, f32),
    display: Option<(f32, f32)>,
) -> (f32, f32) {
    let Some((dw, dh)) = display else {
        return wanted;
    };
    (
        wanted.0.min(dw - DISPLAY_MARGIN.0).max(min.0),
        wanted.1.min(dh - DISPLAY_MARGIN.1).max(min.1),
    )
}

/// The base of every pop-up window's options (`..popup_base()` in place of
/// `..Default::default()`): the same [`APP_ID`], so GNOME groups the pop-ups under the app's
/// launcher entry instead of listing unknown windows.
pub fn popup_base() -> WindowOptions {
    WindowOptions {
        app_id: Some(APP_ID.into()),
        icon: imp::window_icon(),
        ..Default::default()
    }
}

/// Whether the desktop cannot show a separate toast window without taking focus: a Wayland
/// session. The compositor places a new top-level window where it likes and there is no
/// always-on-top or "do not focus" request, so toasts become banners inside the library
/// window while it is the active window (`ui::app::toasts`).
pub fn toasts_belong_in_window() -> bool {
    imp::toasts_belong_in_window()
}

/// Whether this platform has no way to exclude a window from capture, so the app hides its
/// own pop-ups around a capture instead (`capture_cloak`): Linux.
pub fn needs_capture_cloak() -> bool {
    imp::needs_capture_cloak()
}

/// Whether the session is Wayland, from the environment GPUI itself reads: `XDG_SESSION_TYPE`
/// says so, or `WAYLAND_DISPLAY` is set and there is no X11 `DISPLAY` to prefer.
pub fn is_wayland_session(
    xdg_session_type: Option<&str>,
    wayland_display: Option<&str>,
    display: Option<&str>,
) -> bool {
    let set = |v: Option<&str>| v.is_some_and(|s| !s.is_empty());
    match xdg_session_type {
        Some("wayland") => set(wayland_display),
        Some("x11") => false,
        _ => set(wayland_display) && !set(display),
    }
}

/// What was applied (for logging and the manual test).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Applied {
    pub excluded_from_capture: bool,
    pub click_through: bool,
}

/// What to change on a window.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tweaks {
    pub exclude_from_capture: bool,
    pub click_through: bool,
    /// Raise the window to this NSWindow level (macOS). Above the menu bar (level 24 and up)
    /// AppKit stops clamping the window below it, which the full-display indicator needs.
    pub level: Option<isize>,
    /// Remove the window server's shadow and make the backing fully clear: a transparent GPUI
    /// window otherwise keeps a faint rectangular halo around its content.
    pub no_shadow: bool,
}

/// Makes `window` take clicks without ever becoming the active window, so the window the user is
/// working in keeps the focus (the Long Shot HUD: the target of a Long Shot must stay active
/// while it is scrolled and captured). Windows: `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`. macOS
/// pop-ups are non-activating panels already; X11 and Wayland: nothing to set. Call it right
/// after the window is opened.
pub fn set_no_activate(window: &Window) {
    imp::set_no_activate(window);
}

/// What was applied after the capture-exclusion call: `exclude_from_capture` counts only when it
/// was asked for and the OS accepted it (`ok`); the other tweaks are not applied on this path.
#[cfg_attr(not(windows), allow(dead_code))]
fn applied_after_exclusion(tweaks: Tweaks, ok: bool) -> Applied {
    Applied {
        excluded_from_capture: tweaks.exclude_from_capture && ok,
        click_through: false,
    }
}

/// Applies `tweaks` to the native window behind `window`. A failure leaves the window as it was
/// (the engine still excludes this process's windows by pid) and says why.
pub fn apply(window: &Window, tweaks: Tweaks) -> Result<Applied, String> {
    imp::apply(window, tweaks)
}

/// Lets mouse events through the whole window (`true`) or not. The bubble toggles this by hit
/// test so its transparent corners never swallow clicks meant for other apps.
pub fn set_ignores_mouse(window: &Window, ignore: bool) {
    imp::set_ignores_mouse(window, ignore);
}

/// The pointer in `window`'s own points (top-left corner of the window is 0,0); it may lie outside
/// the window. macOS and Windows ask the system; X11 turns the root pixels into points with the
/// window's scale. `None` on Wayland (a client cannot ask).
pub fn pointer_in_window(window: &Window) -> Option<(f64, f64)> {
    if let Some((mx, my)) = mouse_location() {
        let (fx, fy, _, _) = frame(window)?;
        return Some((mx - fx, my - fy));
    }
    let (px, py, _, _) = x11_pointer()?;
    let (ox, oy) = x11_window_origin(window)?;
    let scale = f64::from(window.scale_factor()).max(0.1);
    Some(((px - f64::from(ox)) / scale, (py - f64::from(oy)) / scale))
}

/// The pointer in global points, top-left origin of the primary display.
pub fn mouse_location() -> Option<(f64, f64)> {
    imp::mouse_location()
}

/// Whether the OS asks for reduced motion (macOS: Accessibility -> Display -> Reduce motion).
/// `false` where the platform cannot say.
pub fn reduce_motion() -> bool {
    imp::reduce_motion()
}

/// Declares `el` as the grip that moves its window (REC-5.AC18). On Windows GPUI's
/// `start_window_move` does nothing: the window moves only when the element is a
/// `WindowControlArea::Drag` region (answered as `HTCAPTION`), and a press on a child that is not
/// `occlude`d is also a title-bar press. On macOS and Linux the native move call started by the
/// element's mouse-down does the job and the element stays as it is.
pub fn drag_grip<E: gpui::InteractiveElement>(el: E) -> E {
    if cfg!(windows) {
        el.window_control_area(gpui::WindowControlArea::Drag)
    } else {
        el
    }
}

/// Whether a press on a [`drag_grip`] is handled by the system, so the view never gets its
/// mouse-down (Windows: the grip is answered as the title bar). A drag is then recognised by the
/// window's bounds changing while the primary button is held.
pub fn grip_press_is_native() -> bool {
    cfg!(windows)
}

/// Whether a new window may open a few px away from the rectangle it was asked for, so a window
/// whose place matters is set to it once more after it opens (Windows).
pub fn open_frame_is_approximate() -> bool {
    cfg!(windows)
}

/// Whether the primary mouse button is held down right now (a drag or click in progress).
pub fn left_button_down() -> bool {
    imp::left_button_down()
}

/// Hides `window` from screen capture (`sharingType = none`) and changes nothing else. For the
/// app's floating surfaces other than the recording windows (toasts, sheet, dialogs, launcher):
/// a screenshot taken while one is open must not contain it (R4-6). The debug demo
/// (`CM_DEMO_CAPTURABLE`) leaves windows capturable so they can be screenshotted.
pub fn exclude_from_capture(window: &Window) {
    if crate::recording::demo::capturable() {
        return;
    }
    if let Err(e) = apply(
        window,
        Tweaks {
            exclude_from_capture: true,
            ..Tweaks::default()
        },
    ) {
        log::warn!("could not hide a window from capture: {e}");
    }
}

/// X11 only: sets the input focus on `window` itself. GPUI asks the window manager to activate a
/// new pop-up (`_NET_ACTIVE_WINDOW`) without a timestamp, and GNOME's focus-stealing rules then
/// keep the keyboard on the old window when the pop-up opens a moment after the click or key
/// (the window picker: typing, Enter and Esc went to the library window). Setting the focus
/// directly is what `xdotool windowfocus` did in the same situation. The request fails while the
/// window is not on screen yet, so the answer says whether the focus really is on `window`:
/// the caller tries again until it is. Wayland, macOS and Windows: nothing to do, `true`.
pub fn focus_x11(window: &Window) -> bool {
    #[cfg(target_os = "linux")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{ConnectionExt, InputFocus};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return true;
        };
        let id = match handle.as_raw() {
            RawWindowHandle::Xcb(h) => h.window.get(),
            RawWindowHandle::Xlib(h) => h.window as u32,
            _ => return true,
        };
        let Ok((conn, _)) = x11rb::connect(None) else {
            return true;
        };
        // Remember who had the keyboard, so closing the window hands it back (an
        // override-redirect window that goes away leaves the focus on the root window).
        let before = conn
            .get_input_focus()
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.focus);
        let set = conn
            .set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME)
            .ok()
            .is_some_and(|c| c.check().is_ok());
        let _ = conn.flush();
        let on_window = set
            && conn
                .get_input_focus()
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|r| r.focus == id);
        if on_window {
            if let Some(before) = before.filter(|b| *b != id && *b > 1) {
                x11_focus_back()
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .entry(id)
                    .or_insert(before);
            }
        }
        log::debug!("x11 focus on window {id}: {on_window}");
        on_window
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        true
    }
}

#[cfg(target_os = "linux")]
fn x11_focus_back() -> &'static std::sync::Mutex<std::collections::HashMap<u32, u32>> {
    static BACK: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u32, u32>>> =
        std::sync::OnceLock::new();
    BACK.get_or_init(Default::default)
}

/// X11 only: call just before `window` closes. When it holds the keyboard (it took it with
/// [`focus_x11`]), the keyboard goes back to the window that had it. Elsewhere: nothing.
pub fn release_x11_focus(window: &Window) {
    #[cfg(target_os = "linux")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{ConnectionExt, InputFocus};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let id = match handle.as_raw() {
            RawWindowHandle::Xcb(h) => h.window.get(),
            RawWindowHandle::Xlib(h) => h.window as u32,
            _ => return,
        };
        let Some(back) = x11_focus_back()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&id)
        else {
            return;
        };
        let Ok((conn, _)) = x11rb::connect(None) else {
            return;
        };
        let holds = conn
            .get_input_focus()
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|r| r.focus == id);
        if holds {
            let _ = conn.set_input_focus(InputFocus::PARENT, back, x11rb::CURRENT_TIME);
            let _ = conn.flush();
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
    }
}

/// The pointer on an X11 session, in root-window pixels, with the root's size, so the caller can
/// turn it into GPUI points. `None` on Wayland (no client may ask), macOS and Windows.
pub fn x11_pointer() -> Option<(f64, f64, f64, f64)> {
    #[cfg(target_os = "linux")]
    {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        if is_wayland_session(
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
            std::env::var("DISPLAY").ok().as_deref(),
        ) {
            return None;
        }
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?;
        let p = conn.query_pointer(root.root).ok()?.reply().ok()?;
        Some((
            f64::from(p.root_x),
            f64::from(p.root_y),
            f64::from(root.width_in_pixels),
            f64::from(root.height_in_pixels),
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// X11 only: the window's top-left corner in root-window pixels. `None` elsewhere.
pub fn x11_window_origin(window: &Window) -> Option<(i32, i32)> {
    #[cfg(target_os = "linux")]
    {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        let id = x11_window_id(window)?;
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let t = conn
            .translate_coordinates(id, root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some((i32::from(t.dst_x), i32::from(t.dst_y)))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        None
    }
}

/// X11 only: the window's frame in global points, from the X server (`frame` answers on macOS and
/// Windows only). `None` elsewhere.
pub fn x11_frame(window: &Window) -> Option<(f64, f64, f64, f64)> {
    let (x, y) = x11_window_origin(window)?;
    let scale = f64::from(window.scale_factor()).max(0.1);
    let size = window.bounds().size;
    Some((
        f64::from(x) / scale,
        f64::from(y) / scale,
        f64::from(f32::from(size.width)),
        f64::from(f32::from(size.height)),
    ))
}

/// X11 only: moves the window so its top-left corner is at `(x, y)` in root-window pixels. The
/// Quick Capture bar is an override-redirect window, so the window manager never moves it: the app
/// moves it itself, with the X server (Linux QA N-3). Elsewhere: nothing.
pub fn x11_move_to(window: &Window, x: i32, y: i32) {
    #[cfg(target_os = "linux")]
    {
        use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt};
        let Some(id) = x11_window_id(window) else {
            return;
        };
        let Ok((conn, _)) = x11rb::connect(None) else {
            return;
        };
        // `check` waits for the server's answer, so the request is processed before the connection
        // closes (without it the move did not happen on the lab laptop).
        let r = conn
            .configure_window(id, &ConfigureWindowAux::new().x(x).y(y))
            .map(|c| c.check());
        log::debug!("x11 move window {id} to {x},{y}: {r:?}");
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, x, y);
    }
}

#[cfg(target_os = "linux")]
fn x11_window_id(window: &Window) -> Option<u32> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Xcb(h) => Some(h.window.get()),
        RawWindowHandle::Xlib(h) => Some(h.window as u32),
        _ => None,
    }
}

/// The CGWindowID of `window` when it is on screen (visible and not minimized), `None`
/// otherwise and where the platform has no such id. Only for the library window, which
/// recordings and screenshots include (see `studio_window`).
pub fn capture_window_id(window: &Window) -> Option<u32> {
    imp::capture_window_id(window)
}

/// Moves the window so its top-left corner is at `(x, y)` (global points).
pub fn move_to(window: &Window, x: f64, y: f64) {
    imp::move_to(window, x, y);
}

/// Sets the window's frame (global points, top-left origin), bypassing the menu-bar clamp AppKit
/// applies when a window is first shown (the area indicator must cover the whole display).
pub fn set_frame(window: &Window, x: f64, y: f64, w: f64, h: f64) {
    imp::set_frame(window, x, y, w, h);
}

/// A handle on the native window that outlives the `&Window` borrow. Resizing must not happen
/// inside a GPUI window update: AppKit tells GPUI about the new size synchronously, GPUI's resize
/// callback then needs to update the same window, finds it already being updated and drops the
/// news, so the window is resized but its content is never redrawn at the new size. Take this
/// handle while building the window and call [`NativeWindow::set_frame`] from a spawned task that
/// holds no `App` borrow (not from `cx.defer` or an entity update, which keep the app borrowed).
#[derive(Clone)]
pub struct NativeWindow(imp::Native);

impl NativeWindow {
    /// The native window behind `window`, if the platform has one we can reach.
    pub fn of(window: &Window) -> Option<NativeWindow> {
        imp::native(window).map(NativeWindow)
    }

    /// A handle good for [`NativeWindow::set_frame`] only: macOS gives the same handle as [`of`],
    /// Windows the window handle (`of` stays `None` there so activations keep going through
    /// GPUI), elsewhere `None`.
    ///
    /// [`of`]: NativeWindow::of
    pub fn for_frame(window: &Window) -> Option<NativeWindow> {
        imp::native_for_frame(window).map(NativeWindow)
    }

    /// Sets the frame (global points, top-left origin). Call outside a window update.
    pub fn set_frame(&self, x: f64, y: f64, w: f64, h: f64) {
        imp::native_set_frame(&self.0, x, y, w, h);
    }
}

impl NativeWindow {
    /// Centers the window on `visible` (when given), activates the app and makes the window key and
    /// frontmost. AppKit calls GPUI's window callbacks before this returns, so call it outside a
    /// window update and outside any `App` borrow (from a spawned task; see `surfaces::request`).
    pub fn bring_to_front(&self, visible: Option<(f64, f64, f64, f64)>) {
        imp::native_bring_to_front(&self.0, visible);
    }
}

/// Activates the app natively (macOS), `true` when done. Same rule as [`NativeWindow`]: call it
/// from a task that holds no `App` borrow. Other platforms return `false` (use GPUI's `activate`).
pub fn activate_app() -> bool {
    imp::activate_app()
}

/// The window's frame as `(x, y, w, h)` in global points, top-left origin.
pub fn frame(window: &Window) -> Option<(f64, f64, f64, f64)> {
    imp::frame(window)
}

/// Raises (or lowers) the window to this NSWindow level without touching its style (macOS).
/// The start sheet sits one above the other pop-ups (101) so a webcam bubble that overlaps it
/// can never cover Start.
pub fn set_level(window: &Window, level: isize) {
    imp::set_level(window, level);
}

/// Windows: puts the window on top of the topmost band without activating or moving it
/// (`recording::zorder` decides the order). No-op elsewhere.
pub fn raise_topmost(window: &Window) {
    imp::raise_topmost(window);
}

/// The native window handle (`HWND` on Windows), for logging; `None` elsewhere.
pub fn native_id(window: &Window) -> Option<isize> {
    imp::native_id(window)
}

/// Windows: one log line per `(name, hwnd)` with rectangle, extended style and stack position.
pub fn describe_windows(wins: &[(&str, isize)]) -> Vec<String> {
    imp::describe_windows(wins)
}

/// The display's frame as `(x, y, w, h)` in global points, top-left origin of the primary display.
/// GPUI 0.3.9 reports every display's bounds with origin (0, 0), so the real position of a
/// secondary display (it can be left of or above the primary, with negative coordinates) comes
/// from here. `id` is GPUI's `DisplayId` (the platform display id).
pub fn display_frame(id: u32) -> Option<(f64, f64, f64, f64)> {
    imp::display_frame(id)
}

/// The handle (GPUI's `DisplayId`) of the display that holds the pointer, where the platform can
/// name it exactly (Windows: from the pointer's physical position); `None` elsewhere.
pub fn pointer_display_id() -> Option<u32> {
    imp::pointer_display_id()
}

/// A rectangle in physical desktop px (the tray icon's rectangle, as `tray-icon` gives it) as
/// global points `(x, y, w, h)`; `None` where the platform cannot convert it.
pub fn px_rect_to_points(x: f64, y: f64, w: f64, h: f64) -> Option<(f64, f64, f64, f64)> {
    imp::px_rect_to_points(x, y, w, h)
}

/// The display that holds a recorded area (`indicator.area.bounds`, physical px in the global
/// desktop space), as GPUI's display handle (Windows: the engine's display id is another number
/// and the point rectangles of displays with different scales overlap); `None` elsewhere.
pub fn display_id_for_area(bounds: [i64; 4]) -> Option<u32> {
    imp::display_id_for_area(bounds)
}

/// Whether GPUI's display ids are a different numbering from the capture engine's, so a capture of
/// "this display" must find the engine's id by the display's rectangle: Windows (monitor handles)
/// and Linux (GPUI counts displays from 0; the engine's ids come from X11 or the compositor).
pub fn display_ids_differ_from_engine() -> bool {
    cfg!(any(windows, target_os = "linux"))
}

/// Every GPUI display (by GPUI's id) with its rectangle in physical px, where GPUI's display id
/// is not the engine's (Windows: the monitor handle); `None` where the two ids agree (macOS).
pub fn gpui_monitor_rects_px() -> Option<Vec<(u32, [i64; 4])>> {
    imp::gpui_monitor_rects_px()
}

/// The visible frame (the display minus the menu bar and the Dock) of the display that holds the
/// global point `(x, y)`, as `(x, y, w, h)` in global points, top-left origin. `None` where the
/// platform cannot say (callers fall back to the display bounds).
pub fn visible_frame_at(x: f64, y: f64) -> Option<(f64, f64, f64, f64)> {
    imp::visible_frame_at(x, y)
}

/// The frame `(x, y, w, h)` of a `w` by `h` window centered in `visible`, shrunk to fit and kept
/// inside it (a window taller or wider than the visible part gets the visible part's size).
pub fn centered_frame(visible: (f64, f64, f64, f64), w: f64, h: f64) -> (f64, f64, f64, f64) {
    let (vx, vy, vw, vh) = visible;
    let (w, h) = (w.min(vw).max(0.0), h.min(vh).max(0.0));
    (vx + (vw - w) / 2.0, vy + (vh - h) / 2.0, w, h)
}

/// Windows: makes `window` the foreground window (see `platform_win_monitors::take_foreground`);
/// `true` everywhere else, where the toolkit and the app activation give the keyboard.
pub fn take_foreground(window: &Window) -> bool {
    #[cfg(windows)]
    {
        crate::platform_win_monitors::take_foreground(window)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        true
    }
}

/// Makes `window` the frontmost, key window of this app and activates the app: for dialogs that
/// must never end up behind the library window (permissions, confirmations). When `visible` is
/// given (the visible frame of the pointer's display, global points) the window is first centered
/// in it, keeping its size. The window level is not changed: it behaves like a normal dialog and
/// does not float over other apps once the user switches away. Call from the main thread, after
/// the window exists (a spawned task or `cx.defer`, not inside the window's own update).
pub fn bring_to_front(window: &Window, visible: Option<(f64, f64, f64, f64)>) {
    if let (Some(v), Some((_, _, w, h))) = (visible, frame(window)) {
        let (x, y, w, h) = centered_frame(v, w, h);
        set_frame(window, x, y, w, h);
    }
    imp::bring_to_front(window);
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{Applied, Tweaks};
    use gpui::Window;
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSScreen, NSView, NSWindow, NSWindowSharingType, NSWindowStyleMask};
    use objc2_foundation::NSPoint;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    fn ns_window(window: &Window) -> Result<Retained<NSWindow>, String> {
        let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
        let RawWindowHandle::AppKit(h) = handle.as_raw() else {
            return Err("not an AppKit window".to_owned());
        };
        // SAFETY: `ns_view` is the live NSView GPUI owns for as long as `window` lives; it is only
        // borrowed for this call, on the main thread (GPUI calls us from its window update).
        let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
        view.window()
            .ok_or_else(|| "the view has no NSWindow".to_owned())
    }

    /// macOS takes the icon from the bundle.
    pub fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
        None
    }

    /// macOS pop-ups are non-activating panels already (GPUI).
    pub fn set_no_activate(_window: &Window) {}

    pub fn toasts_belong_in_window() -> bool {
        false
    }

    /// `NSWindow.sharingType` hides the pop-ups; nothing to cloak.
    pub fn needs_capture_cloak() -> bool {
        false
    }

    fn primary_height() -> Option<f64> {
        let mtm = MainThreadMarker::new()?;
        NSScreen::screens(mtm)
            .firstObject()
            .map(|s| s.frame().size.height)
    }

    pub fn apply(window: &Window, tweaks: Tweaks) -> Result<Applied, String> {
        let w = ns_window(window)?;
        let mut done = Applied::default();
        if tweaks.exclude_from_capture {
            w.setSharingType(NSWindowSharingType::None);
            done.excluded_from_capture = w.sharingType() == NSWindowSharingType::None;
        }
        if let Some(l) = tweaks.level {
            w.setLevel(l);
            // A titled window is clamped below the menu bar; a borderless one is not.
            w.setStyleMask(NSWindowStyleMask::Borderless);
        }
        if tweaks.no_shadow {
            w.setHasShadow(false);
            w.setOpaque(false);
            w.setBackgroundColor(Some(&objc2_app_kit::NSColor::clearColor()));
            w.invalidateShadow();
        }
        if tweaks.click_through {
            w.setIgnoresMouseEvents(true);
            done.click_through = w.ignoresMouseEvents();
        }
        Ok(done)
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CgRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    extern "C" {
        fn CGDisplayBounds(display: u32) -> CgRect;
    }

    pub fn pointer_display_id() -> Option<u32> {
        None
    }

    pub fn gpui_monitor_rects_px() -> Option<Vec<(u32, [i64; 4])>> {
        None
    }

    pub fn display_id_for_area(_bounds: [i64; 4]) -> Option<u32> {
        None
    }

    pub fn display_frame(id: u32) -> Option<(f64, f64, f64, f64)> {
        // SAFETY: `CGDisplayBounds` is a plain CoreGraphics query (linked by GPUI already) that
        // takes a display id by value and returns a struct of four doubles; an unknown id gives
        // a zero rectangle, which is rejected below.
        let r = unsafe { CGDisplayBounds(id) };
        (r.w > 0.0 && r.h > 0.0).then_some((r.x, r.y, r.w, r.h))
    }

    pub fn capture_window_id(window: &Window) -> Option<u32> {
        let w = ns_window(window).ok()?;
        // A window hidden from capture (`sharingType = none`) cannot be captured anyway.
        if w.sharingType() == NSWindowSharingType::None {
            return None;
        }
        crate::studio_window::capturable_id(w.windowNumber(), w.isVisible(), w.isMiniaturized())
    }

    pub fn set_ignores_mouse(window: &Window, ignore: bool) {
        if let Ok(w) = ns_window(window) {
            if w.ignoresMouseEvents() != ignore {
                w.setIgnoresMouseEvents(ignore);
            }
        }
    }

    pub fn reduce_motion() -> bool {
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }

    pub fn left_button_down() -> bool {
        objc2_app_kit::NSEvent::pressedMouseButtons() & 1 != 0
    }

    pub fn mouse_location() -> Option<(f64, f64)> {
        let h = primary_height()?;
        let p = objc2_app_kit::NSEvent::mouseLocation();
        Some((p.x, h - p.y))
    }

    pub fn set_level(window: &Window, level: isize) {
        if let Ok(w) = ns_window(window) {
            w.setLevel(level);
        }
    }

    pub fn raise_topmost(_window: &Window) {}

    pub fn native_id(_window: &Window) -> Option<isize> {
        None
    }

    pub fn describe_windows(_wins: &[(&str, isize)]) -> Vec<String> {
        Vec::new()
    }

    pub fn bring_to_front(window: &Window) {
        let (Ok(w), Some(mtm)) = (ns_window(window), MainThreadMarker::new()) else {
            return;
        };
        // Activate first (a login item or `open` leaves the app inactive), then order the window
        // in front of every other window of the app and of other apps' windows, and make it key.
        #[allow(deprecated)]
        objc2_app_kit::NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        w.orderFrontRegardless();
        w.makeKeyAndOrderFront(None);
    }

    pub fn px_rect_to_points(x: f64, y: f64, w: f64, h: f64) -> Option<(f64, f64, f64, f64)> {
        let mtm = MainThreadMarker::new()?;
        let screens = NSScreen::screens(mtm);
        let ph = screens.firstObject()?.frame().size.height;
        // The rectangle is in the physical px of the screen that has the status item: the screen
        // whose scale puts it inside its own frame.
        screens.iter().find_map(|s| {
            let k = s.backingScaleFactor();
            let f = s.frame();
            let (fx, fy) = (f.origin.x, ph - (f.origin.y + f.size.height));
            let (px, py) = (x / k, y / k);
            let inside = px >= fx && px < fx + f.size.width && py >= fy && py < fy + f.size.height;
            inside.then_some((px, py, w / k, h / k))
        })
    }

    pub fn visible_frame_at(x: f64, y: f64) -> Option<(f64, f64, f64, f64)> {
        let mtm = MainThreadMarker::new()?;
        let screens = NSScreen::screens(mtm);
        let ph = screens.firstObject()?.frame().size.height;
        screens.iter().find_map(|s| {
            let f = s.frame();
            let (fx, fy) = (f.origin.x, ph - (f.origin.y + f.size.height));
            if x < fx || x >= fx + f.size.width || y < fy || y >= fy + f.size.height {
                return None;
            }
            let v = s.visibleFrame();
            Some((
                v.origin.x,
                ph - (v.origin.y + v.size.height),
                v.size.width,
                v.size.height,
            ))
        })
    }

    pub fn move_to(window: &Window, x: f64, y: f64) {
        let (Ok(w), Some(h)) = (ns_window(window), primary_height()) else {
            return;
        };
        w.setFrameTopLeftPoint(NSPoint::new(x, h - y));
    }

    pub fn set_frame(window: &Window, x: f64, y: f64, w: f64, h: f64) {
        if let Ok(win) = ns_window(window) {
            native_set_frame(&win, x, y, w, h);
        }
    }

    pub type Native = Retained<NSWindow>;

    pub fn native(window: &Window) -> Option<Native> {
        ns_window(window).ok()
    }

    pub fn native_for_frame(window: &Window) -> Option<Native> {
        native(window)
    }

    pub fn native_set_frame(win: &Native, x: f64, y: f64, w: f64, h: f64) {
        use objc2_foundation::{NSRect, NSSize};
        let Some(ph) = primary_height() else { return };
        win.setFrame_display(
            NSRect::new(NSPoint::new(x, ph - y - h), NSSize::new(w, h)),
            true,
        );
    }

    pub fn native_bring_to_front(win: &Native, visible: Option<(f64, f64, f64, f64)>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if let Some(v) = visible {
            let f = win.frame();
            let (x, y, w, h) = super::centered_frame(v, f.size.width, f.size.height);
            native_set_frame(win, x, y, w, h);
        }
        #[allow(deprecated)]
        objc2_app_kit::NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        win.orderFrontRegardless();
        win.makeKeyAndOrderFront(None);
    }

    pub fn activate_app() -> bool {
        let Some(mtm) = MainThreadMarker::new() else {
            return false;
        };
        #[allow(deprecated)]
        objc2_app_kit::NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        true
    }

    pub fn frame(window: &Window) -> Option<(f64, f64, f64, f64)> {
        let w = ns_window(window).ok()?;
        let h = primary_height()?;
        let f = w.frame();
        Some((
            f.origin.x,
            h - (f.origin.y + f.size.height),
            f.size.width,
            f.size.height,
        ))
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{Applied, Tweaks};
    use gpui::Window;

    /// Linux has no per-window "exclude from capture" (X11 and Wayland offer none): the app
    /// hides its own pop-ups around a capture instead (`capture_cloak`), so the request counts
    /// as handled by that fallback and is not logged as a failure.
    #[cfg(target_os = "linux")]
    pub fn apply(_window: &Window, _tweaks: Tweaks) -> Result<Applied, String> {
        Ok(Applied::default())
    }

    /// Windows hides a window from capture with `WDA_EXCLUDEFROMCAPTURE` (Windows 10 version
    /// 2004 and later). On an older Windows the call fails and the window stays capturable; that
    /// is reported as "not excluded" and the caller logs it (the engine cannot exclude windows by
    /// pid on Windows, so there is no second line of defence). `click_through` makes the window
    /// layered, transparent and non-activating (`recording::zorder`); levels are a macOS tweak and
    /// stay unapplied; `no_shadow` asks Windows 11 for no border and square corners.
    #[cfg(windows)]
    pub fn apply(window: &Window, tweaks: Tweaks) -> Result<Applied, String> {
        use crate::platform_win_monitors as win;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
        };

        if !tweaks.exclude_from_capture && !tweaks.click_through && !tweaks.no_shadow {
            return Ok(Applied::default());
        }
        let hwnd = win::hwnd(window).ok_or_else(|| "not a Win32 window".to_owned())?;
        let mut done = Applied::default();
        if tweaks.no_shadow {
            // The macOS "no shadow" tweak; here it is the Windows 11 frame (border and corners).
            let _ = win::strip_frame(hwnd);
        }
        if tweaks.exclude_from_capture {
            // SAFETY: `hwnd` is the live top-level window GPUI owns for as long as `window`
            // lives; the call only sets a display affinity flag on it, from its own thread.
            let result = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
            done = super::applied_after_exclusion(tweaks, result.is_ok());
        }
        if tweaks.click_through {
            done.click_through = win::make_click_through(hwnd);
        }
        Ok(done)
    }

    #[cfg(windows)]
    pub fn set_no_activate(window: &Window) {
        if let Some(h) = crate::platform_win_monitors::hwnd(window) {
            if !crate::platform_win_monitors::make_no_activate(h) {
                log::warn!("a floating window could not be made non-activating");
            }
        }
    }

    #[cfg(not(windows))]
    pub fn set_no_activate(_window: &Window) {}

    #[cfg(not(any(target_os = "linux", windows)))]
    pub fn apply(_window: &Window, _tweaks: Tweaks) -> Result<Applied, String> {
        Err("hiding windows from capture is only built for macOS and Windows so far".to_owned())
    }

    /// The 128 px app icon for the X11 `_NET_WM_ICON` (Wayland takes the icon from the
    /// `.desktop` file that the app id names).
    #[cfg(target_os = "linux")]
    pub fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
        static ICON: &[u8] = include_bytes!("../assets/brand/app-icon-128.png");
        image::load_from_memory_with_format(ICON, image::ImageFormat::Png)
            .ok()
            .map(|i| std::sync::Arc::new(i.to_rgba8()))
    }

    #[cfg(not(target_os = "linux"))]
    pub fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
        None
    }

    #[cfg(target_os = "linux")]
    pub fn toasts_belong_in_window() -> bool {
        super::is_wayland_session(
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
            std::env::var("DISPLAY").ok().as_deref(),
        )
    }

    #[cfg(not(target_os = "linux"))]
    pub fn toasts_belong_in_window() -> bool {
        false
    }

    pub fn needs_capture_cloak() -> bool {
        cfg!(target_os = "linux")
    }

    #[cfg(windows)]
    pub use crate::platform_win_monitors::display_frame;

    #[cfg(not(windows))]
    pub fn display_frame(_id: u32) -> Option<(f64, f64, f64, f64)> {
        None
    }

    /// Windows: the window handle, so a frame can be set from a task after the window update
    /// (`SetWindowPos` sends the size to GPUI synchronously, as AppKit does).
    #[cfg(windows)]
    #[derive(Clone)]
    pub struct Native(isize);

    #[cfg(not(windows))]
    #[derive(Clone)]
    pub struct Native;

    /// No native window for activation and the like: Windows and Linux activate through GPUI.
    pub fn native(_window: &Window) -> Option<Native> {
        None
    }

    /// A handle that can only set the frame later (see [`NativeWindow::for_frame`]).
    #[cfg(windows)]
    pub fn native_for_frame(window: &Window) -> Option<Native> {
        crate::platform_win_monitors::hwnd(window).map(|h| Native(h.0 as isize))
    }

    #[cfg(not(windows))]
    pub fn native_for_frame(_window: &Window) -> Option<Native> {
        None
    }

    #[cfg(windows)]
    pub fn native_set_frame(win: &Native, x: f64, y: f64, w: f64, h: f64) {
        let hwnd = windows::Win32::Foundation::HWND(win.0 as *mut std::ffi::c_void);
        crate::platform_win_monitors::set_frame_hwnd(hwnd, x, y, w, h);
    }

    #[cfg(not(windows))]
    pub fn native_set_frame(_win: &Native, _x: f64, _y: f64, _w: f64, _h: f64) {}

    pub fn native_bring_to_front(_win: &Native, _visible: Option<(f64, f64, f64, f64)>) {}

    pub fn activate_app() -> bool {
        false
    }

    pub fn set_level(_window: &Window, _level: isize) {}

    #[cfg(windows)]
    pub fn raise_topmost(window: &Window) {
        if let Some(h) = crate::platform_win_monitors::hwnd(window) {
            crate::platform_win_monitors::raise_topmost(h);
        }
    }

    #[cfg(not(windows))]
    pub fn raise_topmost(_window: &Window) {}

    #[cfg(windows)]
    pub fn native_id(window: &Window) -> Option<isize> {
        crate::platform_win_monitors::hwnd(window).map(|h| h.0 as isize)
    }

    #[cfg(not(windows))]
    pub fn native_id(_window: &Window) -> Option<isize> {
        None
    }

    #[cfg(windows)]
    pub fn describe_windows(wins: &[(&str, isize)]) -> Vec<String> {
        crate::platform_win_monitors::describe_windows(wins)
    }

    #[cfg(not(windows))]
    pub fn describe_windows(_wins: &[(&str, isize)]) -> Vec<String> {
        Vec::new()
    }

    #[cfg(windows)]
    pub fn set_ignores_mouse(window: &Window, ignore: bool) {
        if let Some(h) = crate::platform_win_monitors::hwnd(window) {
            crate::platform_win_monitors::set_mouse_transparent(h, ignore);
        }
    }

    /// X11: an empty input region makes the window invisible to the pointer (clicks go to the
    /// window below); no region at all gives the window its whole rectangle back. Wayland: not
    /// available to a client here.
    #[cfg(target_os = "linux")]
    pub fn set_ignores_mouse(window: &Window, ignore: bool) {
        use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
        use x11rb::protocol::xproto::ClipOrdering;
        let Some(id) = super::x11_window_id(window) else {
            return;
        };
        let Ok((conn, _)) = x11rb::connect(None) else {
            return;
        };
        // `check` waits for the server's answer, so the request is processed (and an error shows)
        // before the connection closes.
        let r = if ignore {
            conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, id, 0, 0, &[])
                .map(|c| c.check())
        } else {
            conn.shape_mask(SO::SET, SK::INPUT, id, 0, 0, x11rb::NONE)
                .map(|c| c.check())
        };
        log::debug!("x11 input shape of window {id} (ignore {ignore}): {r:?}");
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    pub fn set_ignores_mouse(_window: &Window, _ignore: bool) {}

    #[cfg(windows)]
    pub use crate::platform_win_monitors::mouse_location;

    #[cfg(not(windows))]
    pub fn mouse_location() -> Option<(f64, f64)> {
        None
    }

    pub fn reduce_motion() -> bool {
        false
    }

    #[cfg(windows)]
    pub use crate::platform_win_monitors::{
        display_id_for_area, gpui_monitor_rects_px, left_button_down, pointer_display_id,
    };

    #[cfg(not(windows))]
    pub fn gpui_monitor_rects_px() -> Option<Vec<(u32, [i64; 4])>> {
        None
    }

    #[cfg(not(windows))]
    pub fn pointer_display_id() -> Option<u32> {
        None
    }

    #[cfg(not(windows))]
    pub fn display_id_for_area(_bounds: [i64; 4]) -> Option<u32> {
        None
    }

    #[cfg(not(windows))]
    pub fn left_button_down() -> bool {
        false
    }

    pub fn bring_to_front(_window: &Window) {}

    pub fn capture_window_id(_window: &Window) -> Option<u32> {
        None
    }

    #[cfg(windows)]
    pub use crate::platform_win_monitors::rect_px_to_points as px_rect_to_points;

    #[cfg(not(windows))]
    pub fn px_rect_to_points(_x: f64, _y: f64, _w: f64, _h: f64) -> Option<(f64, f64, f64, f64)> {
        None
    }

    #[cfg(windows)]
    pub use crate::platform_win_monitors::visible_frame_at;

    #[cfg(not(windows))]
    pub fn visible_frame_at(_x: f64, _y: f64) -> Option<(f64, f64, f64, f64)> {
        None
    }

    #[cfg(windows)]
    pub use crate::platform_win_monitors::move_to;

    #[cfg(not(windows))]
    pub fn move_to(_window: &Window, _x: f64, _y: f64) {}

    #[cfg(windows)]
    pub use crate::platform_win_monitors::set_frame;

    #[cfg(not(windows))]
    pub fn set_frame(_window: &Window, _x: f64, _y: f64, _w: f64, _h: f64) {}

    #[cfg(windows)]
    pub use crate::platform_win_monitors::frame;

    #[cfg(not(windows))]
    pub fn frame(_window: &Window) -> Option<(f64, f64, f64, f64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{
        applied_after_exclusion, centered_frame, fit_to_display, is_wayland_session, Tweaks,
    };

    #[test]
    fn the_session_type_decides_wayland() {
        assert!(is_wayland_session(Some("wayland"), Some("wayland-0"), None));
        assert!(is_wayland_session(
            Some("wayland"),
            Some("wayland-0"),
            Some(":0")
        ));
        assert!(!is_wayland_session(Some("wayland"), None, None));
        assert!(!is_wayland_session(
            Some("x11"),
            Some("wayland-0"),
            Some(":0")
        ));
        // No session type: a Wayland display without an X11 one.
        assert!(is_wayland_session(None, Some("wayland-0"), None));
        assert!(!is_wayland_session(None, Some("wayland-0"), Some(":0")));
        assert!(!is_wayland_session(None, None, Some(":0")));
        assert!(!is_wayland_session(None, Some(""), None));
    }

    #[test]
    fn centers_in_the_visible_frame() {
        let v = (0.0, 25.0, 1440.0, 800.0);
        assert_eq!(
            centered_frame(v, 640.0, 400.0),
            (400.0, 225.0, 640.0, 400.0)
        );
    }

    #[test]
    fn follows_a_display_with_a_negative_origin() {
        let v = (-1920.0, -200.0, 1920.0, 1080.0);
        assert_eq!(
            centered_frame(v, 640.0, 720.0),
            (-1280.0, -20.0, 640.0, 720.0)
        );
    }

    #[test]
    fn clamps_to_a_short_display() {
        let v = (0.0, 25.0, 1280.0, 600.0);
        assert_eq!(centered_frame(v, 640.0, 720.0), (320.0, 25.0, 640.0, 600.0));
        assert_eq!(
            centered_frame(v, 2000.0, 100.0),
            (0.0, 275.0, 1280.0, 100.0)
        );
    }

    /// A 1920x1080 display at 150 % is 1280x720 logical px: the 1180x760 Studio window must fit
    /// (title bar above the screen on the Windows test laptop), and a big display leaves it alone.
    #[test]
    fn a_window_fits_its_display() {
        let (wanted, min) = ((1180., 760.), (720., 480.));
        assert_eq!(
            fit_to_display(wanted, min, Some((1280., 720.))),
            (1180., 624.)
        );
        assert_eq!(
            fit_to_display(wanted, min, Some((1440., 900.))),
            (1180., 760.)
        );
        assert_eq!(fit_to_display(wanted, min, Some((2560., 1440.))), wanted);
        // A narrow display: the width follows.
        assert_eq!(
            fit_to_display(wanted, min, Some((1024., 768.))),
            (992., 672.)
        );
        // Smaller than the minimum size: the minimum wins, nothing smaller is asked for.
        assert_eq!(fit_to_display(wanted, min, Some((640., 480.))), min);
        // No display known: unchanged.
        assert_eq!(fit_to_display(wanted, min, None), wanted);
    }

    #[test]
    fn exclusion_counts_only_when_asked_for_and_accepted() {
        let ask = Tweaks {
            exclude_from_capture: true,
            click_through: true,
            ..Tweaks::default()
        };
        let done = applied_after_exclusion(ask, true);
        assert!(done.excluded_from_capture);
        assert!(!done.click_through, "click-through is not applied here");
        // Windows before 10 version 2004 refuses the flag: not excluded, reported as such.
        assert!(!applied_after_exclusion(ask, false).excluded_from_capture);
        // Not asked for: never reported as excluded.
        assert!(!applied_after_exclusion(Tweaks::default(), true).excluded_from_capture);
    }
}
