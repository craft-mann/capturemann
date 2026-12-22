//! Library view (LIB-1, LIB-2), redesign board R1: the title row (title, real count, search), the
//! Uploaded and Published chips and the sort bar, status banners, and a virtualized grid of
//! 16:10 thumbnails grouped under day headers when sorting by date (OD-20: no hero row).

use gpui::{
    anchored, deferred, div, img, list, point, prelude::*, px, Anchor, AnyElement, ClickEvent,
    Context, Entity, FocusHandle, FontWeight, ListAlignment, ListState, MouseButton, ObjectFit,
    Pixels, Point, Render, Role, SharedString, Subscription, Task, Toggled, WeakEntity, Window,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;
use time::OffsetDateTime;

use cm_i18n::{tr, tr_ctx, trn};

use crate::ai::models::NoticeSite;
use crate::backend::Backend;
use crate::daemon_text::{AppNote, ErrorNote};
use crate::library::{
    columns_for_width, format_duration, format_size, kind_counts, row_of_item, CaptureItem,
    CardAction, Chip, EmptyKind, Filter, Kind, LibraryState, LibraryStatus, LocalClock, Row,
    SortKey, GRID_GAP,
};
use crate::nav::{self, NavCounts};
use crate::overlay::CaptureMode;
use crate::shortcuts::ShortcutAction;
use crate::theme::{scale, type_scale, Color, Theme};
use crate::ui::app::{self, AppModel, Command, Route};
use crate::ui::audio_cache::{self, AudioCache};
use crate::ui::bar_layout;
use crate::ui::components::{
    button, button_with_icon, icon, icon_size, keycap, keycaps, shrink_text, status_pill,
    ButtonKind,
};
use crate::ui::field_style::{FieldTokens, FIELD_H};
use crate::ui::kit::{callout, Tone};
use crate::ui::paint::{rgba_of, TextExt};
use crate::ui::settings::widgets::small_button;
use crate::ui::studio::{
    ClearSelection, OpenSelected, SelectDown, SelectLeft, SelectRight, SelectUp, ThemeGlobal,
    SIDEBAR_WIDTH,
};
use crate::ui::text_field::{CaretAt, TextField, TextFieldEvent};
use crate::ui::thumbs::{Thumb, ThumbCache};
use crate::ui::tooltip::tip;

/// Side padding of the page (board: 26 top, 32 sides).
const PAGE_PADDING: f32 = 32.;
/// Page title size (board: 30 / 600).
const HEADLINE: f32 = 30.;
/// Thumbnail aspect (board: 16:10).
const THUMB_ASPECT: f32 = 10. / 16.;
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(150);
/// How long the first load of the library may take before it is reported as failed.
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);

/// Whether the Rename dialog may go ahead: the name is not empty (blank counts as empty) and is
/// not the title the capture already has.
fn rename_allowed(typed: &str, current: &str) -> bool {
    let typed = typed.trim();
    !typed.is_empty() && typed != current.trim()
}

/// The context menu of one card (LIB-1), at a window position.
struct CardMenu {
    ix: usize,
    at: Point<Pixels>,
    /// Which corner of the menu sits at `at`: the top left for a right click, the top right for
    /// the "..." button (the menu opens below it, flush with its right edge).
    anchor: Anchor,
    /// The Rename box is showing instead of the actions.
    renaming: bool,
}

pub struct LibraryView {
    app: Entity<AppModel>,
    menu: Option<CardMenu>,
    rename_input: Entity<TextField>,
    /// Why the daemon refused the name in the Rename dialog; shown under the field.
    rename_error: Option<String>,
    /// A rename call is running: Enter and the button wait for its answer.
    rename_busy: bool,
    state: LibraryState,
    items: Arc<Vec<CaptureItem>>,
    /// The rows of the list: day headers (date sort) and grid runs, rebuilt when the items, the
    /// sort or the column count change.
    rows: Arc<Vec<Row>>,
    search: Entity<TextField>,
    thumbs: Entity<ThumbCache>,
    /// Waveform bars and status badges of the audio cards (VOC-1.AC10).
    audio: Entity<AudioCache>,
    list: ListState,
    list_focus: FocusHandle,
    cols: usize,
    rows_dirty: bool,
    /// Import cards that have no capture in the list yet (see `ImportUi::pending_cards`).
    pending: Arc<Vec<(usize, usize)>>,
    seen_epoch: u64,
    /// The `cm_i18n` epoch the cached day headers and field labels were made in.
    seen_lang: u64,
    /// The route whose search hint the field shows (the Audio page says what it searches).
    seen_search_route: Option<Route>,
    debounce: Option<Task<()>>,
    /// Move keyboard focus from the search box to the list on the next render.
    focus_list_next: bool,
    /// The library changed while another page was showing: reload when this one shows (R1-7).
    stale: bool,
    /// Generation of the last sidebar-count read: an older answer never overwrites a newer one.
    counts_gen: u64,
    /// The next list rebuild comes from a library change (a watcher event, a rescan), not from
    /// the user's search or filter: keep the scroll position (the selection is kept by id).
    keep_scroll: bool,
    /// Captures whose thumbnails to drop when the next load lands (R1-7).
    pending_invalidate: Vec<String>,
    /// The selected captures, by id (kept across reloads). Selecting is on while any is ticked (a
    /// click on a card then selects it instead of opening it, and a bar offers Make a board,
    /// Export selected and Delete; BRD-1, BLK-1).
    multi: BTreeSet<String>,
    /// Captures whose upload or publish waits for a Google sign-in (B1): capture id -> job id.
    waiting: Arc<HashMap<String, String>>,
    /// The whole library's captures that have a publish, with whether one has a warning, from
    /// the last unfiltered read: the base of `AppModel::attention`.
    lib_published: Vec<(String, bool)>,
    _subs: Vec<Subscription>,
}

impl LibraryView {
    pub fn new(app: Entity<AppModel>, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let backend = app.read(cx).backend.clone();
        let status = backend.initial_status.clone();
        // The clear button shows only with text; the first Esc clears, the second leaves the field
        // (the Escaped handler below).
        let search = cx.new(|cx| {
            TextField::new(
                tr!("Search captures"),
                crate::library::search_placeholder(Filter::All),
                cx,
            )
            .clearable()
        });
        let thumbs = cx.new(|_| ThumbCache::new(backend.clone()));
        let audio = cx.new(|_| AudioCache::new(backend.clone()));
        let rename_input = cx.new(|cx| {
            TextField::new(tr!("New title"), tr_ctx!("field", "Title"), cx)
                .without_icon()
                .height(FIELD_H)
        });
        let seen_epoch = app.read(cx).library_epoch;
        let subs = vec![
            cx.subscribe(&search, |this, _, ev: &TextFieldEvent, cx| match ev {
                TextFieldEvent::Changed(text) => {
                    this.keep_scroll = false;
                    this.state.query = text.clone();
                    this.reload_debounced(cx);
                }
                TextFieldEvent::Submitted => {
                    this.reload(cx);
                    this.focus_list_next = true;
                    cx.notify();
                }
                TextFieldEvent::Escaped => {
                    this.search.update(cx, |s, cx| s.clear(cx));
                    this.focus_list_next = true;
                    cx.notify();
                }
            }),
            cx.observe(&app, |this, app, cx| {
                let epoch = app.read(cx).library_epoch;
                if epoch != this.seen_epoch {
                    this.seen_epoch = epoch;
                    this.keep_scroll = true;
                    let changed = app.update(cx, |m, _| std::mem::take(&mut m.changed_captures));
                    this.pending_invalidate.extend(changed);
                    // Not on screen: remember, and reload when it is (R1-7).
                    let on_screen = matches!(
                        app.read(cx).route,
                        Route::Library
                            | Route::Screenshots
                            | Route::Recordings
                            | Route::Audio
                            | Route::Guides
                    );
                    if on_screen {
                        this.reload(cx);
                    } else {
                        this.stale = true;
                    }
                    // The sidebar counts follow the event at once (LIB-1.AC7): a kind page, a
                    // search or another page never shows this list's totals, so ask for them.
                    if !on_screen || !this.state.is_whole_library() {
                        this.refresh_counts(cx);
                    }
                }
                cx.notify();
            }),
            cx.observe(&thumbs, |_, _, cx| cx.notify()),
            cx.observe(&audio, |_, _, cx| cx.notify()),
            cx.subscribe(&rename_input, |this, _, ev: &TextFieldEvent, cx| match ev {
                TextFieldEvent::Submitted => this.commit_rename(cx),
                TextFieldEvent::Escaped => this.close_menu(cx),
                // Typing clears the refusal and re-checks the Rename button.
                TextFieldEvent::Changed(_) => {
                    this.rename_error = None;
                    this.rename_input.update(cx, |f, cx| f.set_error(None, cx));
                    cx.notify();
                }
            }),
        ];
        let mut view = LibraryView {
            menu: None,
            rename_input,
            rename_error: None,
            rename_busy: false,
            app,
            state: LibraryState::new(match status {
                LibraryStatus::Loading => LibraryStatus::Loading,
                other => other,
            }),
            items: Arc::new(Vec::new()),
            rows: Arc::new(Vec::new()),
            search,
            thumbs,
            audio,
            list: ListState::new(0, ListAlignment::Top, px(600.)),
            list_focus: cx.focus_handle(),
            cols: 1,
            rows_dirty: true,
            pending: Arc::new(Vec::new()),
            seen_epoch,
            seen_lang: cm_i18n::epoch(),
            seen_search_route: None,
            debounce: None,
            focus_list_next: false,
            stale: false,
            counts_gen: 0,
            keep_scroll: false,
            pending_invalidate: Vec::new(),
            multi: BTreeSet::new(),
            waiting: Arc::new(HashMap::new()),
            lib_published: Vec::new(),
            _subs: subs,
        };
        view.reload(cx);
        view
    }

    pub fn search_focus(&self, cx: &gpui::App) -> FocusHandle {
        self.search.read(cx).focus.clone()
    }

