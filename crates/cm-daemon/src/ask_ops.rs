//! The background index of Ask your recordings (ASK-1, `specs/features/22-ask-library.md`).
//!
//! A task started by [`Daemon::start_ask_indexer`] keeps the chunk index in step with the library
//! **only while `ai.ask_library` is on** and the search model is downloaded: it reacts to
//! `transcript.ready`, `transcript.normalized`, `capture.*` and to `settings.changed` for an
//! `ai.ask*` key, waits until the library has been quiet for [`AskOptions::debounce`], then runs
//! [`cm_ai::ask::index::sync_library`]. The library lock is never held while embedding. While the
//! setting is off no chunk is made and no helper process starts (ASK-1.AC1).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use cm_library::index::Library;
use serde::Serialize;
use serde_json::{json, Value};

use crate::ai::AskService;
use crate::engines::SettingsStore;
use crate::events::{self, EventBus};

/// The setting that turns the feature on (Settings -> AI models -> Ask your recordings).
pub const SETTING_ASK_LIBRARY: &str = "ai.ask_library";
/// `{ indexed, total, changed, dropped }` after each run.
pub const ASK_INDEX_UPDATED: &str = "ask.index_updated";

pub fn ask_enabled(settings: &serde_json::Map<String, Value>) -> bool {
    settings.get(SETTING_ASK_LIBRARY).and_then(Value::as_bool) == Some(true)
}

/// What the status shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AskStatus {
    /// `ai.ask_library` is on.
    pub enabled: bool,
    /// The search model is downloaded.
    pub model_installed: bool,
    /// A run is going on right now.
    pub building: bool,
    /// Captures with a transcript.
    pub total: usize,
    /// Of those, indexed.
    pub indexed: usize,
    /// Why nothing is being built (`ask_library_off`, `no_embedding_model`) or the last error.
    pub reason: Option<String>,
    pub error: Option<String>,
    /// The library changed (a transcript was edited, a recording added or removed) and the index
    /// has not followed yet: the debounce is running or a pass has not finished. Not part of the
    /// status an agent sees; `ask_library` waits on it so an answer never uses the old words.
    #[serde(skip)]
    pub pending: bool,
}

/// Timing of the indexer (tests shorten it).
#[derive(Debug, Clone, Copy)]
pub struct AskOptions {
    /// The library must be quiet this long before a run starts.
    pub debounce: Duration,
}

impl Default for AskOptions {
    fn default() -> Self {
        AskOptions {
            debounce: Duration::from_secs(3),
        }
    }
}

/// Ends the task when dropped.
pub(crate) struct AskGuard(tokio::task::AbortHandle);

impl Drop for AskGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The indexer's state inside the daemon.
pub(crate) struct AskRuntime {
    pub(crate) status: Arc<Mutex<AskStatus>>,
    pub(crate) wake: Arc<tokio::sync::Notify>,
    pub(crate) guard: Mutex<Option<AskGuard>>,
}

impl AskRuntime {
    pub(crate) fn new() -> AskRuntime {
        AskRuntime {
            status: Arc::new(Mutex::new(AskStatus::default())),
            wake: Arc::new(tokio::sync::Notify::new()),
            guard: Mutex::new(None),
        }
    }
}

fn relevant(name: &str, data: &Value) -> bool {
    match name {
        events::TRANSCRIPT_READY
        | events::TRANSCRIPT_NORMALIZED
        | events::CAPTURE_CREATED
        | events::CAPTURE_REVISED
        | events::CAPTURE_DELETED => true,
        events::SETTINGS_CHANGED => data["keys"].as_array().is_some_and(|k| {
            k.iter()
                .any(|k| k.as_str().is_some_and(|k| k.starts_with("ai.ask")))
        }),
        _ => false,
    }
}

fn set_status(status: &Mutex<AskStatus>, f: impl FnOnce(&mut AskStatus)) {
    f(&mut status.lock().unwrap_or_else(PoisonError::into_inner));
}

