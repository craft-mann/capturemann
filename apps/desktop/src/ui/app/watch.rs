use super::*;

/// Polls the daemon's agent activity log every 2 s: refreshes the sidebar card and shows the
/// agent toast for each newly allowed agent action. The log is the only source of agent
/// identity the daemon exposes (events carry no actor), so this is a cheap poll, not a push.
pub fn start_agent_watch(app: &Entity<AppModel>, cx: &mut App) {
    let app2 = app.clone();
    cx.spawn(async move |cx| loop {
        cx.background_executor().timer(Duration::from_secs(2)).await;
        cx.update(|cx| {
            let (backend, seen) = {
                let m = app2.read(cx);
                (m.backend.clone(), m.agent_seen)
            };
            let Some(daemon) = backend.daemon.as_ref() else {
                return;
            };
            let activity = daemon.activity();
            let fresh = crate::agent_status::new_entries(seen, &activity);
            let total = activity.len();
            if fresh.is_empty() && total == seen {
                return;
            }
            let toasts: Vec<ToastSpec> = fresh
                .iter()
                .filter(|e| crate::agent_status::started_by_agent(e.decision))
                // The recording controller shows its own agent toast from the start event.
                .filter(|e| e.tool != "start_recording")
                .map(|e| ToastSpec::for_agent_call(e.tool.clone(), e.client.clone()))
                .collect();
            app2.update(cx, |m, cx| {
                m.agent_seen = total;
                cx.notify();
            });
            for spec in toasts {
                push_toast(&app2, spec, cx);
            }
        });
    })
    .detach();
}

/// How often the meeting notice looks at who uses the microphone.
const MEETING_EVERY: Duration = Duration::from_secs(3);

/// The notice when a meeting starts (VOC-5): while the switch is on, reads who uses the
/// microphone and asks once per call. Off: the system is not asked at all (AC1).
pub fn start_meeting_watch(app: &Entity<AppModel>, cx: &mut App) {
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let mut watch = cm_audio::MeetingWatch::default();
        let mut failing = false;
        loop {
            cx.background_executor().timer(MEETING_EVERY).await;
            let on =
                cx.update(|cx| crate::meeting::enabled(&app2.read(cx).backend.settings.snapshot()));
            if !on {
                watch.clear();
                continue;
            }
            let users = cx
                .background_executor()
                .spawn(async { cm_audio::mic_users() })
                .await;
            let users = match users {
                Ok(u) => {
                    failing = false;
                    u
                }
                Err(e) => {
                    // Once per run of failures: it is read every few seconds.
                    if !std::mem::replace(&mut failing, true) {
                        log::warn!("meeting notice: cannot read who uses the microphone: {e}");
                    }
                    continue;
                }
            };
            cx.update(|cx| {
                let never = crate::meeting::never_ask(&app2.read(cx).backend.settings.snapshot());
                let recording = crate::ui::recording::is_active(&app2, cx);
                for found in watch.observe(Instant::now(), &users, recording, &never) {
                    log::info!("meeting notice: {} uses the microphone", found.name);
                    push_toast(&app2, crate::meeting::notice(&found), cx);
                }
            });
        }
    })
    .detach();
}

/// Publishes the Studio window's CGWindowID twice a second (main thread), so recordings and
/// screenshots include the library window while it is on screen and drop it as soon as it is
/// closed or minimized (REC-6.AC8). The daemon's provider reads the published value from
/// capture threads; see `studio_window`.
pub fn start_studio_window_watch(app: &Entity<AppModel>, cx: &mut App) {
    let app2 = app.clone();
    cx.spawn(async move |cx| loop {
        cx.update(|cx| sync_studio_window(&app2, cx));
        cx.background_executor()
            .timer(Duration::from_millis(500))
            .await;
    })
    .detach();
}