    fn reload_debounced(&mut self, cx: &mut Context<Self>) {
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            this.update(cx, |this, cx| this.reload(cx)).ok();
        }));
    }

    /// Asks the daemon for the library (as the user) and applies the answer if it is still
    /// the latest request.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let token = self.state.begin_load();
        let backend = self.app.read(cx).backend.clone();
        let Some(daemon) = backend.daemon.clone() else {
            self.state
                .finish_load(token, Err(ErrorNote::app(AppNote::LibraryUnavailable)));
            self.sync_items(cx);
            cx.notify();
            return;
        };
        let query = self.state.query.clone();
        let kind = self.state.filter.daemon_kind();
        let status = self.state.remote.map(|r| r.daemon_status());
        let rt = backend.rt.clone();
        // The first load must not leave "Loading library..." up for ever (a library folder the
        // system cannot read from, such as a path past its length limit, once did): after
        // LOAD_TIMEOUT it becomes a failure with Try again, and a toast says why.
        if matches!(self.state.status, LibraryStatus::Loading) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LOAD_TIMEOUT).await;
                this.update(cx, |this, cx| {
                    let msg = tr!(
                        "The library did not answer. Check that its folder is reachable and its path is not too long, then try again."
                    );
                    if this.state.load_timed_out(token, msg.clone()) {
                        let app = this.app.clone();
                        cx.defer(move |cx| {
                            crate::ui::app::push_toast(
                                &app,
                                crate::toast::ToastSpec::new(
                                    crate::toast::ToastKind::Error,
                                    tr!("Couldn\u{2019}t load the library"),
                                )
                                .body(msg),
                                cx,
                            )
                        });
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move { Backend::list_library(&daemon, &query, kind, status).await })
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r)
                .map_err(ErrorNote::plain);
            this.update(cx, |this, cx| {
                if this.state.finish_load(token, res) {
                    this.state.update_remote_counts();
                    this.publish_counts(cx);
                    this.sync_items(cx);
                    this.refresh_waiting(cx);
                    // Only the captures that changed lose their poster; the rest keep theirs.
                    let changed = std::mem::take(&mut this.pending_invalidate);
                    this.audio.update(cx, |a, cx| {
                        for id in &changed {
                            a.invalidate(id, cx);
                        }
                    });
                    this.thumbs.update(cx, |t, cx| {
                        for id in &changed {
                            t.invalidate(id, cx);
                        }
                        t.invalidate_missing(cx);
                    });
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Publishes the real per-kind totals to the sidebar after an unfiltered load.
    fn publish_counts(&mut self, cx: &mut Context<Self>) {
        if !self.state.is_whole_library() {
            return;
        }
        let counts = if matches!(self.state.status, LibraryStatus::Ready) {
            kind_counts(self.state.items())
        } else {
            NavCounts::default()
        };
        if matches!(self.state.status, LibraryStatus::Ready) {
            self.lib_published = crate::library::published_flags(self.state.items());
            self.publish_attention(cx);
        }
        self.set_counts(counts, cx);
    }

    /// Tells the app model how many captures of the whole library need attention.
    fn publish_attention(&self, cx: &mut Context<Self>) {
        let waiting: std::collections::HashSet<String> = self.waiting.keys().cloned().collect();
        let n = crate::library::attention_count(&self.lib_published, &waiting);
        self.app.update(cx, |m, cx| {
            if m.attention != Some(n) {
                m.attention = Some(n);
                cx.notify();
            }
        });
    }

    fn set_counts(&self, counts: NavCounts, cx: &mut Context<Self>) {
        self.app.update(cx, |m, cx| {
            if m.counts != counts {
                m.counts = counts;
                cx.notify();
            }
        });
    }

    /// Counts for the sidebar when this view's own list is not the whole library (a kind page,
    /// a search, a chip) or is not on screen: one unfiltered read of the library, about 5 ms for
    /// 250 captures (measured, `count_latency_bench`), nothing else is touched.
    fn refresh_counts(&mut self, cx: &mut Context<Self>) {
        let backend = self.app.read(cx).backend.clone();
        let Some(daemon) = backend.daemon.clone() else {
            return;
        };
        let rt = backend.rt.clone();
        self.counts_gen += 1;
        let generation = self.counts_gen;
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move { Backend::list_library(&daemon, "", None, None).await })
                .await;
            let Ok(Ok(all)) = res else {
                return;
            };
            this.update(cx, |this, cx| {
                if generation != this.counts_gen {
                    return;
                }
                this.lib_published = crate::library::published_flags(&all.items);
                this.publish_attention(cx);
                this.set_counts(kind_counts(&all.items), cx);
            })
            .ok();
        })
        .detach();
    }

    fn sync_items(&mut self, cx: &mut Context<Self>) {
        self.items = Arc::new(self.state.visible_items());
        // A selected capture that left the list is no longer selected.
        let ids: BTreeSet<&str> = self.items.iter().map(|i| i.id.as_str()).collect();
        self.multi.retain(|id| ids.contains(id.as_str()));
        self.rows_dirty = true;
        // The editor's image strip lists the same images in the same order (0.3.3).
        let strip = Arc::new(crate::editor::strip_model::from_library(&self.items));
        self.app.update(cx, |m, _| m.editor_strip = strip);
    }

    /// The sidebar section changed (Screenshots or Recordings): show that kind.
    pub fn show_kind(&mut self, f: Filter, cx: &mut Context<Self>) {
        if f != self.state.filter {
            self.state.filter = f;
            self.state.drop_inapplicable_chips();
            self.reload(cx);
        }
    }

    /// An old Published link: Recordings with the Published chip on (S22).
    pub fn show_published(&mut self, cx: &mut Context<Self>) {
        self.state.show_published();
        self.keep_scroll = false;
        self.reload(cx);
    }

    fn click_chip(&mut self, chip: Chip, cx: &mut Context<Self>) {
        // Looking at the published videos acknowledges failed publishes (the tray's Attention).
        if matches!(chip, Chip::Published | Chip::NeedsAttention) && !self.state.chip_active(chip) {
            let app = self.app.clone();
            cx.defer(move |cx| crate::ui::upload_ui::publishes_seen(&app, cx));
        }
        if self.state.click_chip(chip) {
            self.keep_scroll = false;
            self.reload(cx);
        } else if matches!(chip, Chip::Imported | Chip::Boards | Chip::NeedsAttention) {
            // Filtered here: the page is already loaded.
            self.keep_scroll = false;
            self.sync_items(cx);
            cx.notify();
        }
    }

    // ---- selection mode (BRD-1, BLK-1) -----------------------------------------------------

    /// Clearing the ticks ends selecting. There is no Select or Done button: a tick on a hovered
    /// card starts it.
    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.multi.clear();
        self.close_menu(cx);
        cx.notify();
    }

    /// Esc (S15): an open card menu closes first, then the ticks clear.
    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            self.close_menu(cx);
        } else if !self.multi.is_empty() {
            self.clear_selection(cx);
        }
    }

    fn toggle_multi(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(item) = self.items.get(ix) else {
            return;
        };
        self.state.selected = Some(ix);
        if !self.multi.remove(&item.id) {
            self.multi.insert(item.id.clone());
        }
        cx.notify();
    }

    /// The selected captures in library order.
    fn multi_items(&self) -> Vec<CaptureItem> {
        self.items
            .iter()
            .filter(|i| self.multi.contains(&i.id))
            .cloned()
            .collect()
    }

    /// Make a board: 2 to 12 selected screenshots.
    fn make_board(&mut self, cx: &mut Context<Self>) {
        let shots: Vec<(String, String, u32, u32)> = self
            .multi_items()
            .iter()
            .filter(|i| i.kind == Kind::Screenshot)
            .map(|i| {
                (
                    i.id.clone(),
                    i.title.clone(),
                    i.width.unwrap_or(1200),
                    i.height.unwrap_or(800),
                )
            })
            .collect();
        if !(2..=12).contains(&shots.len()) || shots.len() != self.multi.len() {
            return;
        }
        let app = self.app.clone();
        // The sheet has its own copy of the shots: the selection is done (QA L1).
        self.multi.clear();
        cx.notify();
        cx.defer(move |cx| crate::ui::board_sheet::open(&app, shots, cx));
    }

    /// Export selected: the selected screenshots go to the Bulk export sheet.
    fn export_selected(&mut self, cx: &mut Context<Self>) {
        let caps: Vec<(String, String)> = self
            .multi_items()
            .iter()
            .filter(|i| i.kind == Kind::Screenshot && !i.broken)
            .map(|i| (i.id.clone(), i.title.clone()))
            .collect();
        if caps.is_empty() {
            return;
        }
        let app = self.app.clone();
        cx.defer(move |cx| crate::ui::bulk_sheet::open(&app, caps, cx));
    }

    /// Delete: one question for all the selected captures.
    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        let items = self.multi_items();
        let app = self.app.clone();
        self.multi.clear();
        cx.notify();
        let caps: Vec<(String, String)> = items
            .iter()
            .map(|i| (i.id.clone(), i.title.clone()))
            .collect();
        cx.defer(move |cx| app::delete_captures(&app, caps, cx));
    }

    /// Looks for uploads and publishes that wait for a sign-in (B1): a paused job with the reason
    /// `auth_expired` names the capture. The card says so and offers Reconnect and Cancel upload.
    fn refresh_waiting(&mut self, cx: &mut Context<Self>) {
        let backend = self.app.read(cx).backend.clone();
        let Some(daemon) = backend.daemon.clone() else {
            return;
        };
        let rt = backend.rt.clone();
        cx.spawn(async move |this, cx| {
            let found = rt
                .spawn(async move {
                    let mut map: HashMap<String, String> = HashMap::new();
                    for ty in ["upload", "publish"] {
                        let params =
                            serde_json::json!({ "state": "paused", "type": ty, "limit": 200 });
                        if let Ok(v) = Backend::call(&daemon, "list_jobs", params).await {
                            for j in v["jobs"].as_array().into_iter().flatten() {
                                if j["pause_reason"] == "auth_expired" {
                                    if let (Some(c), Some(id)) =
                                        (j["inputs"]["capture_id"].as_str(), j["job_id"].as_str())
                                    {
                                        map.insert(c.to_owned(), id.to_owned());
                                    }
                                }
                            }
                        }
                    }
                    map
                })
                .await;
            if let Ok(map) = found {
                this.update(cx, |this, cx| {
                    if *this.waiting != map {
                        this.waiting = Arc::new(map);
                        // The "Needs attention" chip counts and filters on these (S22).
                        this.state.set_waiting(this.waiting.keys());
                        this.publish_attention(cx);
                        this.sync_items(cx);
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    /// Cancel upload (LIB-1.AC11): `cancel_job` on the capture's paused job.
    fn cancel_upload(&mut self, capture_id: &str, cx: &mut Context<Self>) {
        let Some(job_id) = self.waiting.get(capture_id).cloned() else {
            return;
        };
        let backend = self.app.read(cx).backend.clone();
        let Some(daemon) = backend.daemon.clone() else {
            return;
        };
        self.close_menu(cx);
        let rt = backend.rt.clone();
        cx.spawn(async move |this, cx| {
            let _ = rt
                .spawn(async move {
                    Backend::call(
                        &daemon,
                        "cancel_job",
                        serde_json::json!({ "job_id": job_id }),
                    )
                    .await
                })
                .await;
            this.update(cx, |this, cx| this.refresh_waiting(cx)).ok();
        })
        .detach();
    }

    fn set_sort(&mut self, key: SortKey, cx: &mut Context<Self>) {
        self.state.set_sort(key);
        self.sync_items(cx);
        cx.notify();
    }

    /// Scrolls the selected card's row into view. Moving back onto the first row of a day also
    /// shows that day's header above it.
    fn reveal_selected(&self, backwards: bool) {
        let Some(sel) = self.state.selected else {
            return;
        };
        let Some(r) = row_of_item(&self.rows, sel) else {
            return;
        };
        let header_above = r > 0 && matches!(self.rows[r - 1], Row::Header { .. });
        self.list
            .scroll_to_reveal_item(if backwards && header_above { r - 1 } else { r });
    }

    /// Left and right: one card, across rows and day groups.
    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.state.move_selection(delta);
        self.reveal_selected(delta < 0);
        cx.notify();
    }

    /// Up and down: one grid row, skipping the day headers.
    fn move_vertical(&mut self, dir: isize, cx: &mut Context<Self>) {
        let rows = self.rows.clone();
        self.state.move_vertical(&rows, dir);
        self.reveal_selected(dir < 0);
        cx.notify();
    }

    fn open_menu(&mut self, ix: usize, at: Point<Pixels>, anchor: Anchor, cx: &mut Context<Self>) {
        self.state.selected = Some(ix);
        self.menu = Some(CardMenu {
            ix,
            at,
            anchor,
            renaming: false,
        });
        cx.notify();
    }

    /// The "..." button: the same menu, below the button and flush with its right edge (at the
    /// button's bottom left for a keyboard activation, which has no pointer position).
    fn open_menu_from_button(&mut self, ix: usize, ev: &ClickEvent, cx: &mut Context<Self>) {
        match ev.mouse_position() {
            Some(p) => self.open_menu(
                ix,
                point(p.x + px(14.), p.y + px(20.)),
                Anchor::TopRight,
                cx,
            ),
            None => self.open_menu(ix, ev.position(), Anchor::TopLeft, cx),
        }
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    /// Runs one entry of the card menu (LIB-1).
    fn run_card_action(&mut self, action: CardAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.menu.as_ref().map(|m| m.ix) else {
            return;
        };
        let Some(item) = self.items.get(ix).cloned() else {
            self.close_menu(cx);
            return;
        };
        match action {
            CardAction::Open => {
                self.close_menu(cx);
                self.open_index(ix, cx);
            }
            CardAction::Reveal => {
                self.close_menu(cx);
                let backend = self.app.read(cx).backend.clone();
                let Some(daemon) = backend.daemon.clone() else {
                    return;
                };
                let app = self.app.clone();
                cx.spawn(async move |_, cx| {
                    let id = item.id.clone();
                    // `get_capture` only opens screenshots: a recording or an audio capture
                    // (`rec_` ids) is found in the library folder, as the thumbnails do.
                    let dir = if id.starts_with("rec_") {
                        let root = backend.library_root.clone();
                        let found = root
                            .and_then(|root| crate::recording::files::find_bundle(&root, &id))
                            .ok_or_else(|| "the capture folder was not found".to_owned());
                        Ok(found)
                    } else {
                        backend
                            .rt
                            .spawn(async move { Backend::capture_dir(&daemon, &id).await })
                            .await
                    };
                    cx.update(|cx| match dir {
                        Ok(Ok(dir)) => cx.reveal_path(&dir),
                        Ok(Err(e)) => {
                            app::note_open_failed(&e, cx);
                            app::push_toast(
                                &app,
                                crate::flows::error_toast_live(
                                    || tr!("Couldn\u{2019}t show the capture"),
                                    e,
                                ),
                                cx,
                            );
                        }
                        Err(_) => {}
                    });
                })
                .detach();
            }
            CardAction::CopyLink => {
                // STO-4.AC3: the link of the newest upload that has one.
                self.close_menu(cx);
                if let Some(link) = crate::published::share_link_of(&item.uploads) {
                    let (app, link) = (self.app.clone(), link.to_owned());
                    cx.defer(move |cx| crate::ui::upload_ui::copy_link(&app, &link, cx));
                }
            }
            CardAction::OpenPublished => {
                // S22: the video on its platform, in the browser.
                self.close_menu(cx);
                if let Some(r) = item.latest_publish() {
                    let (app, link) = (self.app.clone(), r.url.clone());
                    cx.defer(move |cx| crate::ui::upload_ui::open_link(&app, &link, cx));
                }
            }
            CardAction::CopyPublishedLink => {
                self.close_menu(cx);
                if let Some(r) = item.latest_publish() {
                    let (app, link) = (self.app.clone(), r.url.clone());
                    cx.defer(move |cx| crate::ui::upload_ui::copy_link(&app, &link, cx));
                }
            }
            CardAction::CopyText => {
                // ANN-5: the daemon reads the rendered screenshot and copies the text.
                self.close_menu(cx);
                let (app, id) = (self.app.clone(), item.id.clone());
                cx.defer(move |cx| app::copy_text_of(&app, &id, cx));
            }
            CardAction::Rename => {
                if let Some(m) = &mut self.menu {
                    m.renaming = true;
                }
                let title = item.title.clone();
                self.rename_error = None;
                self.rename_busy = false;
                // The whole title is selected: typing replaces it, a click places the caret.
                // (A file name would use `CaretAt::SelectStem`; a capture title is not one.)
                self.rename_input.update(cx, |f, cx| {
                    f.set_error(None, cx);
                    f.load(&title, CaretAt::SelectAll, cx);
                });
                let focus = self.rename_input.read(cx).focus.clone();
                window.focus(&focus, cx);
                cx.notify();
            }
            CardAction::Delete => {
                self.close_menu(cx);
                let (app, id, title) = (self.app.clone(), item.id.clone(), item.title.clone());
                cx.defer(move |cx| app::delete_capture(&app, &id, &title, cx));
            }
        }
    }

    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.menu.as_ref().map(|m| m.ix) else {
            return;
        };
        let title = self.rename_input.read(cx).text().to_owned();
        let Some(old) = self.items.get(ix).map(|i| i.title.clone()) else {
            return;
        };
        // Enter on an empty or unchanged name does what the disabled Rename button does: nothing.
        if !rename_allowed(&title, &old) || self.rename_busy {
            return;
        }
        let id = self.items[ix].id.clone();
        self.rename_error = None;
        self.rename_input.update(cx, |f, cx| f.set_error(None, cx));
        self.rename_busy = true;
        let (app, view) = (self.app.clone(), cx.entity());
        cx.defer(move |cx| {
            app::rename_capture(
                &app,
                &id,
                &title,
                move |cx, problem| {
                    view.update(cx, |this, cx| {
                        this.rename_busy = false;
                        match problem {
                            // Renamed: the dialog is done.
                            None => this.close_menu(cx),
                            // Refused: stays open with the reason under the field.
                            Some(why) => {
                                // The field shows the red frame and the reason under it.
                                this.rename_input
                                    .update(cx, |f, cx| f.set_error(Some(why.clone()), cx));
                                this.rename_error = Some(why);
                                cx.notify();
                            }
                        }
                    })
                },
                cx,
            )
        });
        cx.notify();
    }

    fn open_index(&mut self, ix: usize, cx: &mut Context<Self>) {
        // A click that lands while the card menu is up belongs to the menu, never to the card below.
        if self.menu.is_some() {
            return;
        }
        if let Some(item) = self.items.get(ix) {
            self.state.selected = Some(ix);
            // An audio recording opens in the audio editor (VOC-2); Details is one click away
            // from its header.
            let route = if item.kind == Kind::Audio {
                Route::RecordingEditor(item.id.clone())
            } else {
                app::open_route(&item.id)
            };
            app::set_route(&self.app, route, cx);
        }
    }

    /// The one-line "no speech model" hint of the Recordings page: text, Open AI, dismiss.
    fn model_hint(&self, t: &Theme) -> AnyElement {
        let (open, dismiss) = (self.app.clone(), self.app.clone());
        let actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .child(
                small_button(t, "library-ai-open", &tr!("Open AI"))
                    .on_click(move |_, _, cx| app::set_route(&open, Route::Ai, cx)),
            )
            .child(
                small_button(t, "library-ai-dismiss", &tr_ctx!("button", "Dismiss"))
                    .on_click(move |_, _, cx| crate::ui::ai::dismiss_notice(&dismiss, cx)),
            );
        callout(
            t,
            Tone::Neutral,
            "bot",
            tr!("Add a speech model on the AI page to transcribe your recordings."),
            None,
            Some(actions.into_any_element()),
        )
        .id("library-ai-hint")
        .into_any_element()
    }
}

struct RowCtx {
    t: Theme,
    items: Arc<Vec<CaptureItem>>,
    rows: Arc<Vec<Row>>,
    selected: Option<usize>,
    list_focused: bool,
    /// The card whose menu is open: its "..." button stays visible.
    menu_ix: Option<usize>,
    thumbs: Entity<ThumbCache>,
    audio: Entity<AudioCache>,
    view: WeakEntity<LibraryView>,
    clock: LocalClock,
    avail: f32,
    cols: usize,
    /// Running imports: the strip on a card whose capture is still being filled.
    imports: Arc<crate::import_flow::ImportUi>,
    /// The pending import cards (run, card) the `Row::Pending` rows index into.
    pending: Arc<Vec<(usize, usize)>>,
    app: Entity<AppModel>,
    /// Imported captures whose own transcription runs (the same `TranscribeVm` the editor reads,
    /// fed by `transcript.started` and `job.progress`), with its fraction when known.
    transcribing: Arc<std::collections::HashMap<String, (String, Option<f32>)>>,
    /// The selected captures (BRD-1, BLK-1); any selected means selecting is on.
    multi: Arc<BTreeSet<String>>,
    /// Captures whose upload waits for a sign-in (B1).
    waiting: Arc<HashMap<String, String>>,
    /// A published filter is on: cards show the platform, the publish time and the status of the
    /// newest publish (S22).
    published_mode: bool,
}

/// The darkened overlay behind the pills on a thumbnail (the thumbnail is an image, so the
/// overlay does not follow the theme).
fn overlay_bg(alpha: u32) -> gpui::Rgba {
    rgba_of(Theme::DARK.ink.with_alpha(alpha))
}

/// The layout of a board, as the card badge words it.
fn board_layout_label(layout: &str) -> String {
    match layout {
        "pair" => tr_ctx!("card badge", "PAIR"),
        "grid" => tr_ctx!("card badge", "GRID"),
        "strip" => tr_ctx!("card badge", "STRIP"),
        _ => tr_ctx!("card badge", "FREE"),
    }
}

/// The words of the selection bar: the counter and the labels of Make a board, Export selected
/// and Delete (each at most 22 characters, design S20).
pub(crate) fn selection_texts(n: u64) -> (String, [String; 3]) {
    (
        trn!("{n} selected", "{n} selected", n),
        [
            tr!("Make a board"),
            tr!("Export selected\u{2026}"),
            tr!("Delete"),
        ],
    )
}

/// Why Make a board is off: `shots` screenshots among `n` selected (a board takes 2 to 12
/// screenshots and nothing else). `None` when it is on.
pub(crate) fn board_disabled_reason(shots: usize, n: usize) -> Option<String> {
    if shots != n {
        Some(tr!(
            "A board takes screenshots only. Deselect the recordings, audio and Click Guides."
        ))
    } else if shots < 2 {
        Some(tr!("Select at least 2 screenshots to make a board."))
    } else if shots > 12 {
        Some(tr!(
            "A board holds up to 12 screenshots; {n} are selected.",
            n = shots
        ))
    } else {
        None
    }
}

/// The 1 px ring a hovered card gets (design S15), outside its border.
const HOVER_RING: Color = Color::rgb(0x3A3A42);

/// A ring of `spread` px outside an element, no blur: nothing moves.
fn ring_shadow(color: Color, spread: f32) -> gpui::BoxShadow {
    gpui::BoxShadow {
        color: crate::ui::paint::hsla_of(color),
        offset: gpui::point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset: false,
    }
}

/// The tick of a card (design S15): a 24 px circle in a 28 px hit area, 6 px from the card's top
/// left. Off: a 45 % ink fill and a 2 px white border (100 % on hover). On: the text colour with
/// a 14 px ink check. Keyboard focus: a 2 px text ring with a 2 px gap. Space toggles and Enter
/// opens the card. It shows on hover, always while selecting, and on a ticked card.
fn select_check(
    t: &Theme,
    on: bool,
    always: bool,
    group: SharedString,
    ix: usize,
    view: WeakEntity<LibraryView>,
) -> AnyElement {
    let tick_group = SharedString::from(format!("tick-{ix}"));
    let focus = (t.ground, t.text);
    let (v_click, v_key) = (view.clone(), view);
    div()
        .id(("card-tick", ix))
        .group(tick_group.clone())
        .role(Role::CheckBox)
        .aria_label(SharedString::from(tr!("Select")))
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .focusable()
        .tab_stop(true)
        .occlude()
        .absolute()
        .top(px(6.))
        .left(px(6.))
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(14.))
        .cursor_pointer()
        .opacity(if always || on { 1. } else { 0. })
        .group_hover(group, |s| s.opacity(1.))
        .hover(|s| s.opacity(1.))
        .focus_visible(move |s| {
            s.opacity(1.)
                .shadow(vec![ring_shadow(focus.0, 2.), ring_shadow(focus.1, 4.)])
        })
        .child(
            div()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .border_2()
                .border_color(if on {
                    rgba_of(t.text)
                } else {
                    rgba_of(Theme::DARK.text.with_alpha(215))
                })
                .group_hover(tick_group, |s| s.border_color(rgba_of(Theme::DARK.text)))
                .bg(if on { rgba_of(t.text) } else { overlay_bg(115) })
                .children(on.then(|| icon("check", 14., t.ink))),
        )
        .on_click(move |_, window, cx| {
            let list = v_click
                .update(cx, |this, cx| {
                    this.toggle_multi(ix, cx);
                    this.list_focus.clone()
                })
                .ok();
            // Esc and the arrow keys work from here on.
            if let Some(f) = list {
                window.focus(&f, cx);
            }
        })
        .on_key_down(move |ev, _, cx| match ev.keystroke.key.as_str() {
            "space" => {
                v_key.update(cx, |this, cx| this.toggle_multi(ix, cx)).ok();
                cx.stop_propagation();
            }
            "enter" => {
                v_key.update(cx, |this, cx| this.open_index(ix, cx)).ok();
                cx.stop_propagation();
            }
            _ => {}
        })
        .into_any_element()
}

/// The kind pill of a card: icon and "REC" or "SHOT" (a screenshot has no duration badge).
fn kind_pill(item: &CaptureItem) -> AnyElement {
    let (glyph, label) = match item.kind {
        Kind::Recording => ("film", tr_ctx!("card badge", "REC")),
        // A board says which layout it has: "BOARD \u{00B7} PAIR" (BRD-1).
        Kind::Screenshot if item.board.is_some() => (
            "layout-panel-left",
            format!(
                "{} \u{00B7} {}",
                tr_ctx!("card badge", "BOARD"),
                board_layout_label(item.board.as_deref().unwrap_or(""))
            ),
        ),
        Kind::Screenshot => ("image", tr_ctx!("card badge", "SHOT")),
        Kind::Audio => ("audio-lines", tr_ctx!("card badge", "AUDIO")),
        Kind::Guide => ("mouse-pointer-click", tr_ctx!("card badge", "GUIDE")),
    };
    div()
        .absolute()
        .top(px(10.))
        .left(px(10.))
        .h(px(24.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(7.))
        .bg(overlay_bg(72))
        .text_size(px(11.))
        .text_color(rgba_of(Theme::DARK.text))
        .mono()
        .child(icon(glyph, icon_size::PILL, Theme::DARK.text))
        .child(label)
        .into_any_element()
}

/// The pill on a published card's thumbnail, top left: the platform's mark and "YouTube \u{b7}
/// Unlisted" (S22).
fn platform_pill(r: &crate::published::PublishRecord) -> AnyElement {
    let glyph = match crate::ui::brand::platform(&r.platform.to_lowercase()) {
        Some(b) => b.icon,
        None => "send",
    };
    div()
        .absolute()
        .top(px(10.))
        .left(px(10.))
        .h(px(24.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(7.))
        .bg(overlay_bg(72))
        .text_size(px(11.))
        .text_color(rgba_of(Theme::DARK.text))
        .child(icon(glyph, icon_size::PILL, Theme::DARK.text))
        .child(SharedString::from(crate::published::platform_pill(r)))
        .into_any_element()
}

/// The status line under a published card (S22): brass with a triangle for a warning, a ring
/// while the platform processes, a green dot when live, else the quiet grey.
fn status_line_view(t: &Theme, st: &crate::published::StatusLine) -> AnyElement {
    use crate::published::StatusKind;
    let (color, lead): (Color, AnyElement) = match st.kind {
        StatusKind::Warning => (
            t.warning,
            icon("triangle-alert", 12., t.warning).into_any_element(),
        ),
        StatusKind::Processing => (
            t.text_3,
            icon("loader-circle", 12., t.mist).into_any_element(),
        ),
        StatusKind::Live => (
            t.text_3,
            div()
                .size(px(7.))
                .flex_none()
                .rounded(px(scale::RADIUS_PILL))
                .bg(rgba_of(t.success))
                .into_any_element(),
        ),
        StatusKind::Plain => (
            t.text_3,
            icon("circle-check", 12., t.mist).into_any_element(),
        ),
    };
    div()
        .id("card-status")
        .w_full()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(11.5))
        .text_color(rgba_of(color))
        .child(div().flex_none().flex().items_center().child(lead))
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .child(SharedString::from(st.text.clone())),
        )
        .into_any_element()
}

fn thumb_frame(
    ctx: &RowCtx,
    item: &CaptureItem,
    width: f32,
    group: SharedString,
    cx: &mut gpui::App,
) -> gpui::Div {
    let t = &ctx.t;
    let id = item.id.clone();
    let (frame_w, frame_h) = (width, (width * THUMB_ASPECT).round());
    // A board keeps its own proportions (a strip or a pair is far wider than the card): the whole
    // board is shown, not the middle of it cut to the card's shape.
    let is_board = item.board.is_some();
    let state = ctx.thumbs.update(cx, |c, cx| {
        if is_board {
            c.get(&id, cx)
        } else {
            c.get_cover(&id, (frame_w - 2.) / (frame_h - 2.), cx)
        }
    });
    let mut frame = div()
        .relative()
        .w(px(width))
        .h(px(frame_h))
        .flex_none()
        .overflow_hidden()
        .rounded(px(scale::RADIUS_LG))
        .border_1()
        .bg(rgba_of(t.raised));
    match state {
        Thumb::Ready(image) => {
            frame = frame.child(
                img(image)
                    .size_full()
                    .rounded(px(scale::RADIUS_LG - 1.))
                    .object_fit(if is_board {
                        ObjectFit::Contain
                    } else {
                        ObjectFit::Fill
                    }),
            );
        }
        Thumb::Loading => {}
        Thumb::Missing => {
            frame = frame.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(type_scale::CAPTION))
                    .text_color(rgba_of(t.text_3))
                    .child(if item.broken {
                        tr!("Unreadable")
                    } else {
                        tr!("No preview")
                    }),
            );
        }
    }
    // A ticked card: a 10 % light wash over the picture.
    if ctx.multi.contains(&item.id) {
        frame = frame.child(
            div()
                .absolute()
                .inset_0()
                .bg(rgba_of(Theme::DARK.text.with_alpha(26))),
        );
    }
    // The pill gives way to the tick: always while selecting, on hover otherwise.
    if ctx.multi.is_empty() {
        let pill = match ctx.published_mode.then(|| item.latest_publish()).flatten() {
            Some(r) => platform_pill(r),
            None => kind_pill(item),
        };
        frame = frame.child(
            div()
                .group_hover(group.clone(), |s| s.opacity(0.))
                .child(pill),
        );
    }
    if let (Kind::Recording, Some(ticks)) = (item.kind, item.duration_ticks) {
        frame = frame.child(
            div()
                .absolute()
                .bottom(px(10.))
                .right(px(10.))
                .h(px(22.))
                .px(px(7.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .bg(overlay_bg(78))
                .text_size(px(11.5))
                .text_color(rgba_of(Theme::DARK.text))
                .mono()
                .child(SharedString::from(format_duration(ticks))),
        );
    }
    if item.broken {
        frame =
            frame.child(div().absolute().bottom(px(10.)).left(px(10.)).child(
                status_pill(t, t.warning, tr_ctx!("status", "Broken")).bg(rgba_of(t.surface)),
            ));
    } else if ctx.waiting.contains_key(&item.id) && !ctx.published_mode {
        // B1: the upload is paused, not lost; Reconnect and Cancel upload are in the card menu.
        frame = frame.child(
            div()
                .absolute()
                .bottom(px(10.))
                .left(px(10.))
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(5.))
                .rounded(px(scale::RADIUS_PILL))
                .border_1()
                .border_color(rgba_of(t.warning.with_alpha(60)))
                .bg(rgba_of(t.surface))
                .text_size(px(11.5))
                .text_color(rgba_of(t.warning))
                .child(icon("cloud-alert", 13., t.warning))
                .child(SharedString::from(tr!("Upload waiting for sign-in"))),
        );
    }
    frame
}

/// The "Record audio" button of the Audio page header (board V3): the rec tint of the sidebar's
/// mic button, the label and the chord.
/// "New Click Guide" in the header of All captures and Click Guides (GDE-1, design S11, S16): the
/// primary button, last in the pair (the main action sits at the end).
fn new_click_guide_button(t: &Theme, app: &Entity<AppModel>) -> gpui::Stateful<gpui::Div> {
    let app = app.clone();
    button_with_icon(
        t,
        "library-new-guide",
        tr!("New Click Guide"),
        ButtonKind::Primary,
        Some("mouse-pointer-click"),
    )
    // GDE-1.AC6: a session with no click events (Wayland) shows the entry off, with the reason.
    .when_some(
        crate::ui::guide_view::preflight::disabled_reason(),
        |b, reason| b.opacity(0.45).tooltip(tip(reason, Vec::new())),
    )
    .on_click(move |_, _, cx| app::handle_command(&app, Command::NewClickGuide, cx))
}

/// "Click Guide of a window..." before it (GDE-1, S16): the window picker, then the guide follows
/// that window only. It is the secondary button; when the header has no room for both it is an
/// icon button (the app-window icon) and its label is the tooltip.
fn new_window_guide_button(
    t: &Theme,
    app: &Entity<AppModel>,
    icon_only: bool,
) -> gpui::Stateful<gpui::Div> {
    let app = app.clone();
    let label = tr!("Click Guide of a window\u{2026}");
    let b = if icon_only {
        let c = ButtonKind::Secondary.colors(t);
        let (hover, focus) = (rgba_of(c.hover), rgba_of(t.text));
        div()
            .id("library-new-window-guide")
            .role(Role::Button)
            .aria_label(SharedString::from(label.clone()))
            .focusable()
            .tab_stop(true)
            .size(px(scale::CONTROL_H))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(scale::RADIUS_MD))
            .border_1()
            .border_color(rgba_of(c.border))
            .bg(rgba_of(c.bg))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .focus_visible(move |s| s.border_color(focus))
            .tooltip(tip(label, Vec::new()))
            .child(icon("app-window", 16., c.fg))
    } else {
        button_with_icon(
            t,
            "library-new-window-guide",
            label,
            ButtonKind::Secondary,
            Some("app-window"),
        )
    };
    b.when_some(
        crate::ui::guide_view::preflight::disabled_reason(),
        |b, reason| b.opacity(0.45).tooltip(tip(reason, Vec::new())),
    )
    .on_click(move |_, _, cx| app::handle_command(&app, Command::NewClickGuideWindow, cx))
}

/// Both Click Guide entries, side by side: the window one first, "New Click Guide" last.
/// `window_icon_only` turns the first into an icon button (the header is too narrow for both).
fn click_guide_buttons(t: &Theme, app: &Entity<AppModel>, window_icon_only: bool) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .child(new_window_guide_button(t, app, window_icon_only))
        .child(new_click_guide_button(t, app))
}

/// Whether the header row (title, search, Import and the two guide buttons) has no room for both
/// guide buttons with their labels (design S16). The widths are measured from the same labels
/// the row draws; the row never wraps because of the guide buttons.
pub(crate) fn guide_buttons_need_icon(title: &str, count: Option<usize>, row_w: f32) -> bool {
    let title_w = bar_layout::text_w(title, HEADLINE, false, 600)
        + count.map_or(0.0, |n| {
            12.0 + bar_layout::text_w(&n.to_string(), 13.0, true, 400)
        });
    let import_w = 2.0
        + 28.0
        + 16.0
        + 8.0
        + bar_layout::text_w(&tr_ctx!("button", "Import\u{2026}"), type_scale::UI, false, 400)
        // The key hint beside the label: the chord the button really shows (QA G-icon).
        + 8.0
        + 14.0
        + bar_layout::text_w(crate::ui::import_cards::import_hint(), 11.0, true, 400);
    let others = title_w + 320.0 + import_w + 3.0 * 16.0;
    bar_layout::window_button_collapses(
        f64::from(row_w) - others,
        bar_layout::text_w(&tr!("New Click Guide"), type_scale::UI, false, 600),
        bar_layout::text_w(
            &tr!("Click Guide of a window\u{2026}"),
            type_scale::UI,
            false,
            400,
        ),
    )
}

fn record_audio_header_button(t: &Theme, keys: &[String], app: &Entity<AppModel>) -> AnyElement {
    let app = app.clone();
    let focus = rgba_of(t.text);
    div()
        .id("audio-record")
        .role(Role::Button)
        .aria_label(SharedString::from(nav::record_audio_aria(keys)))
        .focusable()
        .tab_stop(true)
        .h(px(38.))
        .px(px(14.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(scale::RADIUS_MD))
        .border_1()
        .border_color(rgba_of(t.rec.with_alpha(45)))
        .bg(rgba_of(t.rec.with_alpha(8)))
        .text_size(px(type_scale::UI))
        .text_color(rgba_of(t.text))
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .focus_visible(move |s| s.border_color(focus))
        .on_click(move |_, _, cx| crate::ui::sidebar::open_record_audio(&app, cx))
        .child(icon("mic", 16., t.rec_soft))
        .child(nav::record_audio_label())
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgba_of(t.mist))
                .mono()
                .child(SharedString::from(keys.join(""))),
        )
        .into_any_element()
}