/// One pass: reads the settings, and when on and ready, syncs the index.
fn run_once(
    library: &Arc<Mutex<Library>>,
    settings: &Arc<dyn SettingsStore>,
    ask: &Arc<dyn AskService>,
    events: &EventBus,
    status: &Arc<Mutex<AskStatus>>,
) {
    let enabled = settings.all().map(|s| ask_enabled(&s)).unwrap_or(false);
    let installed = ask.installed();
    if !enabled || !installed {
        set_status(status, |s| {
            s.enabled = enabled;
            s.model_installed = installed;
            s.building = false;
            s.reason = Some(
                if enabled {
                    "no_embedding_model"
                } else {
                    "ask_library_off"
                }
                .into(),
            );
        });
        return;
    }
    let embedder = match ask.embedder() {
        Ok(e) => e,
        Err(e) => {
            set_status(status, |s| {
                s.enabled = true;
                s.model_installed = installed;
                s.building = false;
                s.reason = Some("no_embedding_model".into());
                s.error = Some(e.to_string());
            });
            return;
        }
    };
    set_status(status, |s| {
        s.enabled = true;
        s.model_installed = true;
        s.building = false;
        s.reason = None;
        s.error = None;
    });
    let st = status.clone();
    let on = status.clone();
    // "Building" means chunks are being embedded now, not that a pass is looking at the library.
    let mut on_embed = || set_status(&on, |s| s.building = true);
    let mut progress = |done: usize, total: usize| {
        set_status(&st, |s| {
            s.total = total;
            // Only a real build moves the counter: a pass that finds nothing to do must not make
            // "indexed n of m" flicker.
            if s.building {
                s.indexed = done;
            }
        });
        // Stop between two captures when the setting was turned off meanwhile.
        true
    };
    match cm_ai::ask::index::sync_library(library, embedder.as_ref(), &mut on_embed, &mut progress)
    {
        Ok(r) => {
            set_status(status, |s| {
                s.building = false;
                s.total = r.total;
                s.indexed = r.indexed;
            });
            events.publish(
                ASK_INDEX_UPDATED,
                json!({ "indexed": r.indexed, "total": r.total,
                        "changed": r.changed, "dropped": r.dropped }),
            );
        }
        Err(e) => {
            log::warn!("ask index: {e}");
            set_status(status, |s| {
                s.building = false;
                s.error = Some(e.to_string());
            });
        }
    }
}

pub(crate) fn spawn(
    library: Arc<Mutex<Library>>,
    settings: Arc<dyn SettingsStore>,
    ask: Arc<dyn AskService>,
    events: EventBus,
    rt: &AskRuntime,
    opts: AskOptions,
) -> AskGuard {
    let status = rt.status.clone();
    let wake = rt.wake.clone();
    let mut rx = events.subscribe();
    let h = tokio::spawn(async move {
        let mut dirty = true;
        loop {
            if dirty {
                // Wait for quiet: more events inside the debounce extend it.
                loop {
                    tokio::select! {
                        () = tokio::time::sleep(opts.debounce) => break,
                        r = rx.recv() => match r {
                            Ok(ev) if !relevant(&ev.name, &ev.data) => {}
                            Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                set_status(&status, |s| s.pending = true);
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                        },
                        () = wake.notified() => break,
                    }
                }
                let (l, s, a, e, st) = (
                    library.clone(),
                    settings.clone(),
                    ask.clone(),
                    events.clone(),
                    status.clone(),
                );
                let _ = tokio::task::spawn_blocking(move || run_once(&l, &s, &a, &e, &st)).await;
                // Events that arrived during the pass set `pending` again through the loop below.
                set_status(&status, |s| s.pending = false);
            }
            tokio::select! {
                r = rx.recv() => match r {
                    Ok(ev) => {
                        dirty = relevant(&ev.name, &ev.data);
                        if dirty {
                            set_status(&status, |s| s.pending = true);
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        dirty = true;
                        set_status(&status, |s| s.pending = true);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                },
                () = wake.notified() => dirty = true,
            }
        }
    });
    AskGuard(h.abort_handle())
}
