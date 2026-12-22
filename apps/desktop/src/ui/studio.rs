//! The Studio window: sidebar plus the routed main area (library, editor placeholder,
//! settings). Studio mode is flat (DESIGN section 1): tone separates panels, no shadows.

use gpui::{
    actions, div, prelude::*, px, AnyElement, App, Context, Entity, FocusHandle, KeyBinding, Menu,
    MenuItem, Render, Role, Subscription, Window,
};

use cm_i18n::{tr, tr_ctx};

use crate::agent_status::{self, McpStatus};
use crate::backend::Backend;
use crate::nav;
use crate::theme::{scale, type_scale, Theme};
use crate::ui::ai_view::AiPage;
use crate::ui::app::{self, AppHandle, AppModel, Command, Route};
use crate::ui::editor_view::EditorView;
use crate::ui::library_view::LibraryView;
use crate::ui::paint::{rgba_of, ui_features, UI_FONT};
use crate::ui::permissions_view::PermissionsScreen;
use crate::ui::publish_sheet::PublishPage;
use crate::ui::recording::details::RecordingDetails;
use crate::ui::recording_editor::RecordingEditor;
use crate::ui::settings_view::SettingsView;
use crate::ui::sidebar::{sidebar, SidebarProps};

/// The active Studio theme (light or dark), read by every Studio view.
#[derive(Clone, Copy)]
pub struct ThemeGlobal(pub Theme);

/// What the sidebar's Long Shot and Click Guide tiles need (board S14): which capture runs and why
/// one cannot start. The reasons are the launcher rows' (`recording_off`, `guide_off`).
fn dock_facts(app: &Entity<AppModel>, cx: &App) -> crate::nav::DockFacts {
    use std::sync::OnceLock;
    // Whether the session delivers click events does not change while the app runs (Wayland or
    // not); the macOS permission case is a card, not a reason (`preflight::disabled_reason`).
    static NO_CLICKS: OnceLock<bool> = OnceLock::new();
    let backend = app.read(cx).backend.clone();
    crate::nav::DockFacts {
        long_shot_running: crate::ui::long_shot::is_running(cx),
        guide_running: crate::ui::guide_view::hud::is_running(cx),
        recording_running: crate::ui::recording::is_active(app, cx),
        capture_blocker: backend
            .daemon
            .is_none()
            .then(|| cm_i18n::tr!("Library unavailable")),
        guide_blocker: backend.recording_blocker().map(|b| match b {
            crate::backend::RecordingBlocker::NotAvailableYet => cm_i18n::tr!("Not available yet"),
            crate::backend::RecordingBlocker::NoLibrary => cm_i18n::tr!("Library unavailable"),
        }),
        no_click_events: *NO_CLICKS
            .get_or_init(|| crate::ui::guide_view::preflight::disabled_reason().is_some()),
    }
}

actions!(
    cm_desktop,
    [
        FocusSearch,
        OpenExport,
        ShowLibrary,
        ShowSettings,
        NewClickGuide,
        NewClickGuideWindow,
        LongShotAction,
        QuickCaptureAction,
        ImportMedia,
        QuitApp,
        CloseWindow,
        FocusNext,
        FocusPrev,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        OpenSelected,
        ClearSelection,
    ]
);

pub const SIDEBAR_WIDTH: f32 = scale::SIDEBAR_W;

/// Key bindings and the app menu. `secondary` is Cmd on macOS and Ctrl on Windows.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("secondary-f", FocusSearch, None),
        // EXP-5: opens the Export popover on a recording page or in its editor.
        KeyBinding::new("secondary-e", OpenExport, None),
        // Not while the Quick Capture bar is focused: there Ctrl+1 picks the first preset (QC-1.AC17).
        KeyBinding::new("secondary-1", ShowLibrary, Some("!QuickCapture")),
        KeyBinding::new("secondary-,", ShowSettings, None),
        KeyBinding::new("secondary-i", ImportMedia, None),
        KeyBinding::new("secondary-q", QuitApp, None),
        KeyBinding::new("secondary-w", CloseWindow, None),
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
        KeyBinding::new("left", SelectLeft, Some("LibraryList")),
        KeyBinding::new("right", SelectRight, Some("LibraryList")),
        KeyBinding::new("up", SelectUp, Some("LibraryList")),
        KeyBinding::new("down", SelectDown, Some("LibraryList")),
        KeyBinding::new("enter", OpenSelected, Some("LibraryList")),
        // S15: Esc clears the ticks (and closes an open card menu first).
        KeyBinding::new("escape", ClearSelection, Some("LibraryList")),
    ]);
    cx.set_menus(app_menus());
}