/// The thumbnail of an audio card (board V3): the waveform on the dark tile, the preset chip
/// top left, the status badges bottom left and the duration bottom right.
fn audio_frame(
    ctx: &RowCtx,
    item: &CaptureItem,
    width: f32,
    group: SharedString,
    cx: &mut gpui::App,
) -> gpui::Div {
    let t = &ctx.t;
    let info = ctx.audio.update(cx, |a, cx| a.get(&item.id, cx));
    let (preset, badges) = match &info {
        Some(i) => (
            audio_cache::preset_chip(i.card.preset.as_deref()),
            audio_cache::badges(&i.card),
        ),
        None => (audio_cache::preset_chip(None), Vec::new()),
    };
    // The bars fill 88 % of the width: 3 px wide with a 2 px gap, as in the board.
    let bar_count =
        (((width * 0.88) / 5.).floor() as usize).clamp(8, cm_library::audio::PEAK_BUCKETS);
    let bars = info
        .as_ref()
        .map(|i| audio_cache::bars_for(&i.peaks, bar_count))
        .unwrap_or_default();
    let (rest, lit) = (gpui::rgb(0x3A3A44), gpui::rgb(0x4A4A55));
    let waveform = div()
        .absolute()
        .left(gpui::relative(0.06))
        .right(gpui::relative(0.06))
        .top(gpui::relative(0.22))
        .bottom(gpui::relative(0.22))
        .flex()
        .items_center()
        .gap(px(2.))
        .children(bars.into_iter().map(|b| {
            div()
                .flex_1()
                .h(gpui::relative(f32::from(b) / 255.))
                .rounded(px(2.))
                .bg(rest)
                .group_hover(group.clone(), move |s| s.bg(lit))
        }));
    let chip = div()
        .absolute()
        .top(px(10.))
        .left(px(10.))
        .h(px(22.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(6.))
        .bg(overlay_bg(70))
        .text_size(px(11.))
        .text_color(rgba_of(t.text_2))
        .child(icon(preset.0, 11., t.text_2))
        .child(shrink_text(preset.1));
    let badge_row = div()
        .absolute()
        .bottom(px(10.))
        .left(px(10.))
        .flex()
        .gap(px(4.))
        .children(badges.into_iter().enumerate().map(|(i, (glyph, label))| {
            div()
                .id(("audio-badge", i))
                .role(Role::Image)
                .aria_label(SharedString::from(label.clone()))
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .bg(overlay_bg(75))
                .tooltip(tip(label, Vec::new()))
                .child(icon(glyph, 12., Theme::DARK.text))
        }));
    let mut frame = div()
        .relative()
        .w(px(width))
        .h(px((width * THUMB_ASPECT).round()))
        .flex_none()
        .overflow_hidden()
        .rounded(px(scale::RADIUS_LG))
        .border_1()
        .bg(gpui::rgb(0x121216))
        .child(waveform)
        .child(chip)
        .child(badge_row);
    if let Some(ticks) = item.duration_ticks {
        frame = frame.child(
            div()
                .absolute()
                .bottom(px(10.))
                .right(px(10.))
                .h(px(22.))
                .px(px(7.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .bg(overlay_bg(80))
                .text_size(px(11.5))
                .text_color(rgba_of(Theme::DARK.text))
                .mono()
                .child(SharedString::from(format_duration(ticks))),
        );
    }
    if item.broken {
        frame =
            frame.child(div().absolute().top(px(10.)).right(px(48.)).child(
                status_pill(t, t.warning, tr_ctx!("status", "Broken")).bg(rgba_of(t.surface)),
            ));
    }
    frame
}

/// Three dots, the "more" glyph (the icon kit has none).
fn more_glyph(color: crate::theme::Color) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .children((0..3).map(|_| div().size(px(3.5)).rounded(px(2.)).bg(rgba_of(color))))
}

/// One card: the bordered thumbnail with the kind pill, the duration and the hover-only "..."
/// button, the title and the meta line under it, no surrounding card.
fn card(ctx: &RowCtx, ix: usize, width: f32, cx: &mut gpui::App) -> AnyElement {
    let t = ctx.t;
    let Some(item) = ctx.items.get(ix) else {
        return div().into_any_element();
    };
    let selected = ctx.selected == Some(ix);
    let label = SharedString::from(item.accessible_label(&ctx.clock));
    let view = ctx.view.clone();
    // S22: in published mode the card says when the video was published, and how it is doing.
    let published = ctx
        .published_mode
        .then(|| item.latest_publish())
        .flatten()
        .cloned();
    let meta = if let Some(r) = &published {
        let when = r.at.map(|a| ctx.clock.format_date(a)).unwrap_or_default();
        let size = if item.size_bytes > 0 {
            format_size(item.size_bytes)
        } else {
            String::new()
        };
        crate::published::published_meta(&when, &size)
    } else {
        let mut m = ctx.clock.format_date(item.created);
        if item.kind == Kind::Audio {
            // The board: "Today 10:02 · 4 speakers" (no size).
            let speakers = ctx
                .audio
                .update(cx, |a, cx| a.get(&item.id, cx))
                .and_then(|i| i.card.speakers);
            if let Some(n) = speakers {
                m.push_str(" \u{00B7} ");
                m.push_str(&trn!("{n} speaker", "{n} speakers", n));
            }
        } else if item.size_bytes > 0 {
            m.push_str(" \u{00B7} ");
            m.push_str(&format_size(item.size_bytes));
        }
        m
    };
    let status = published.as_ref().map(|r| {
        // An upload waiting for a sign-in outranks the record's own status (S22).
        if ctx.waiting.contains_key(&item.id) {
            crate::published::StatusLine {
                text: tr!("Upload waiting for sign-in"),
                kind: crate::published::StatusKind::Warning,
            }
        } else {
            crate::published::status_line(r, OffsetDateTime::now_utc())
        }
    });
    let selecting = !ctx.multi.is_empty();
    let multi_on = ctx.multi.contains(&item.id);
    let border = if multi_on {
        t.border
    } else if selected {
        if ctx.list_focused {
            t.text
        } else {
            t.line
        }
    } else {
        t.border
    };
    let group = SharedString::from(format!("card-{ix}"));
    let ground = t.ground;
    let ring_color = t.text;
    let frame = if item.kind == Kind::Audio {
        audio_frame(ctx, item, width, group.clone(), cx)
    } else {
        thumb_frame(ctx, item, width, group.clone(), cx)
    }
    .border_color(rgba_of(border))
    // S15: a hovered card gets a 1 px #3A3A42 ring; a ticked card a 2 px text ring with a 2 px
    // gap (it reads even when a small card hides its tick).
    .when(multi_on, move |d| {
        d.shadow(vec![ring_shadow(ground, 2.), ring_shadow(ring_color, 4.)])
    })
    .when(!multi_on, |d| {
        d.group_hover(group.clone(), |s| {
            s.shadow(vec![ring_shadow(HOVER_RING, 1.)])
        })
    });
    // IMP-5: an imported capture carries the badge, and a strip while its import still runs. A
    // running transcription shows the same strip on any capture (a recording or an audio capture
    // made here as well as an import), unless the import's own step is showing.
    let imported = item.imported_from.is_some();
    let mut frame = if imported {
        frame.child(crate::ui::import_cards::imported_badge(&t))
    } else {
        frame
    };
    match ctx.imports.strip_for(&item.id) {
        Some((step, frac)) if imported => {
            frame = frame.child(crate::ui::import_cards::progress_strip(&t, &step, frac));
        }
        _ => {
            if let Some((stage, frac)) = ctx.transcribing.get(&item.id) {
                frame = frame.child(crate::ui::import_cards::progress_strip(
                    &t,
                    stage,
                    frac.map(f64::from),
                ));
            }
        }
    }
    let frame = frame;
    // The "..." button shows on hover, on keyboard focus, on the selected card while the list has
    // focus, and while its menu is open. It sits beside the clickable card (not inside it) and
    // occludes what is under it, so a click on it never also opens the capture.
    let shown = (selected && ctx.list_focused) || ctx.menu_ix == Some(ix);
    let more_fg = Theme::DARK.text;
    let more = div()
        .id(("card-more", ix))
        .role(Role::Button)
        .aria_label(SharedString::from(tr!(
            "Actions for {title}",
            title = item.title
        )))
        .focusable()
        .tab_stop(selected)
        .occlude()
        .absolute()
        .top(px(10.))
        .right(px(10.))
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(scale::RADIUS_SM))
        .border_1()
        .border_color(rgba_of(t.line))
        .bg(overlay_bg(80))
        .cursor_pointer()
        .opacity(if shown { 1. } else { 0. })
        .group_hover(group.clone(), |s| s.opacity(1.))
        .hover(|s| s.opacity(1.))
        .focus_visible(move |s| s.opacity(1.).border_color(rgba_of(t.text)))
        .child(more_glyph(more_fg))
        .on_click({
            let view = ctx.view.clone();
            move |ev, _, cx| {
                view.update(cx, |this, cx| this.open_menu_from_button(ix, ev, cx))
                    .ok();
            }
        });
    let clickable = div()
        .id(("card", ix))
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(selected)
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.))
        .cursor_pointer()
        .on_click({
            let select = selecting;
            move |_, _, cx| {
                view.update(cx, |this, cx| {
                    if select {
                        this.toggle_multi(ix, cx)
                    } else {
                        this.open_index(ix, cx)
                    }
                })
                .ok();
            }
        })
        // LIB-1: right click opens the card's menu.
        .on_mouse_down(MouseButton::Right, {
            let view = ctx.view.clone();
            move |ev, _, cx| {
                view.update(cx, |this, cx| {
                    this.open_menu(ix, ev.position, Anchor::TopLeft, cx)
                })
                .ok();
            }
        })
        .child(frame)
        .child(
            div()
                .px(px(2.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(type_scale::UI))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgba_of(t.text))
                        .child(SharedString::from(item.title.clone())),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(12.5))
                        .text_color(rgba_of(t.mist))
                        .tnum()
                        .child(SharedString::from(meta)),
                )
                .children(status.map(|st| status_line_view(&t, &st))),
        );
    div()
        .group(group.clone())
        .relative()
        .w(px(width))
        .flex_none()
        .child(clickable)
        .child(select_check(
            &t,
            multi_on,
            selecting,
            group.clone(),
            ix,
            ctx.view.clone(),
        ))
        .child(more)
        .into_any_element()
}

