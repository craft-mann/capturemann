//! `ask_library` and `get_ask_status` (ASK-2, ASK-3, 0.4.1): questions across the library,
//! answered by the built-in text model from retrieved transcript chunks with checked citations.
//!
//! Read-only and Free: nothing in the library changes. Everything runs on this computer (the
//! search model and the text model are helper processes on loopback). A missing piece is a named
//! error, never an empty answer: `ask_library_off`, `no_text_model`, `no_embedding_model`,
//! `index_building` (with progress).

use std::collections::{HashMap, HashSet};

use cm_ai::ask::{respond, retrieve, vector};
use cm_ai::text_model::TextModelError;
use cm_library::index::ListQuery;
use cm_library::manifest::CaptureKind;
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime, Time};

use super::*;
use crate::ask_ops::{ask_enabled, SETTING_ASK_LIBRARY};
use crate::text_model_ops::setup_error;

/// How long an answer waits for the index to follow a change just made.
const INDEX_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// The longest question, characters.
pub const MAX_QUESTION_CHARS: usize = 2000;

/// A named setup problem: `invalid_input` with `data.reason` clients branch on.
fn reason_error(reason: &str, message: impl Into<String>, extra: Value) -> DaemonError {
    let mut data = json!({ "reason": reason });
    if let (Some(d), Some(e)) = (data.as_object_mut(), extra.as_object()) {
        d.extend(e.clone());
    }
    DaemonError::WithData {
        error: CmError::invalid_input(message.into()),
        data,
    }
}

/// `2026-11-01` or an RFC 3339 time; a bare date is the start of that day in UTC.
pub fn parse_when(s: &str) -> Result<OffsetDateTime, CmError> {
    if let Ok(t) = OffsetDateTime::parse(s, &Rfc3339) {
        return Ok(t);
    }
    let fmt = time::macros::format_description!("[year]-[month]-[day]");
    Date::parse(s, &fmt)
        .map(|d| d.with_time(Time::MIDNIGHT).assume_utc())
        .map_err(|_| {
            CmError::invalid_input(format!(
                "`{s}` is not a date: use 2026-11-01 or 2026-11-01T09:00:00Z"
            ))
        })
}

impl Inner {
    /// `get_ask_status`: the setting, the models and the index progress.
    pub(super) async fn get_ask_status(&self) -> Result<Value, DaemonError> {
        let settings = self.settings.all()?;
        let mut status = self
            .ask
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        status.enabled = ask_enabled(&settings);
        let ask = self.ai.ask.clone();
        let (model, installed) = blocking(move || {
            let list = ask.list().ok();
            Ok((list, ask.installed()))
        })
        .await?;
        status.model_installed = installed;
        Ok(json!({
            "setting": SETTING_ASK_LIBRARY,
            "status": status,
            "models": model.map(|l| serde_json::to_value(l).unwrap_or(Value::Null)),
        }))
    }

    /// `ask_library { question, capture_ids?, kinds?, since?, until?, limit? }`.
    /// The status once the index has followed the library, or after [`INDEX_WAIT`] at most. Asks the
    /// indexer to skip its quiet period when something is pending.
    async fn wait_for_index(&self) -> crate::ask_ops::AskStatus {
        let read = || {
            self.ask
                .status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        };
        let mut status = read();
        if status.pending || status.building {
            self.ask.wake.notify_one();
            let start = std::time::Instant::now();
            while (status.pending || status.building) && start.elapsed() < INDEX_WAIT {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                status = read();
            }
        }
        status
    }