/// The entries of the app menu, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMenuEntry {
    QuickCapture,
    Library,
    LongShot,
    NewClickGuide,
    ClickGuideOfWindow,
    Import,
    Settings,
    Separator,
    Quit,
}

pub fn app_menu_plan() -> Vec<AppMenuEntry> {
    vec![
        AppMenuEntry::QuickCapture,
        AppMenuEntry::Library,
        AppMenuEntry::LongShot,
        AppMenuEntry::NewClickGuide,
        AppMenuEntry::ClickGuideOfWindow,
        AppMenuEntry::Import,
        AppMenuEntry::Settings,
        AppMenuEntry::Separator,
        AppMenuEntry::Quit,
    ]
}

/// The menu bar in the current UI language. Rebuilt by `app::apply_language` on a language switch
pub fn app_menus() -> Vec<Menu> {
    let items = app_menu_plan().into_iter().map(|e| match e {
        AppMenuEntry::QuickCapture => {
            MenuItem::action(tr!("Quick Capture\u{2026}"), QuickCaptureAction)
        }
        AppMenuEntry::Library => MenuItem::action(tr_ctx!("menu", "Library"), ShowLibrary),
        // Native menus cannot draw the pill: the item text carries " (Preview)" (design S24).
        AppMenuEntry::LongShot => MenuItem::action(
            crate::ui::preview_label::menu_text(&tr_ctx!("menu", "Long Shot")),
            LongShotAction,
        ),
        AppMenuEntry::NewClickGuide => MenuItem::action(
            crate::ui::preview_label::menu_text(&tr_ctx!("menu", "New Click Guide")),
            NewClickGuide,
        ),
        AppMenuEntry::ClickGuideOfWindow => MenuItem::action(
            crate::ui::preview_label::menu_text(&tr_ctx!(
                "menu",
                "Click Guide of a window\u{2026}"
            )),
            NewClickGuideWindow,
        ),
        AppMenuEntry::Import => {
            MenuItem::action(tr_ctx!("menu", "Import file\u{2026}"), ImportMedia)
        }
        AppMenuEntry::Settings => {
            MenuItem::action(tr_ctx!("menu", "Settings\u{2026}"), ShowSettings)
        }
        AppMenuEntry::Separator => MenuItem::separator(),
        AppMenuEntry::Quit => MenuItem::action(tr!("Quit CaptureMann"), QuitApp),
    });
    vec![Menu::new("CaptureMann").items(items)]
}

/// Registers the global action handlers that work with no window open (menu bar items).
pub fn install_app_actions(cx: &mut App) {
    cx.on_action(
        |_: &QuitApp, cx| match cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
            Some(app) => app::quit(&app, cx),
            None => cx.quit(),
        },
    );
    cx.on_action(|_: &ShowLibrary, cx| {
        if let Some(app) = cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
            app::handle_command(&app, Command::ShowLibrary, cx);
        }
    });
    cx.on_action(|_: &NewClickGuide, cx| {
        if let Some(app) = cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
            app::handle_command(&app, Command::NewClickGuide, cx);
        }
    });
    cx.on_action(|_: &NewClickGuideWindow, cx| {
        if let Some(app) = cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
            app::handle_command(&app, Command::NewClickGuideWindow, cx);
        }
    });
    cx.on_action(|_: &QuickCaptureAction, cx| {
        if let Some(app) = cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
            crate::ui::quick_window::toggle(&app, crate::ui::quick_window::Anchor::Pointer, cx);
        }
    });
    cx.on_action(|_: &LongShotAction, cx| {
        if let Some(app) = cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
            app::handle_command(&app, Command::LongShot, cx);
        }
    });
    cx.on_action(|_: &ImportMedia, cx| {
        if let Some(app) = cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
            app::handle_command(&app, Command::ImportFiles(Vec::new()), cx);
        }
    });
    cx.on_action(|_: &ShowSettings, cx| {
        if let Some(app) = cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
            app::handle_command(&app, Command::ShowSettings, cx);
        }
    });
}