/// A day header row: the day, its count in mono, and a rule to the right.
fn day_header(t: &Theme, ix: usize, label: &str, count: usize) -> AnyElement {
    div()
        .id(("day", ix))
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(SharedString::from(format!("{label}, {count}")))
        .w_full()
        // Space above every group but the first.
        .when(ix > 0, |d| d.pt(px(8.)))
        .pb(px(12.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgba_of(t.text_2))
                .child(SharedString::from(label.to_owned())),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgba_of(t.faint))
                .mono()
                .child(SharedString::from(count.to_string())),
        )
        .child(div().flex_1().h(px(1.)).bg(rgba_of(t.border)))
        .into_any_element()
}

fn render_row(ctx: &RowCtx, ix: usize, cx: &mut gpui::App) -> AnyElement {
    let Some(row) = ctx.rows.get(ix) else {
        return div().into_any_element();
    };
    match row {
        Row::Header { label, count } => day_header(&ctx.t, ix, label, *count),
        Row::Pending(range) => {
            let n = ctx.cols as f32;
            let w = ((ctx.avail - GRID_GAP * (n - 1.)) / n).floor();
            let mut r = div().flex().gap(px(GRID_GAP));
            for i in range.clone() {
                if let Some(p) = ctx.pending.get(i) {
                    r = r.child(crate::ui::import_cards::pending_card(
                        &ctx.t,
                        &ctx.imports,
                        *p,
                        w,
                        &ctx.app,
                    ));
                }
            }
            div().w_full().pb(px(GRID_GAP)).child(r).into_any_element()
        }
        Row::Grid(range) => {
            let n = ctx.cols as f32;
            let w = ((ctx.avail - GRID_GAP * (n - 1.)) / n).floor();
            let mut r = div().flex().gap(px(GRID_GAP));
            for i in range.clone() {
                r = r.child(card(ctx, i, w, cx));
            }
            div().w_full().pb(px(GRID_GAP)).child(r).into_any_element()
        }
    }
}