    pub(super) async fn ask_library(
        &self,
        question: String,
        capture_ids: Vec<String>,
        kinds: Vec<String>,
        since: Option<String>,
        until: Option<String>,
        limit: Option<usize>,
    ) -> Result<Value, DaemonError> {
        let question = question.trim().to_owned();
        if question.is_empty() || question.chars().count() > MAX_QUESTION_CHARS {
            return Err(CmError::invalid_field(
                "question",
                format!("must be 1 to {MAX_QUESTION_CHARS} characters"),
            )
            .into());
        }
        let wanted: HashSet<CaptureKind> = kinds
            .iter()
            .map(|k| match k.as_str() {
                "audio" => Ok(CaptureKind::Audio),
                "video" | "recording" => Ok(CaptureKind::Recording),
                other => Err(CmError::invalid_field(
                    "kinds",
                    format!("`{other}` is not audio or video"),
                )),
            })
            .collect::<Result<_, _>>()?;
        let since = since.as_deref().map(parse_when).transpose()?;
        let until = until.as_deref().map(parse_when).transpose()?;

        if !ask_enabled(&self.settings.all()?) {
            return Err(reason_error(
                "ask_library_off",
                "Ask your recordings is off. Turn it on in Settings -> AI models.",
                json!({}),
            ));
        }
        let config = self.text_model_config()?;
        if config.provider == cm_ai::text_model::Provider::None {
            return Err(setup_error(TextModelError::no_text_model()));
        }
        self.check_text_model(&config)?;
        let embedder = self.ai.ask.embedder().map_err(|e| {
            reason_error(
                "no_embedding_model",
                format!("{e}"),
                json!({ "how": "download_ask_model" }),
            )
        })?;
        // A change just made (an edited transcript, a new recording) reaches the index within
        // moments: wait for it, up to a limit, so the answer never reads the old words.
        let status = self.wait_for_index().await;
        if status.building || status.pending {
            return Err(reason_error(
                "index_building",
                format!(
                    "Your recordings are still being indexed ({} of {}). Try again in a moment.",
                    status.indexed, status.total
                ),
                json!({ "indexed": status.indexed, "total": status.total }),
            ));
        }
        let model = self.text_model_client(&config)?;
        let ask_service = self.ai.ask.clone();
        let ask_status = self.ask.status.clone();
        let only: HashSet<String> = capture_ids.into_iter().collect();
        let k = limit.unwrap_or(retrieve::TOP_K).clamp(1, retrieve::TOP_K);
        let library = self.library.clone();
        let q = question.clone();
        let out = tokio::task::spawn_blocking(move || -> Result<Option<Value>, CmError> {
            // The captures the filters allow.
            let (rows, titles) = {
                let lib = lock_library(&library);
                let list = ListQuery {
                    created_from: since,
                    created_to: until,
                    ..ListQuery::default()
                };
                let recs: Vec<_> = lib
                    .list(&list)?
                    .into_iter()
                    .filter(|r| {
                        matches!(r.kind, CaptureKind::Recording | CaptureKind::Audio)
                            && (wanted.is_empty() || wanted.contains(&r.kind))
                            && (only.is_empty() || only.contains(&r.id))
                    })
                    .collect();
                let ids: Vec<String> = recs.iter().map(|r| r.id.clone()).collect();
                let titles: HashMap<String, String> =
                    recs.into_iter().map(|r| (r.id, r.title)).collect();
                (lib.ask_chunks(Some(&ids))?, titles)
            };
            // Asking about chosen recordings that have no text yet is a named problem, not an
            // empty "Not found": the person's next step is to transcribe.
            if !only.is_empty() && rows.is_empty() {
                return Ok(None);
            }
            // Embedding the question can take seconds: the library lock is not held.
            let qv = embedder
                .embed(std::slice::from_ref(&q))
                .map_err(|e| e.into_cm_error("ask-library"))?
                .into_iter()
                .next()
                .map(|v| vector::normalized(&v))
                .unwrap_or_default();
            let candidates = retrieve::rank(&q, &qv, &rows, k);
            // The search helper is done for this question: stop it so its memory is free when the
            // answer helper starts (the two together need about 6 GB). The indexer starts it
            // again when it next has work.
            if !ask_status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .building
            {
                ask_service.release_embedder();
            }
            let a = respond::answer(model.as_ref(), &q, &candidates, &titles)?;
            serde_json::to_value(a)
                .map(Some)
                .map_err(|e| CmError::internal(e.to_string()))
        })
        .await
        .map_err(|e| CmError::internal(format!("ask worker failed: {e}")))??;
        out.ok_or_else(|| {
            reason_error(
                "no_transcript",
                "The chosen recordings have no transcript to read yet. Transcribe them first.",
                json!({}),
            )
        })
    }
}