/// Where the OS cannot exclude a window from capture (Linux), hides the toast stack while a
/// capture runs and brings it back after (`capture_cloak`). Does nothing elsewhere.
pub fn start_capture_cloak_watch(app: &Entity<AppModel>, cx: &mut App) {
    if !crate::platform_window::needs_capture_cloak() {
        return;
    }
    crate::capture_cloak::enable();
    let app2 = app.clone();
    cx.spawn(async move |cx| loop {
        cx.update(|cx| {
            use crate::capture_cloak::{self as cloak, Step};
            match cloak::poll(Instant::now()) {
                Step::Hide => {
                    log::debug!("capture cloak: hiding the toasts");
                    cloak::mark_hidden(Instant::now());
                    sync_toasts(&app2, cx);
                }
                Step::Restore => {
                    log::debug!("capture cloak: showing the toasts again");
                    cloak::mark_restored();
                    sync_toasts(&app2, cx);
                }
                Step::Idle => {}
            }
        });
        cx.background_executor()
            .timer(Duration::from_millis(40))
            .await;
    })
    .detach();
}

/// One refresh of the published Studio window id.
pub fn sync_studio_window(app: &Entity<AppModel>, cx: &mut App) {
    let id = match app.read(cx).studio {
        Some(handle) => handle
            .update(cx, |_, window, _| {
                crate::platform_window::capture_window_id(window)
            })
            .ok()
            .flatten(),
        None => None,
    };
    crate::studio_window::publish(id);
    // Wayland: toasts are banners in the Studio window for as long as it exists (see
    // `toasts_in_window`); a window the user closed is noticed here.
    let open = app
        .read(cx)
        .studio
        .is_some_and(|h| h.update(cx, |_, _, _| ()).is_ok());
    if open != app.read(cx).studio_open {
        app.update(cx, |m, _| m.studio_open = open);
        sync_toasts(app, cx);
    }
}

/// How often the app looks at the bundle folders when it comes to the front (R1-6).
pub const RESCAN_EVERY: Duration = Duration::from_secs(10);

/// Whether a rescan is due: never while one runs, and at most every [`RESCAN_EVERY`] unless
/// `force`d.
pub fn rescan_due(last: Option<Instant>, busy: bool, now: Instant, force: bool) -> bool {
    !busy && (force || last.is_none_or(|t| now.saturating_duration_since(t) >= RESCAN_EVERY))
}

/// Whether a daemon error says the capture's bundle is gone (`no bundle at ...`, `no capture ...`):
/// the library row is a ghost and a rescan drops it (R1-6).
pub fn looks_missing(message: &str) -> bool {
    message.starts_with("no bundle at")
        || message.contains("no capture `")
        || message.contains("No such file or directory")
}

/// A capture could not be opened with `message`: when its folder is gone, rescan so the ghost row
/// disappears (R1-6).
pub fn note_open_failed(message: &str, cx: &mut App) {
    if !looks_missing(message) {
        return;
    }
    if let Some(app) = cx.try_global::<AppHandle>().map(|h| h.0.clone()) {
        request_rescan(&app, true, cx);
    }
}

/// Remembers that capture `id` changed and tells the views (the library reloads; only this
/// capture's thumbnail is dropped).
pub fn capture_changed(app: &Entity<AppModel>, id: Option<&str>, cx: &mut App) {
    app.update(cx, |m, cx| {
        if let Some(id) = id {
            if !m.changed_captures.iter().any(|c| c == id) && m.changed_captures.len() < 256 {
                m.changed_captures.push(id.to_owned());
            }
        }
        m.library_epoch += 1;
        cx.notify();
    });
}