pub struct Studio {
    app: Entity<AppModel>,
    library: Entity<LibraryView>,
    settings: Entity<SettingsView>,
    permissions: Entity<PermissionsScreen>,
    editor: Entity<EditorView>,
    details: Entity<RecordingDetails>,
    guide: Entity<crate::ui::guide_view::GuideView>,
    rec_editor: Entity<RecordingEditor>,
    publish: Entity<PublishPage>,
    ai: Entity<AiPage>,
    ask: Entity<crate::ui::ask_view::AskPage>,
    /// The import sheet (IMP-5), drawn over the window while it is open.
    import_sheet: Entity<crate::ui::import_sheet::ImportSheetView>,
    /// The Export selected sheet (BLK-1) and the Make a board sheet (BRD-1).
    bulk_sheet: Entity<crate::ui::bulk_sheet::BulkSheetView>,
    board_sheet: Entity<crate::ui::board_sheet::BoardSheetView>,
    /// The Export popover (EXP-5), drawn over the window while it is open.
    export_popover: Entity<crate::ui::export_popover::ExportPopoverView>,
    /// The toast cards drawn inside this window (Wayland banners, `AppModel::toasts_in_studio`).
    toast_host: Entity<crate::ui::toast_window::ToastHost>,
    /// The recording controls where a floating HUD would end up in the video (Linux).
    rec_banner: Entity<crate::ui::recording::banner::RecordingBanner>,
    /// The kind the library view was last set for (All, Recordings or Screenshots).
    shown: Option<crate::library::Filter>,
    focus: FocusHandle,
    /// The rail's scroll position (0.3.6 P-6).
    rail_scroll: gpui::ScrollHandle,
    /// The sidebar's Record… button (its timer ticks without redrawing the window).
    record_button: Entity<crate::ui::sidebar::RecordButton>,
    _subs: Vec<Subscription>,
}

impl Studio {
    /// Cmd/Ctrl+E: the Export popover for the recording on screen (its page or its editor). An
    /// audio recording has its own Export audio sheet; nothing happens there.
    fn open_export(&mut self, cx: &mut Context<Self>) {
        let route = self.app.read(cx).route.clone();
        let ctx = match route {
            Route::Recording(_) => self.details.read(cx).export_context(cx),
            Route::RecordingEditor(_) => self.rec_editor.read(cx).export_context(cx),
            _ => None,
        };
        if let Some(c) = ctx {
            let app = self.app.clone();
            cx.defer(move |cx| crate::ui::export_popover::open(&app, c, cx));
        }
    }

    pub fn new(app: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let library = cx.new(|cx| LibraryView::new(app.clone(), window, cx));
        let settings = cx.new(|cx| SettingsView::new(app.clone(), cx));
        let permissions = cx.new(|cx| PermissionsScreen::new(app.clone(), cx));
        let editor = cx.new(|cx| EditorView::new(app.clone(), cx));
        let details = cx.new(|cx| RecordingDetails::new(app.clone(), cx));
        let guide = cx.new(|cx| crate::ui::guide_view::GuideView::new(app.clone(), cx));
        let rec_editor = cx.new(|cx| RecordingEditor::new(app.clone(), cx));
        let publish = cx.new(|cx| PublishPage::new(app.clone(), cx));
        let ai = cx.new(|cx| AiPage::new(app.clone(), cx));
        let ask = cx.new(|cx| crate::ui::ask_view::AskPage::new(app.clone(), cx));
        let import_sheet =
            cx.new(|cx| crate::ui::import_sheet::ImportSheetView::new(app.clone(), cx));
        let bulk_sheet = cx.new(|cx| crate::ui::bulk_sheet::BulkSheetView::new(app.clone(), cx));
        let board_sheet = cx.new(|cx| crate::ui::board_sheet::BoardSheetView::new(app.clone(), cx));
        let export_popover =
            cx.new(|cx| crate::ui::export_popover::ExportPopoverView::new(app.clone(), cx));
        let focus = cx.focus_handle();
        let toast_host = cx.new(|cx| crate::ui::toast_window::ToastHost::new(app.clone(), cx));
        let rec_banner =
            cx.new(|cx| crate::ui::recording::banner::RecordingBanner::new(app.clone(), cx));
        let record_button = cx.new(|cx| crate::ui::sidebar::RecordButton::new(app.clone(), cx));
        let app2 = app.clone();
        let app3 = app.clone();
        let rec_for_scrim = app.read(cx).rec.clone();
        let subs = vec![
            cx.observe(&app, |_, _, cx| cx.notify()),
            // The Record sheet opening or closing dims or clears the main window.
            cx.observe(&rec_for_scrim, |_, _, cx| cx.notify()),
            window.observe_window_appearance(move |_, cx| app::apply_theme(&app2, cx)),
            // R1-6: when the window comes to the front, look at the bundle folders (throttled).
            cx.observe_window_activation(window, move |_, window, cx| {
                if window.is_window_active() {
                    app::request_rescan(&app3, false, cx);
                }
            }),
        ];
        // Land on the search box, the most common first action.
        let search = library.read(cx).search_focus(cx);
        window.focus(&search, cx);
        Studio {
            app,
            library,
            settings,
            permissions,
            editor,
            details,
            guide,
            rec_editor,
            publish,
            ai,
            ask,
            import_sheet,
            bulk_sheet,
            board_sheet,
            export_popover,
            toast_host,
            rec_banner,
            shown: None,
            focus,
            rail_scroll: gpui::ScrollHandle::new(),
            record_button,
            _subs: subs,
        }
    }
}