/// The amber of "Needs attention" (design S037): #F5B84A, its text and its outline and fills.
const ATTENTION: Color = Color::rgb(0xF5B84A);
const ATTENTION_TEXT: Color = Color::rgb(0xF5D9A8);
const ATTENTION_LINE: Color = Color::rgb_a(0xF5B84A, 45);
const ATTENTION_BG: Color = Color::rgb_a(0xF5B84A, 7);
const ATTENTION_BG_ON: Color = Color::rgb_a(0xF5B84A, 16);

/// Whether a divider goes before the chip at `ix` (design S037): after "Needs attention" when
/// statuses follow, and before the Boards view when something precedes it.
pub fn chip_divider_before(chips: &[Chip], ix: usize) -> bool {
    match chips.get(ix) {
        Some(Chip::Boards) => ix > 0,
        Some(_) => ix > 0 && chips[ix - 1] == Chip::NeedsAttention,
        None => false,
    }
}

/// The keycap on the search field (design S037): the chord that focuses it.
pub fn search_hint() -> &'static str {
    if crate::shortcuts::Platform::current() == crate::shortcuts::Platform::Mac {
        "\u{2318}F"
    } else {
        "Ctrl+F"
    }
}

/// A status or view chip: a 32 px pill with a leading icon, the label and the live count
/// in mono. A toggle (the page reloads with that status), so it keeps the tab semantics it had.
fn filter_chip(
    t: &Theme,
    chip: Chip,
    count: Option<usize>,
    active: bool,
) -> gpui::Stateful<gpui::Div> {
    let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
    // "Needs attention" is amber and outlined (design S037); the others are neutral.
    let amber = chip == Chip::NeedsAttention;
    let fg = if amber {
        ATTENTION_TEXT
    } else if active {
        t.text
    } else {
        t.text_3
    };
    let aria = match count {
        Some(n) => tr!("{name}, {n}", name = chip.label(), n = n),
        None => chip.label(),
    };
    div()
        .id(SharedString::from(format!("filter-{}", chip.key())))
        .role(Role::Tab)
        .aria_label(SharedString::from(aria))
        .aria_selected(active)
        .focusable()
        .tab_stop(true)
        .h(px(32.))
        .px(px(12.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .rounded(px(scale::RADIUS_PILL))
        .border_1()
        .border_color(rgba_of(if amber {
            ATTENTION_LINE
        } else if active {
            t.text_3
        } else {
            t.line
        }))
        .text_size(px(13.))
        .text_color(rgba_of(fg))
        .cursor_pointer()
        .when(amber, |d| {
            d.bg(rgba_of(if active {
                ATTENTION_BG_ON
            } else {
                ATTENTION_BG
            }))
        })
        .when(!amber && active, |d| d.bg(rgba_of(t.raised)))
        .when(!active && !amber, |d| d.hover(move |s| s.bg(hover)))
        .focus_visible(move |s| s.border_color(focus))
        .children((!chip.glyph().is_empty()).then(|| {
            icon(
                chip.glyph(),
                icon_size::SMALL,
                if amber { ATTENTION } else { fg },
            )
        }))
        .child(chip.label())
        .children(count.map(|n| {
            div()
                .text_size(px(11.))
                .text_color(rgba_of(t.mist))
                .mono()
                .child(SharedString::from(n.to_string()))
        }))
}

/// One segment of the sort bar: an icon, the label, and on the active one the direction icon.
fn sort_segment(
    t: &Theme,
    key: SortKey,
    active: bool,
    descending: bool,
) -> gpui::Stateful<gpui::Div> {
    let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
    let fg = if active { t.text } else { t.text_3 };
    let aria = if active {
        if descending {
            tr!("{key}, descending", key = key.label())
        } else {
            tr!("{key}, ascending", key = key.label())
        }
    } else {
        key.label()
    };
    div()
        .id(SharedString::from(format!("sort-{}", key.key())))
        .role(Role::Tab)
        .aria_label(SharedString::from(aria))
        .aria_selected(active)
        .focusable()
        .tab_stop(true)
        .h(px(30.))
        .px(px(11.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .rounded(px(scale::RADIUS_SM))
        .border_1()
        .border_color(gpui::transparent_black())
        .text_size(px(13.))
        .text_color(rgba_of(fg))
        .cursor_pointer()
        .when(active, |d| {
            d.bg(rgba_of(t.segment_selected()))
                .font_weight(FontWeight::MEDIUM)
        })
        .when(!active, |d| d.hover(move |s| s.bg(hover)))
        .focus_visible(move |s| s.border_color(focus))
        .child(icon(key.glyph(), icon_size::SMALL, fg))
        .child(key.label())
        .when(active, |d| {
            d.child(icon(
                if descending { "arrow-down" } else { "arrow-up" },
                13.,
                fg,
            ))
        })
}

impl Render for LibraryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.global::<ThemeGlobal>().0;
        // A language switch: the day headers are text made when the rows were built, and the
        // fields keep their labels, so rebuild the first and relabel the second.
        if self.seen_lang != cm_i18n::epoch() {
            self.seen_lang = cm_i18n::epoch();
            self.rows_dirty = true;
            self.seen_search_route = None;
            self.rename_input.update(cx, |s, cx| {
                s.set_labels(tr!("New title"), tr_ctx!("field", "Title"), cx)
            });
        }
        if std::mem::take(&mut self.stale) {
            self.reload(cx);
        }
        let (platform, shortcuts, clock, ipc_warning, perms, route, counts, hint) = {
            let m = self.app.read(cx);
            (
                m.platform,
                m.shortcuts.clone(),
                m.clock,
                m.backend.ipc_warning.clone(),
                m.perms.clone(),
                m.route.clone(),
                m.counts,
                m.ai.notice_visible(NoticeSite::Library),
            )
        };
        if self.seen_search_route.as_ref() != Some(&route) {
            self.seen_search_route = Some(route.clone());
            // The placeholder names the type chosen in the sidebar (design S037).
            let page = nav::library_filter(&route).unwrap_or(Filter::All);
            let label = if route == Route::Audio {
                tr!("Search titles and what was said")
            } else {
                tr!("Search captures")
            };
            let hint = crate::library::search_placeholder(page);
            self.search
                .update(cx, |s, cx| s.set_labels(label, hint, cx));
        }
        let avail = (f32::from(window.viewport_size().width) - SIDEBAR_WIDTH - PAGE_PADDING * 2.)
            .max(CARD_FLOOR);
        let cols = columns_for_width(avail);
        // Files being imported that have no capture on this page yet: cards at the top of Today.
        let pending = {
            let existing: std::collections::HashSet<String> =
                self.state.items().iter().map(|i| i.id.clone()).collect();
            let kinds = match self.state.filter {
                Filter::All => crate::import_flow::PageKinds::All,
                Filter::Recordings => crate::import_flow::PageKinds::Video,
                Filter::Audio => crate::import_flow::PageKinds::Audio,
                Filter::Screenshots => crate::import_flow::PageKinds::Images,
                Filter::Guides => crate::import_flow::PageKinds::None,
            };
            let list = self.app.read(cx).import.pending_cards(&existing, kinds);
            if self.state.imported_only
                || !self.state.query.is_empty()
                || self.state.remote.is_some()
            {
                Vec::new()
            } else {
                list
            }
        };
        if *self.pending != pending {
            self.pending = Arc::new(pending);
            self.rows_dirty = true;
        }
        if self.rows_dirty || cols != self.cols {
            let days = self
                .state
                .group_by_day()
                .then(|| (&clock, OffsetDateTime::now_utc()));
            self.rows = Arc::new(crate::library::build_rows_with_pending(
                &self.items,
                cols,
                days,
                self.pending.len(),
            ));
            // A refresh after a library change keeps the scroll position (reset drops it).
            let top = std::mem::take(&mut self.keep_scroll)
                .then(|| self.list.logical_scroll_top())
                .filter(|_| cols == self.cols);
            self.list.reset(self.rows.len());
            if let Some(top) = top {
                self.list.scroll_to(top);
            }
            self.rows_dirty = false;
            self.cols = cols;
        }
        let rows = self.rows.clone();
        if std::mem::take(&mut self.focus_list_next) && !self.items.is_empty() {
            window.focus(&self.list_focus, cx);
        }
        let list_focused = self.list_focus.contains_focused(window, cx);

        // ---- title row: the page title, its real count, the search field ---------------------
        let icon_only = {
            let row_w = f32::from(window.viewport_size().width) - SIDEBAR_WIDTH - PAGE_PADDING * 2.;
            // The Click Guides title carries the M Preview label (design S24): its room is taken
            // from the row.
            let tag_w = if matches!(route, Route::Guides) {
                crate::ui::preview_label::width(crate::ui::preview_label::Size::M) as f64 + 12.0
            } else {
                0.0
            };
            guide_buttons_need_icon(
                &nav::page_heading(&route).1,
                nav::route_count(&route, &counts),
                row_w - tag_w as f32,
            )
        };
        let view = cx.entity().downgrade();
        let (_, title) = nav::page_heading(&route);
        let title_row = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .id("page-title")
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .mr_auto()
                    .child(
                        div()
                            .id("page-heading")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(title.clone())
                            .text_size(px(HEADLINE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    // Design S24: one M label per page, after the title.
                    .children((matches!(route, Route::Guides)).then(|| {
                        crate::ui::preview_label::label(
                            &t,
                            crate::ui::preview_label::Size::M,
                            crate::ui::preview_label::PreviewFeature::ClickGuide,
                            None,
                            Some(self.app.clone()),
                        )
                    }))
                    .children(nav::route_count(&route, &counts).map(|n| {
                        // S22: "6 of 61 \u{b7} published" while a published filter is on.
                        let note = self.state.count_note(Some(n));
                        div()
                            .id("page-count")
                            .aria_label(SharedString::from(
                                note.clone()
                                    .unwrap_or_else(|| trn!("{n} item", "{n} items", n)),
                            ))
                            .text_size(px(13.))
                            .text_color(rgba_of(t.mist))
                            .mono()
                            .child(SharedString::from(note.unwrap_or_else(|| n.to_string())))
                    })),
            )
            .child(
                div()
                    .relative()
                    .w(px(320.))
                    .max_w_full()
                    .flex_none()
                    .child(self.search.clone())
                    // The chord, on the right while the field is empty (the clear button takes
                    // the place when there is text). The field gets the click.
                    .children(self.search.read(cx).text().is_empty().then(|| {
                        div()
                            .absolute()
                            .right(px(10.))
                            .top_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .child(crate::ui::components::keycap(&t, search_hint()))
                    })),
            )
            .child(crate::ui::import_cards::header_button(&t, &self.app))
            // ASK-4: the way into Ask your recordings, only while it is turned on.
            .children(self.app.read(cx).ask.status.enabled.then(|| {
                let app = self.app.clone();
                crate::ui::components::button_with_icon(
                    &t,
                    "library-ask",
                    tr!("Ask"),
                    crate::ui::components::ButtonKind::Secondary,
                    Some("sparkles"),
                )
                .on_click(move |_, _, cx| app::set_route(&app, Route::Ask, cx))
            }))
            .children((route == Route::Audio).then(|| {
                record_audio_header_button(
                    &t,
                    &nav::record_audio_keys(&shortcuts, platform),
                    &self.app,
                )
            }))
            .children(
                // Only on the Click Guides page, not on All captures.
                (matches!(route, Route::Guides))
                    .then(|| click_guide_buttons(&t, &self.app, icon_only).into_any_element()),
            );

        // ---- toolbar: the chips and the sort bar -------------------------------------------
        let page_chips = self.state.page_chips();
        let has_chips = !page_chips.is_empty();
        // Needs attention, a divider, the statuses, a divider, then the Boards view (S037).
        let mut chips: Vec<AnyElement> = Vec::new();
        for (ix, c) in page_chips.iter().copied().enumerate() {
            if chip_divider_before(&page_chips, ix) {
                chips.push(
                    div()
                        .flex_none()
                        .w(px(1.))
                        .h(px(20.))
                        .mx(px(4.))
                        .bg(rgba_of(t.line))
                        .into_any_element(),
                );
            }
            let v = view.clone();
            chips.push(
                filter_chip(&t, c, self.state.chip_count(c), self.state.chip_active(c))
                    .on_click(move |_, _, cx| {
                        v.update(cx, |this, cx| this.click_chip(c, cx)).ok();
                    })
                    .into_any_element(),
            );
        }
        let sorts = self.state.offered_sorts().into_iter().map(|k| {
            let v = view.clone();
            sort_segment(&t, k, self.state.sort == k, self.state.descending).on_click(
                move |_, _, cx| {
                    v.update(cx, |this, cx| this.set_sort(k, cx)).ok();
                },
            )
        });
        let toolbar = div()
            .flex_none()
            .pb(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .border_b_1()
            .border_color(rgba_of(t.border))
            .children(has_chips.then(|| {
                div()
                    .id("filters")
                    .role(Role::TabList)
                    .aria_label(tr!("Filter captures"))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .children(chips)
            }))
            .child(
                div()
                    .id("sorts")
                    .role(Role::TabList)
                    .aria_label(tr!("Sort captures"))
                    .ml_auto()
                    .p(px(3.))
                    .flex()
                    .gap(px(2.))
                    .rounded(px(11.))
                    .border_1()
                    .border_color(rgba_of(t.border))
                    .bg(rgba_of(t.surface_2))
                    .children(sorts),
            );

        // ---- banners (callouts) -------------------------------------------------------------
        let mut banners: Vec<AnyElement> = Vec::new();
        if let LibraryStatus::Unavailable {
            hint,
            path,
            reason,
            fallback_in_use,
        } = &self.state.status
        {
            // LIB-2: "Library unavailable - connect <name>".
            let b = crate::settings::unavailable_banner(hint, path, reason, *fallback_in_use);
            banners.push(
                callout(
                    &t,
                    Tone::Brass,
                    "triangle-alert",
                    b.title,
                    Some(b.body.into()),
                    None,
                )
                .id("banner-unavailable")
                .tooltip(tip(b.full_path, Vec::new()))
                .role(Role::Alert)
                .into_any_element(),
            );
        }
        // PRM-1.AC9: one non-blocking banner while Screen Recording is missing. No dialog opens
        // unless the user presses "Grant access…".
        if perms.screen_missing() {
            use crate::permissions::{self, Action, Id, State};
            let state = perms.state(Id::ScreenRecording);
            let (title, body) = if state == State::GrantedNeedsRestart {
                (
                    permissions::screen_restart_title(),
                    tr!("macOS usually needs the app restarted before it can capture."),
                )
            } else {
                (
                    permissions::screen_missing_title(),
                    permissions::screen_missing_hint(),
                )
            };
            let actions = permissions::actions(perms.os, Id::ScreenRecording, state);
            let buttons = actions.into_iter().map(|a| {
                let app = self.app.clone();
                let kind = if a == Action::Restart {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                button(
                    &t,
                    format!("banner-screen-{}", a.label(perms.os)),
                    a.label(perms.os),
                    kind,
                )
                .on_click(move |_, _, cx| app::permission_action(&app, Id::ScreenRecording, a, cx))
            });
            let app = self.app.clone();
            let action = div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .children(buttons)
                .child(
                    button(
                        &t,
                        "banner-open-permissions",
                        tr!("Open Permissions\u{2026}"),
                        ButtonKind::Ghost,
                    )
                    .on_click(move |_, _, cx| app::open_permissions_page(&app, cx)),
                );
            banners.push(
                callout(
                    &t,
                    Tone::Brass,
                    "shield-alert",
                    title.to_owned(),
                    Some(body.to_owned().into()),
                    Some(action.into_any_element()),
                )
                .id("banner-screen-recording")
                .role(Role::Alert)
                .into_any_element(),
            );
        }
        if let Some(w) = ipc_warning {
            banners.push(
                callout(
                    &t,
                    Tone::Agent,
                    "bot",
                    tr!("Command line and agents are offline"),
                    Some(w.into()),
                    None,
                )
                .into_any_element(),
            );
        }
        if self.state.truncated {
            banners.push(
                callout(
                    &t,
                    Tone::Neutral,
                    "info",
                    tr!("Showing the newest 5,000 captures"),
                    Some(tr!("Narrow the search to find older ones.").into()),
                    None,
                )
                .into_any_element(),
            );
        }
        // A quiet one-line hint while no speech model is installed (never a download).
        if route == Route::Recordings && hint {
            banners.push(self.model_hint(&t));
        }

        // ---- body --------------------------------------------------------------------
        let app = self.app.clone();
        let body: AnyElement = match (
            &self.state.status,
            // Files being imported are cards of their own: not an empty page.
            self.state.empty_kind().filter(|_| self.pending.is_empty()),
        ) {
            (
                LibraryStatus::Unavailable {
                    fallback_in_use: false,
                    ..
                },
                _,
            ) => empty_state(
                &t,
                "hard-drive",
                &tr!("Library unavailable"),
                &tr!("Connect the drive or choose another folder in Settings."),
                None,
            ),
            (LibraryStatus::Failed(e), _) => {
                let v = view.clone();
                empty_state(
                    &t,
                    "triangle-alert",
                    &tr!("Couldn\u{2019}t load the library"),
                    &e.text(),
                    Some(
                        button_with_icon(
                            &t,
                            "retry",
                            tr!("Try again"),
                            ButtonKind::Secondary,
                            Some("refresh-cw"),
                        )
                        .on_click(move |_, _, cx| {
                            v.update(cx, |this, cx| this.reload(cx)).ok();
                        })
                        .into_any_element(),
                    ),
                )
            }
            (LibraryStatus::Loading, _) => empty_state(
                &t,
                "loader-circle",
                &tr!("Loading library\u{2026}"),
                "",
                None,
            ),
            (_, Some(EmptyKind::NoCaptures)) if route == Route::Audio => empty_state(
                &t,
                "audio-lines",
                &tr!("No audio recordings yet"),
                &tr!("Record a meeting, a lecture or a voice note and it will show up here."),
                Some(record_audio_header_button(
                    &t,
                    &nav::record_audio_keys(&shortcuts, platform),
                    &app,
                )),
            ),
            (_, Some(EmptyKind::NoCaptures)) if route == Route::Guides => empty_state(
                &t,
                "mouse-pointer-click",
                &tr!("No Click Guides yet"),
                &tr!("Click through a task and CaptureMann writes the steps. It records clicks only, never keystrokes."),
                Some(click_guide_buttons(&t, &app, false).into_any_element()),
            ),
            (_, Some(EmptyKind::NoCaptures)) => {
                let keys = shortcuts
                    .get(ShortcutAction::CaptureRegion)
                    .keycaps(platform);
                let a = app.clone();
                empty_state(
                    &t,
                    "images",
                    &tr!("Nothing captured yet"),
                    &tr!("Your screenshots and recordings will show up here."),
                    Some(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                button_with_icon(
                                    &t,
                                    "empty-capture",
                                    tr!("Capture region"),
                                    ButtonKind::Primary,
                                    Some("cm-capture-region"),
                                )
                                .on_click(move |_, _, cx| {
                                    app::handle_command(
                                        &a,
                                        Command::Capture(CaptureMode::Region),
                                        cx,
                                    )
                                })
                                .child(keycaps(&t, &keys)),
                            )
                            .into_any_element(),
                    ),
                )
            }
            (_, Some(EmptyKind::NoResults { query })) => {
                let v = view.clone();
                let search = self.search.clone();
                empty_state(
                    &t,
                    "search-x",
                    &tr!("No matches"),
                    &if query.is_empty() {
                        tr!("Nothing in this filter yet.")
                    } else {
                        tr!("No captures match \u{201C}{query}\u{201D}.", query = query)
                    },
                    Some(
                        button(
                            &t,
                            "clear-search",
                            tr!("Clear search"),
                            ButtonKind::Secondary,
                        )
                        .on_click(move |_, _, cx| {
                            search.update(cx, |s, cx| s.clear(cx));
                            // The kind is the page's (the sidebar): only the chip goes.
                            v.update(cx, |this, cx| {
                                this.state.remote = None;
                                this.reload(cx);
                            })
                            .ok();
                        })
                        .into_any_element(),
                    ),
                )
            }
            _ => {
                let ctx = RowCtx {
                    t,
                    items: self.items.clone(),
                    rows: rows.clone(),
                    selected: self.state.selected,
                    list_focused,
                    menu_ix: self.menu.as_ref().map(|m| m.ix),
                    thumbs: self.thumbs.clone(),
                    audio: self.audio.clone(),
                    view: view.clone(),
                    clock,
                    avail,
                    cols,
                    imports: Arc::new(self.app.read(cx).import.clone()),
                    pending: self.pending.clone(),
                    app: self.app.clone(),
                    multi: Arc::new(self.multi.clone()),
                    waiting: self.waiting.clone(),
                    published_mode: self.state.published_mode(),
                    transcribing: Arc::new({
                        let m = self.app.read(cx);
                        self.items
                            .iter()
                            .filter_map(|i| {
                                m.transcribe
                                    .view(&i.id)
                                    .map(|v| (i.id.clone(), (v.stage, v.fraction)))
                            })
                            .collect()
                    }),
                };
                div()
                    .id("library-list")
                    .role(Role::List)
                    .aria_label(tr_ctx!("list", "Captures"))
                    .key_context("LibraryList")
                    .track_focus(&self.list_focus)
                    .tab_stop(true)
                    .on_action(
                        cx.listener(|this, _: &SelectLeft, _, cx| this.move_selection(-1, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &SelectRight, _, cx| this.move_selection(1, cx)),
                    )
                    .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.move_vertical(-1, cx)))
                    .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.move_vertical(1, cx)))
                    .on_action(cx.listener(|this, _: &ClearSelection, _, cx| this.escape(cx)))
                    .on_action(cx.listener(|this, _: &OpenSelected, _, cx| {
                        if let Some(i) = this.state.selected {
                            this.open_index(i, cx);
                        }
                    }))
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        list(self.list.clone(), move |ix, _window, cx| {
                            render_row(&ctx, ix, cx)
                        })
                        .size_full(),
                    )
                    .into_any_element()
            }
        };

        let menu = self
            .menu
            .as_ref()
            .map(|m| self.card_menu(&t, m, window, cx));
        let content_w = f32::from(window.viewport_size().width) - SIDEBAR_WIDTH;
        let bar = (!self.multi.is_empty()).then(|| self.selection_bar(&t, content_w, cx));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .px(px(PAGE_PADDING))
            .pt(px(26.))
            .child(title_row)
            .children(banners)
            .child(toolbar)
            .child(body)
            .children(bar)
            .children(menu)
    }
}

impl LibraryView {
    /// The floating selection bar (design S11, S15, S20): `3 selected | Make a board, Export
    /// selected..., Delete | x`. No Copy: several images have no single clipboard meaning. The
    /// bar is as wide as its content and at most the content area less 48 px (`content_w` is the
    /// area right of the sidebar); when it would pass that, Delete, then Export selected, then
    /// Make a board turn into icon buttons (their labels stay as tooltips and accessible names);
    /// the counter never truncates and the clear button is always an icon.
    fn selection_bar(&self, t: &Theme, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let items = self.multi_items();
        let shots = items.iter().filter(|i| i.kind == Kind::Screenshot).count();
        let n = items.len();
        // Make a board: 2 to 12 screenshots, and nothing else selected.
        let can_board = (2..=12).contains(&shots) && shots == n;
        let can_export = shots > 0;
        let (counter, labels) = selection_texts(n as u64);
        let layout = bar_layout::selection_bar(
            bar_layout::text_w(&counter, 13.5, false, 500),
            [
                bar_layout::text_w(&labels[0], 13.5, false, 400),
                bar_layout::text_w(&labels[1], 13.5, false, 400),
                bar_layout::text_w(&labels[2], 13.5, false, 400),
            ],
            f64::from(content_w) - 48.0,
        );
        let v = cx.entity().downgrade();
        let action = |id: &'static str,
                      label: String,
                      glyph: &'static str,
                      enabled: bool,
                      with_label: bool| {
            let fg = t.text;
            div()
                .id(id)
                // The toolkit has no `aria_disabled`, but the element's own accessibility node
                // can be changed after the element is laid out: a button that cannot be used
                // stays a named button and is marked disabled there (UI Automation
                // `IsEnabled` false), is not focusable, and its reason is the description
                // (0.3.6 P-8, W-4).
                .role(Role::Button)
                .aria_label(SharedString::from(label.clone()))
                .when(!enabled, |d| {
                    d.a11y_synthetic_children(|b| b.parent_node().set_disabled())
                })
                .when(enabled, |d| d.focusable())
                .tab_stop(enabled)
                .h(px(bar_layout::SEL_BTN_H as f32))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(bar_layout::SEL_ICON_GAP as f32))
                .rounded(px(scale::RADIUS_SM))
                .whitespace_nowrap()
                .text_size(px(13.5))
                .text_color(rgba_of(fg))
                .when(enabled, |d| {
                    d.cursor_pointer().hover(|s| s.bg(rgba_of(t.raised)))
                })
                .when(!enabled, |d| d.opacity(0.4))
                .when(with_label, |d| d.px(px(bar_layout::SEL_BTN_PAD as f32)))
                .when(!with_label, |d| {
                    d.w(px(bar_layout::SEL_BTN_H as f32))
                        .tooltip(tip(label.clone(), Vec::new()))
                })
                .child(icon(glyph, bar_layout::SEL_ICON as f32, fg))
                .when(with_label, |d| d.child(SharedString::from(label)))
        };
        let [l_board, l_export, l_delete] = labels;
        let (v1, v2, v3, v4) = (v.clone(), v.clone(), v.clone(), v);
        div()
            .absolute()
            .bottom(px(28.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("selection-bar")
                    .role(Role::Toolbar)
                    .aria_label(tr!("Selection"))
                    .occlude()
                    .p(px(bar_layout::SEL_PAD as f32))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(bar_layout::SEL_GAP as f32))
                    .rounded(px(14.))
                    .border_1()
                    .border_color(rgba_of(t.line))
                    .bg(rgba_of(t.surface_2))
                    .shadow_lg()
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .px(px(bar_layout::SEL_COUNTER_PAD as f32))
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgba_of(t.text))
                            .child(SharedString::from(counter)),
                    )
                    .child(div().w(px(1.)).h(px(20.)).flex_none().bg(rgba_of(t.border)))
                    .child({
                        let b = action(
                            "bar-board",
                            l_board,
                            "layout-panel-left",
                            can_board,
                            layout.labels[0],
                        );
                        if can_board {
                            b.on_click(move |_, _, cx| {
                                v1.update(cx, |this, cx| this.make_board(cx)).ok();
                            })
                        } else {
                            match board_disabled_reason(shots, n) {
                                Some(why) => b
                                    .aria_description(SharedString::from(why.clone()))
                                    .tooltip(tip(why, Vec::new())),
                                None => b,
                            }
                        }
                    })
                    .child({
                        let b = action(
                            "bar-export",
                            l_export,
                            "folder-output",
                            can_export,
                            layout.labels[1],
                        );
                        if can_export {
                            b.on_click(move |_, _, cx| {
                                v2.update(cx, |this, cx| this.export_selected(cx)).ok();
                            })
                        } else {
                            b
                        }
                    })
                    // Delete uses the text colour; the destructive look is the confirmation's.
                    .child(
                        action("bar-delete", l_delete, "trash-2", true, layout.labels[2]).on_click(
                            move |_, _, cx| {
                                v3.update(cx, |this, cx| this.delete_selected(cx)).ok();
                            },
                        ),
                    )
                    .child(div().w(px(1.)).h(px(20.)).flex_none().bg(rgba_of(t.border)))
                    .child(
                        div()
                            .id("bar-clear")
                            .role(Role::Button)
                            .aria_label(tr!("Clear selection"))
                            .focusable()
                            .tab_stop(true)
                            .size(px(bar_layout::SEL_BTN_H as f32))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(scale::RADIUS_SM))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgba_of(t.raised)))
                            .tooltip(tip(tr!("Clear selection"), Vec::new()))
                            .child(icon("x", 16., t.text_2))
                            .on_click(move |_, _, cx| {
                                v4.update(cx, |this, cx| this.clear_selection(cx)).ok();
                            }),
                    ),
            )
            .into_any_element()
    }

    /// The card's context menu (LIB-1): a 220 px popover with an icon on every row, a key hint
    /// where one exists and a rule before Delete. While renaming it holds the title box instead.
    fn card_menu(
        &self,
        t: &Theme,
        m: &CardMenu,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mac = cfg!(target_os = "macos");
        let (hover, focus) = (rgba_of(t.raised), rgba_of(t.text));
        let panel = div()
            .id("card-menu")
            // The panel sits above the grid: without this a click on a menu entry also reaches the
            // card underneath and opens its detail (Rename jumped to the editor).
            .occlude()
            .role(Role::Menu)
            .aria_label(tr!("Capture actions"))
            // The board (S22) draws it 232 px wide: "Sao chép liên kết YouTube" needs the room.
            .w(px(232.))
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(1.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgba_of(t.line))
            .bg(rgba_of(t.surface_2))
            .shadow_lg()
            .text_size(px(13.5))
            .text_color(rgba_of(t.text_2))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)));
        let body = if m.renaming {
            let ft = FieldTokens::of(t);
            let allowed = self
                .items
                .get(m.ix)
                .is_some_and(|i| rename_allowed(self.rename_input.read(cx).text(), &i.title))
                && !self.rename_busy;
            let mut save = button(
                t,
                "rename-save",
                tr_ctx!("button", "Rename"),
                ButtonKind::Primary,
            );
            save = if allowed {
                save.on_click(cx.listener(|this, _, _, cx| this.commit_rename(cx)))
            } else {
                // Disabled while the name is empty or unchanged.
                save.opacity(ft.disabled_opacity as f32 / 100.)
                    .cursor_default()
            };
            panel
                .w(px(300.))
                .gap(px(8.))
                .p(px(12.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgba_of(t.text_2))
                        // The visible label of the field; the field keeps its own aria label.
                        .child(SharedString::from(tr_ctx!("field", "Name"))),
                )
                .child(self.rename_input.clone())
                // A refusal shows in the field itself (red frame, reason under it); the hint stays.
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(px(11.5))
                        .text_color(rgba_of(t.faint))
                        // i18n-ignore: a key name stays in English on its keycap
                        .child(keycap(t, "Enter"))
                        .child(shrink_text(tr_ctx!("edit hint", "rename")))
                        .child(shrink_text("\u{00B7}"))
                        // i18n-ignore: a key name stays in English on its keycap
                        .child(keycap(t, "Esc"))
                        .child(shrink_text(tr_ctx!("edit hint", "cancel"))),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            button(
                                t,
                                "rename-cancel",
                                tr_ctx!("button", "Cancel"),
                                ButtonKind::Ghost,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.close_menu(cx))),
                        )
                        .child(save),
                )
        } else {
            let actions = self
                .items
                .get(m.ix)
                .map_or_else(|| CardAction::ALL.to_vec(), CardAction::for_item);
            let menu_item = self.items.get(m.ix).cloned();
            let mut panel = panel;
            // B1: the upload of this capture waits for a sign-in; say what the choices do.
            let waiting_id = self
                .items
                .get(m.ix)
                .filter(|i| self.waiting.contains_key(&i.id))
                .map(|i| i.id.clone());
            if let Some(id) = waiting_id {
                let (a_re, a_cancel) = (self.app.clone(), id.clone());
                panel = panel
                    .child(
                        div()
                            .px(px(10.))
                            .py(px(6.))
                            .text_size(px(12.))
                            .text_color(rgba_of(t.warning))
                            .child(SharedString::from(tr!(
                                "The upload is paused, not lost. Delete and rename still work; deleting cancels the paused upload."
                            ))),
                    )
                    .child(
                        div()
                            .id("card-menu-reconnect")
                            .role(Role::MenuItem)
                            .aria_label(tr!("Reconnect"))
                            .focusable()
                            .tab_stop(true)
                            .min_h(px(34.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .rounded(px(scale::RADIUS_SM))
                            .text_color(rgba_of(t.text))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_menu(cx);
                                // Accounts are reconnected where they are set up.
                                app::set_route(&a_re, Route::Destinations, cx);
                            }))
                            .child(icon("cloud-alert", 15., t.text))
                            .child(tr!("Reconnect")),
                    )
                    .child(
                        div()
                            .id("card-menu-cancel-upload")
                            .role(Role::MenuItem)
                            .aria_label(tr!("Cancel upload"))
                            .focusable()
                            .tab_stop(true)
                            .min_h(px(34.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .rounded(px(scale::RADIUS_SM))
                            .text_color(rgba_of(t.text_2))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cancel_upload(&a_cancel, cx)
                            }))
                            .child(icon("x", 15., t.text_2))
                            .child(tr!("Cancel upload")),
                    )
                    .child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(rgba_of(t.border)));
            }
            let mut prev: Option<CardAction> = None;
            for a in actions {
                let fg = if a == CardAction::Delete {
                    t.warning
                } else {
                    t.text_2
                };
                // The rule before the destructive row, and (S22) after the video's own entries.
                let rule_before = a == CardAction::Delete
                    || (a != CardAction::OpenPublished
                        && prev == Some(CardAction::CopyPublishedLink));
                if rule_before {
                    panel =
                        panel.child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(rgba_of(t.border)));
                }
                prev = Some(a);
                let label = a.label_for(
                    crate::platform_text::Platform::current(),
                    menu_item.as_ref(),
                );
                panel = panel.child(
                    div()
                        .id(SharedString::from(format!("card-menu-{}", a.key(mac))))
                        .role(Role::MenuItem)
                        .aria_label(SharedString::from(label.clone()))
                        .focusable()
                        .tab_stop(true)
                        .min_h(px(34.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .rounded(px(scale::RADIUS_SM))
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .text_color(rgba_of(fg))
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .focus_visible(move |s| s.border_color(focus))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.run_card_action(a, window, cx)
                        }))
                        .child(icon(a.glyph(), 15., fg))
                        .child(label)
                        .children(a.hint().map(|h| {
                            div()
                                .ml_auto()
                                .text_size(px(11.))
                                .text_color(rgba_of(t.faint))
                                .mono()
                                .child(h)
                        })),
                );
            }
            panel
        };
        // Anchored at the pointer or the "..." button, drawn above the grid, kept inside the window.
        deferred(
            anchored()
                .position(point(m.at.x, m.at.y))
                .anchor(m.anchor)
                .snap_to_window_with_margin(px(8.))
                .child(body),
        )
        .with_priority(10)
        .into_any_element()
    }
}

