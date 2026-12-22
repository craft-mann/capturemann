//! Ask your recordings (ASK-4): what the buttons of its AI-page section and its page do. The
//! switch is the app-only setting `ai.ask_library`, written through `set_settings` as the user
//! like the other `ai.*` keys. The search model is downloaded only by the Download button, whose
//! label names the size (the press is the confirmation, as for the text models).

use std::time::Duration;

use gpui::{App, Entity};
use serde_json::Value;

use crate::ai::ask::{self, AnswerView, AskState, AskStatus};
use crate::ui::ai::client_of;
use crate::ui::app::{self, AppModel};

/// How often the status is read again while something is going on (an index run, a download).
const POLL: Duration = Duration::from_secs(2);

/// Reads `get_ask_status`; keeps reading every [`POLL`] while an index run or the download goes
/// on. Safe to call often: a read that finds nothing going on does not schedule another.
pub fn refresh_status(app: &Entity<AppModel>, cx: &mut App) {
    let Some(client) = client_of(app, cx) else {
        return;
    };
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let res = client.get_ask_status().await;
        // The download finished (or failed) when its job is no longer running.
        let job = cx.update(|cx| app2.read(cx).ask.download_job.clone());
        let job_running = match &job {
            Some(id) => matches!(
                client.job_state(id).await.as_deref(),
                Some("queued" | "running" | "paused")
            ),
            None => false,
        };
        let again = cx.update(|cx| {
            app2.update(cx, |m, cx| {
                if let Ok(v) = &res {
                    m.ask.status = AskStatus::from_answer(v);
                }
                if job.is_some() && !job_running {
                    m.ask.download_job = None;
                    if !m.ask.status.model_installed {
                        m.ask.download_note =
                            Some(cm_i18n::tr!("The download did not finish. Try again."));
                    }
                }
                cx.notify();
                m.ask.status.building || m.ask.download_job.is_some()
            })
        });
        if again {
            cx.background_executor().timer(POLL).await;
            cx.update(|cx| refresh_status(&app2, cx));
        }
    })
    .detach();
}

/// The switch: shown at once, saved as `ai.ask_library`, then the status is read again (the
/// daemon starts or stops building the index).
pub fn set_enabled(app: &Entity<AppModel>, on: bool, cx: &mut App) {
    app.update(cx, |m, cx| {
        m.ask.status.enabled = on;
        cx.notify();
    });
    app::set_setting(app, ask::KEY_ASK_LIBRARY, Value::Bool(on), cx);
    // The setting write and the daemon's pass take a moment; read the status after both.
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(600))
            .await;
        cx.update(|cx| refresh_status(&app2, cx));
    })
    .detach();
}

/// "Download the search model": starts `download_ask_model` (the button named the size).
pub fn start_download(app: &Entity<AppModel>, cx: &mut App) {
    let Some(client) = client_of(app, cx) else {
        return;
    };
    app.update(cx, |m, cx| {
        m.ask.download_note = None;
        cx.notify();
    });
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let res = client.download_ask_model().await;
        cx.update(|cx| {
            app2.update(cx, |m, cx| {
                match res {
                    Ok(job) => m.ask.download_job = Some(job),
                    Err(e) => m.ask.download_note = Some(e.message),
                }
                cx.notify();
            });
            refresh_status(&app2, cx);
        });
    })
    .detach();
}

/// Stops the running download.
pub fn cancel_download(app: &Entity<AppModel>, cx: &mut App) {
    let (Some(client), Some(job)) = (client_of(app, cx), app.read(cx).ask.download_job.clone())
    else {
        return;
    };
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let _ = client.cancel_job(&job).await;
        cx.update(|cx| refresh_status(&app2, cx));
    })
    .detach();
}

/// "Remove the search model".
pub fn remove_model(app: &Entity<AppModel>, cx: &mut App) {
    let Some(client) = client_of(app, cx) else {
        return;
    };
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let res = client.remove_ask_model().await;
        cx.update(|cx| {
            if let Err(e) = res {
                app2.update(cx, |m, cx| {
                    m.ask.download_note = Some(e.message);
                    cx.notify();
                });
            }
            refresh_status(&app2, cx);
        });
    })
    .detach();
}

/// Asks `question`. The answer (or the reason there is none) lands in `AppModel::ask.state`.
pub fn ask(app: &Entity<AppModel>, question: String, cx: &mut App) {
    let question = question.trim().to_owned();
    if question.is_empty() {
        return;
    }
    let Some(client) = client_of(app, cx) else {
        return;
    };
    app.update(cx, |m, cx| {
        m.ask.state = AskState::Asking(question.clone());
        cx.notify();
    });
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let res = client.ask_library(&question).await;
        cx.update(|cx| {
            app2.update(cx, |m, cx| {
                // A newer question replaced this one while it ran: its answer is not shown.
                if m.ask.state != AskState::Asking(question.clone()) {
                    return;
                }
                m.ask.state = match res {
                    Ok(v) => match AnswerView::from_answer(&question, &v) {
                        Some(a) => AskState::Answered(a),
                        None => AskState::Failed {
                            reason: None,
                            text: cm_i18n::tr!("The answer could not be read."),
                        },
                    },
                    Err(e) => AskState::Failed {
                        reason: e.reason.clone(),
                        text: ask::failure_text(&e),
                    },
                };
                cx.notify();
            })
        });
    })
    .detach();
}
