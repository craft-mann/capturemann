//! The fast live engine's files (N1): what the buttons of its AI-page section do. The files are
//! downloaded only by a Download button (the daemon then asks for a confirmation that names the
//! size, the licence and the folder).

use std::time::Duration;

use gpui::{App, Entity};

use crate::ui::ai::client_of;
use crate::ui::app::AppModel;

const POLL: Duration = Duration::from_secs(2);

/// Reads `list_live_models` and, while a download runs, again every [`POLL`].
pub fn refresh(app: &Entity<AppModel>, cx: &mut App) {
    let Some(client) = client_of(app, cx) else {
        return;
    };
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let res = client.list_live_models().await;
        let jobs = cx.update(|cx| app2.read(cx).live_models.jobs.clone());
        let mut running = Vec::new();
        for (model, job) in jobs {
            if matches!(
                client.job_state(&job).await.as_deref(),
                Some("queued" | "running" | "paused")
            ) {
                running.push((model, job));
            }
        }
        let again = cx.update(|cx| {
            app2.update(cx, |m, cx| {
                if let Ok(v) = &res {
                    m.live_models.apply_list(v);
                }
                let ended: Vec<String> = m
                    .live_models
                    .jobs
                    .iter()
                    .filter(|j| !running.contains(j))
                    .map(|(model, _)| model.clone())
                    .collect();
                m.live_models.jobs = running.clone();
                for model in ended {
                    let done = m
                        .live_models
                        .rows
                        .iter()
                        .any(|r| r.id == model && r.installed);
                    if !done {
                        m.live_models.note =
                            Some(cm_i18n::tr!("The download did not finish. Try again."));
                    }
                }
                cx.notify();
                !m.live_models.jobs.is_empty()
            })
        });
        if again {
            cx.background_executor().timer(POLL).await;
            cx.update(|cx| refresh(&app2, cx));
        }
    })
    .detach();
}

/// "Download": starts `download_live_model` for `model`.
pub fn start_download(app: &Entity<AppModel>, model: String, cx: &mut App) {
    let Some(client) = client_of(app, cx) else {
        return;
    };
    app.update(cx, |m, cx| {
        m.live_models.note = None;
        cx.notify();
    });
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let res = client.download_live_model(&model).await;
        cx.update(|cx| {
            app2.update(cx, |m, cx| {
                match res {
                    Ok(job) => m.live_models.jobs.push((model, job)),
                    Err(e) => m.live_models.note = Some(e.message),
                }
                cx.notify();
            });
            refresh(&app2, cx);
        });
    })
    .detach();
}

/// Stops a running download.
pub fn cancel_download(app: &Entity<AppModel>, model: &str, cx: &mut App) {
    let Some(job) = app.read(cx).live_models.job_of(model).map(str::to_owned) else {
        return;
    };
    let Some(client) = client_of(app, cx) else {
        return;
    };
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let _ = client.cancel_job(&job).await;
        cx.update(|cx| refresh(&app2, cx));
    })
    .detach();
}

/// "Remove".
pub fn remove(app: &Entity<AppModel>, model: String, cx: &mut App) {
    let Some(client) = client_of(app, cx) else {
        return;
    };
    let app2 = app.clone();
    cx.spawn(async move |cx| {
        let res = client.remove_live_model(&model).await;
        cx.update(|cx| {
            if let Err(e) = res {
                app2.update(cx, |m, cx| {
                    m.live_models.note = Some(e.message);
                    cx.notify();
                });
            }
            refresh(&app2, cx);
        });
    })
    .detach();
}