/// Minimum usable content width (avoids negative widths in a tiny window).
const CARD_FLOOR: f32 = 200.;

/// A centred empty or error state: an icon tile, the title, a line of text and an action.
fn empty_state(
    t: &Theme,
    glyph: &'static str,
    title: &str,
    body: &str,
    action: Option<AnyElement>,
) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .child(
            div()
                .size(px(48.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(scale::RADIUS_LG))
                .border_1()
                .border_color(rgba_of(t.border))
                .bg(rgba_of(t.surface))
                .child(icon(glyph, 22., t.text_3)),
        )
        .child(
            div()
                .text_size(px(type_scale::H2))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(title.to_owned())),
        )
        .when(!body.is_empty(), |d| {
            d.child(
                div()
                    .max_w(px(420.))
                    .text_align(gpui::TextAlign::Center)
                    .text_color(rgba_of(t.text_3))
                    .child(SharedString::from(body.to_owned())),
            )
        })
        .children(action)
        .into_any_element()
}

#[cfg(test)]
mod board_reason_tests {
    use super::board_disabled_reason;

    #[test]
    fn the_board_button_says_why_it_is_off() {
        assert!(board_disabled_reason(2, 2).is_none());
        assert!(board_disabled_reason(12, 12).is_none());
        assert!(board_disabled_reason(1, 1).unwrap().contains("at least 2"));
        assert!(board_disabled_reason(13, 13).unwrap().contains("13"));
        assert!(board_disabled_reason(3, 4)
            .unwrap()
            .contains("screenshots only"));
    }
}