/// MCP status from the embedded daemon (see `agent_status`).
pub fn agent_status_of(backend: &Backend) -> McpStatus {
    let activity = backend
        .daemon
        .as_ref()
        .map(|d| d.activity())
        .unwrap_or_default();
    agent_status::derive(
        backend.daemon.is_some(),
        backend.endpoint.is_some(),
        backend.ipc_failure,
        &activity,
    )
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.global::<ThemeGlobal>().0;
        let (route, counts, platform, shortcuts, library_route) = {
            let m = self.app.read(cx);
            (
                m.route.clone(),
                // The amber dot on All captures follows the library's own "Needs attention" count
                // once the library view has read it, so the dot and the chip never disagree.
                crate::nav::NavCounts {
                    attention: m.attention.or(m.counts.attention),
                    ..m.counts
                },
                m.platform,
                m.shortcuts.clone(),
                m.library_route.clone(),
            )
        };
        // A pending "open this settings page" request is taken before the sidebar is drawn, so the
        // highlighted section and the page agree.
        if route == Route::Settings {
            self.settings.update(cx, |s, cx| s.sync_request(cx));
        }
        let section = self.settings.read(cx).current_section(&route);
        let audio_open = matches!(route, Route::RecordingEditor(_))
            && self
                .rec_editor
                .read(cx)
                .audio_open(&self.app.read(cx).library_route);
        let status = agent_status_of(&self.app.read(cx).backend);
        let dock = dock_facts(&self.app, cx);
        let sidebar = sidebar(
            &t,
            &SidebarProps {
                route: route.clone(),
                counts,
                platform,
                shortcuts,
                status,
                library_route,
                section,
                audio_open,
                dock,
                rail_scroll: self.rail_scroll.clone(),
                width: f32::from(window.viewport_size().width),
                record: self.record_button.clone(),
                version_dot: crate::ui::sidebar::version_unseen(&self.app, cx),
            },
            &self.app,
            &self.settings,
        );

        if !matches!(route, Route::Editor(_)) && self.editor.read(cx).is_open() {
            self.editor.update(cx, |e, cx| e.close(cx));
        }
        if !matches!(route, Route::RecordingEditor(_)) && self.rec_editor.read(cx).is_open() {
            self.rec_editor.update(cx, |e, cx| e.close(cx));
        }
        if !matches!(route, Route::Guide(_)) {
            self.guide.update(cx, |g, _| {
                g.release_pictures();
            });
        }
        if !matches!(route, Route::Publish(_)) && self.publish.read(cx).is_open() {
            self.publish.update(cx, |p, cx| p.close(cx));
        }
        let main: AnyElement = match &route {
            Route::Library
            | Route::Screenshots
            | Route::Recordings
            | Route::Audio
            | Route::Guides => {
                // The three library pages share the grid; entering one shows its kind.
                let filter = nav::library_filter(&route).unwrap_or(crate::library::Filter::All);
                if self.shown != Some(filter) {
                    self.shown = Some(filter);
                    self.library.update(cx, |l, cx| l.show_kind(filter, cx));
                }
                // An old Published deep link: Recordings with the Published filter on (S22).
                if self
                    .app
                    .update(cx, |m, _| std::mem::take(&mut m.show_published))
                {
                    self.shown = Some(filter);
                    self.library.update(cx, |l, cx| l.show_published(cx));
                }
                // The title row, the chips and the "no speech model" hint are the library view's own.
                self.library.clone().into_any_element()
            }
            Route::Recording(id) => {
                self.details.update(cx, |d, cx| d.set_capture(id, cx));
                self.details.clone().into_any_element()
            }
            Route::Guide(id) => {
                self.guide.update(cx, |g, cx| g.set_guide(id, cx));
                self.guide.clone().into_any_element()
            }
            Route::RecordingEditor(id) => {
                self.rec_editor.update(cx, |e, cx| e.set_capture(id, cx));
                // A citation of Ask your recordings opens the recording at its moment.
                let seek = self.app.update(cx, |m, _| match m.open_seek.take() {
                    Some((cid, ms)) if &cid == id => Some(ms),
                    other => {
                        m.open_seek = other;
                        None
                    }
                });
                if let Some(ms) = seek {
                    self.rec_editor.update(cx, |e, cx| e.seek_ms(ms, cx));
                }
                self.rec_editor.clone().into_any_element()
            }
            Route::Publish(id) => {
                self.publish.update(cx, |p, cx| p.set_capture(id, cx));
                self.publish.clone().into_any_element()
            }
            Route::Settings | Route::Destinations | Route::Agents => {
                self.settings.clone().into_any_element()
            }
            Route::Ai => self.ai.clone().into_any_element(),
            Route::Ask => self.ask.clone().into_any_element(),
            Route::Permissions => self.permissions.clone().into_any_element(),
            Route::Editor(id) => {
                self.editor.update(cx, |e, cx| e.set_capture(id, cx));
                self.editor.clone().into_any_element()
            }
        };

        let app = self.app.clone();
        let library = self.library.clone();
        let app_for_search = app.clone();
        let dim = {
            let m = self.app.read(cx);
            modal_dim_wanted(m.rec.read(cx).sheet_win.is_some(), m.confirms_open())
        };
        let banners = self.app.read(cx).toasts_in_studio();
        let root = div()
            .id("studio")
            .role(Role::Application)
            .aria_label(tr!("CaptureMann Studio"))
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrev, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|this, _: &OpenExport, _, cx| this.open_export(cx)))
            .on_action(move |_: &FocusSearch, window, cx| {
                // The search field belongs to the library: land on All captures unless a library
                // page is already showing.
                if !nav::is_library_page(&app_for_search.read(cx).route) {
                    app::set_route(&app_for_search, Route::Library, cx);
                }
                let f = library.read(cx).search_focus(cx);
                window.focus(&f, cx);
            })
            .on_action(cx.listener(|this, _: &ShowLibrary, _, cx| {
                app::set_route(&this.app, Route::Library, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowSettings, _, cx| {
                app::set_route(&this.app, Route::Settings, cx)
            }))
            .on_action(cx.listener(|this, _: &ImportMedia, _, cx| {
                crate::ui::import_actions::open(&this.app, Vec::new(), cx)
            }))
            // Files dragged from Finder: counted for the overlay while they move, imported when
            // dropped (folders are skipped, board I1).
            .on_drag_move::<gpui::ExternalPaths>({
                let app = self.app.clone();
                move |ev, _, cx| {
                    let paths = ev.drag(cx).paths().to_vec();
                    let counts = crate::import_flow::count_drop(&paths, |p| p.is_dir());
                    app.update(cx, |m, cx| {
                        if m.import.hover.as_ref() != Some(&counts) {
                            m.import.hover = Some(counts);
                            cx.notify();
                        }
                    });
                }
            })
            .on_drop::<gpui::ExternalPaths>({
                let app = self.app.clone();
                move |paths, _, cx| {
                    app.update(cx, |m, cx| {
                        m.import.hover = None;
                        cx.notify();
                    });
                    crate::ui::import_actions::add_paths(&app, paths.paths().to_vec(), cx);
                }
            })
            .on_action(|_: &QuitApp, _, cx| {
                match cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
                    Some(app) => app::quit(&app, cx),
                    None => cx.quit(),
                }
            })
            .on_action(|_: &CloseWindow, window, _| crate::surfaces::close_self(window))
            .size_full()
            .relative()
            .flex()
            .bg(rgba_of(t.ground))
            .text_color(rgba_of(t.text))
            .font_family(UI_FONT)
            .font_features(ui_features())
            .text_size(px(type_scale::UI))
            // Every route has a sidebar: the full app one, the 64 px rail on the full-window
            // pages, or the settings one.
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.rec_banner.clone())
                    .child(div().flex_1().min_h(px(0.)).child(main)),
            )
            .child(
                crate::ui::import_sheet::drop_overlay(&t, self.app.read(cx).import.hover.as_ref())
                    .drag_over::<gpui::ExternalPaths>(|s, _, _, _| s.visible()),
            )
            .when(self.app.read(cx).import.sheet.is_some(), |d| {
                d.child(modal_layer(self.import_sheet.clone()))
            })
            .when(self.app.read(cx).bulk.sheet.is_some(), |d| {
                d.child(modal_layer(self.bulk_sheet.clone()))
            })
            .when(self.app.read(cx).bulk.board.is_some(), |d| {
                d.child(modal_layer(self.board_sheet.clone()))
            })
            .when(self.app.read(cx).export_popover.is_some(), |d| {
                d.child(modal_layer(self.export_popover.clone()))
            })
            .children(crate::ui::preview_label::card_overlay(&self.app, &t, cx).map(modal_layer))
            // Board R9/R20: the app behind a pop-up sheet or dialog is greyed out, and a click on
            // it does nothing (the pop-up is a window of its own, so this is only a tint here).
            .when(dim, |d| {
                d.child(modal_layer(
                    div()
                        .id("modal-scrim")
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .bg(rgba_of(t.modal_scrim))
                        .occlude(),
                ))
            })
            // Wayland: toasts are banners in this window while it exists (a separate
            // toast window would take focus there). The host draws only the cards.
            .when(banners, |d| {
                d.child(
                    div()
                        .absolute()
                        .right_0()
                        .bottom(px(16.))
                        .w(px(crate::toast::TOAST_WIDTH))
                        .child(self.toast_host.clone()),
                )
            });
        // Client-side title bar, edges and corners where the compositor draws none (GNOME).
        crate::ui::csd::frame(window, &t, root.into_any_element())
    }
}