/// R1-6: rebuilds the library index from the bundle folders on a worker thread (bundles copied in
/// appear, deleted ones stop being ghost rows). Called at startup, when the app comes to the front
/// (throttled to once per [`RESCAN_EVERY`]) and when opening a capture failed because its folder
/// is gone (`force`). The library reloads when something changed.
pub fn request_rescan(app: &Entity<AppModel>, force: bool, cx: &mut App) {
    let (daemon, due) = {
        let m = app.read(cx);
        (
            m.backend.daemon.clone(),
            rescan_due(m.last_rescan, m.rescan_busy, Instant::now(), force),
        )
    };
    let Some(daemon) = daemon.filter(|_| due) else {
        return;
    };
    app.update(cx, |m, _| {
        m.rescan_busy = true;
        m.last_rescan = Some(Instant::now());
    });
    let (rt, app2) = (app.read(cx).backend.rt.clone(), app.clone());
    cx.spawn(async move |cx| {
        let res = rt
            .spawn(async move { crate::backend::Backend::rescan_library(&daemon).await })
            .await;
        cx.update(|cx| {
            let summary = match res {
                Ok(Ok(s)) => Some(s),
                Ok(Err(e)) => {
                    log::warn!("library rescan failed: {e}");
                    None
                }
                Err(e) => {
                    log::warn!("library rescan failed: {e}");
                    None
                }
            };
            let changed = app2.update(cx, |m, _| {
                m.rescan_busy = false;
                let Some(s) = summary else { return false };
                let changed = s.removed > 0 || m.last_indexed != Some(s.indexed);
                m.last_indexed = Some(s.indexed);
                changed
            });
            if changed {
                capture_changed(&app2, None, cx);
            }
        });
    })
    .detach();
}

/// How often the tray's "Recent captures" list asks the library again (captures made by the CLI,
/// an agent or another window do not bump `library_epoch` of this process).
const RECENTS_EVERY: Duration = Duration::from_secs(10);

/// Keeps the tray's "Recent captures" list the newest screenshots of the library, not only the
/// ones this run of the app took (CAP-2, 0.2.6 bug: the Linux tray listed just its own capture).
/// Asks once at start, then every [`RECENTS_EVERY`], and sends the list on only when it changed.
pub fn start_tray_recents_watch(app: &Entity<AppModel>, cx: &mut App) {
    let app2 = app.clone();
    cx.spawn(async move |cx| loop {
        let (backend, has_tray) = cx.update(|cx| {
            let m = app2.read(cx);
            (m.backend.clone(), m.tray.is_some())
        });
        if has_tray {
            if let Some(daemon) = backend.daemon.clone() {
                let got = backend
                    .rt
                    .spawn(async move {
                        Backend::call(
                            &daemon,
                            "list_library",
                            serde_json::json!({ "limit": TRAY_RECENTS, "kind": "screenshot" }),
                        )
                        .await
                    })
                    .await;
                if let Ok(Ok(page)) = got {
                    if let Some((items, _, _)) = crate::library::parse_page(&page) {
                        let recents = recents_from(&items);
                        cx.update(|cx| {
                            let changed = app2.update(cx, |m, _| {
                                let changed = m.recents != recents;
                                m.recents = recents;
                                changed
                            });
                            if changed {
                                refresh_tray_recents(&app2, cx);
                            }
                        });
                    }
                }
            }
        }
        cx.background_executor().timer(RECENTS_EVERY).await;
    })
    .detach();
}

/// The tray lists at most this many captures.
const TRAY_RECENTS: usize = 5;

/// `(capture id, title)` of the newest items, in the library's order (newest first).
pub fn recents_from(items: &[crate::library::CaptureItem]) -> Vec<(String, String)> {
    items
        .iter()
        .filter(|i| !i.broken)
        .take(TRAY_RECENTS)
        .map(|i| (i.id.clone(), i.title.clone()))
        .collect()
}

#[cfg(test)]
mod recents_tests {
    use super::*;
    use serde_json::json;

    fn page(n: usize) -> serde_json::Value {
        let captures: Vec<_> = (0..n)
            .map(|i| {
                json!({
                    "id": format!("c{i}"), "title": format!("Shot {i}"), "kind": "screenshot",
                    "created": "2026-11-08T10:00:00Z", "size_bytes": 1
                })
            })
            .collect();
        json!({ "captures": captures })
    }

    /// CAP-2: the tray lists the library's newest captures (at most five, in the library's order).
    #[test]
    fn the_tray_recents_follow_the_library_not_only_this_run() {
        let (items, _, _) = crate::library::parse_page(&page(8)).expect("a page");
        let r = recents_from(&items);
        assert_eq!(r.len(), 5);
        assert_eq!(r[0], ("c0".to_owned(), "Shot 0".to_owned()));
    }
}