#[cfg(test)]
mod rename_tests {
    use super::rename_allowed;

    #[test]
    fn rename_needs_a_new_non_empty_name() {
        assert!(!rename_allowed("", "Demo"));
        assert!(!rename_allowed("   ", "Demo"));
        assert!(!rename_allowed("Demo", "Demo"));
        assert!(!rename_allowed(" Demo ", "Demo"));
        assert!(rename_allowed("Demo 2", "Demo"));
        assert!(rename_allowed("demo", "Demo"));
    }
}

#[cfg(test)]
mod s037_header_tests {
    use super::*;

    /// A divider follows "Needs attention" and goes before Boards (design S037).
    #[test]
    fn dividers_follow_needs_attention_and_precede_boards() {
        let all = [
            Chip::NeedsAttention,
            Chip::Imported,
            Chip::Uploaded,
            Chip::Published,
            Chip::Boards,
        ];
        let at: Vec<bool> = (0..all.len())
            .map(|i| chip_divider_before(&all, i))
            .collect();
        assert_eq!(at, [false, true, false, false, true]);
        // Without "Needs attention" only the Boards divider is left.
        let few = [Chip::Imported, Chip::Uploaded];
        assert!(!chip_divider_before(&few, 0) && !chip_divider_before(&few, 1));
        assert!(!chip_divider_before(&[Chip::Boards], 0));
    }

    #[test]
    fn the_search_chord_is_a_platform_key() {
        assert!(matches!(search_hint(), "\u{2318}F" | "Ctrl+F"));
    }
}