/// Whether the main window is dimmed: the Record sheet or a confirmation dialog is open.
/// The window picker and the launcher are not (their boards show the real desktop behind them).
pub(crate) fn modal_dim_wanted(sheet_open: bool, confirms_open: usize) -> bool {
    sheet_open || confirms_open > 0
}

/// Sheets, popovers and the scrim are drawn in a deferred layer above the sidebar's own deferred
/// Preview tags (priority 1), so those tags never show through a sheet (0.3.5 Q-2).
fn modal_layer(el: impl gpui::IntoElement) -> impl gpui::IntoElement {
    gpui::deferred(el).with_priority(MODAL_PRIORITY)
}

/// Above the sidebar's tags (1) and below nothing else in this window.
const MODAL_PRIORITY: usize = 10;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_window_is_dimmed_only_behind_the_sheet_or_a_dialog() {
        assert!(!modal_dim_wanted(false, 0));
        assert!(modal_dim_wanted(true, 0));
        assert!(modal_dim_wanted(false, 1));
        assert!(modal_dim_wanted(true, 2));
    }

    /// I18N P2: the menu bar is built by one function (rebuilt on a language switch); in English
    /// it has the same items as before.
    #[test]
    fn the_menu_bar_has_the_app_menu() {
        let menus = app_menus();
        assert_eq!(menus.len(), 1);
        assert_eq!(menus[0].name.as_ref(), "CaptureMann");
        // Quick Capture, Library, Long Shot, New Click Guide, Click Guide of a window, Import,
        // Settings, a separator and Quit.
        assert_eq!(menus[0].items.len(), 9);
    }
}

#[cfg(test)]
mod app_menu_tests {
    use super::*;

    #[test]
    fn quick_capture_is_the_first_item_of_the_app_menu() {
        let plan = app_menu_plan();
        assert_eq!(plan[0], AppMenuEntry::QuickCapture);
        assert_eq!(plan.last(), Some(&AppMenuEntry::Quit));
    }
}
