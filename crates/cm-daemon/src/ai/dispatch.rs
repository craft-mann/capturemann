use super::*;

// ---- the daemon side -----------------------------------------------------------------------

impl Daemon {
    /// Registers the executors of the `model_download` and `transcribe` job types with the
    /// engines of [`crate::DaemonBuilder::ai`]. Call it next to
    /// [`Daemon::register_export_handler`], before [`Daemon::start_jobs`], in every process that
    /// owns a daemon. Errors with `not_implemented` without a job queue.
    pub fn register_ai_handlers(&self) -> Result<(), DaemonError> {
        let inner = &self.inner;
        let speech = inner.ai.models.clone();
        self.register_job_handler(
            JOB_MODEL_DOWNLOAD,
            Arc::new(ModelDownloadHandler {
                events: inner.events.clone(),
                download: Arc::new(move |m, p| speech.download(m, p)),
                kind: None,
            }),
        )?;
        let text_models = inner.ai.text_models.clone();
        self.register_job_handler(
            JOB_TEXT_MODEL_DOWNLOAD,
            Arc::new(ModelDownloadHandler {
                events: inner.events.clone(),
                download: Arc::new(move |m, p| text_models.download(m, p)),
                kind: Some("text"),
            }),
        )?;
        let ask = inner.ai.ask.clone();
        self.register_job_handler(
            JOB_ASK_MODEL_DOWNLOAD,
            Arc::new(ModelDownloadHandler {
                events: inner.events.clone(),
                download: Arc::new(move |m, p| ask.download(m, p)),
                kind: Some("ask"),
            }),
        )?;
        let live = inner.ai.live_models.clone();
        self.register_job_handler(
            JOB_LIVE_MODEL_DOWNLOAD,
            Arc::new(ModelDownloadHandler {
                events: inner.events.clone(),
                download: Arc::new(move |m, p| {
                    Ok(matches!(
                        live.download(m, p)?,
                        cm_ai::model::DownloadOutcome::Done(_)
                    ))
                }),
                kind: Some("live"),
            }),
        )?;
        self.register_job_handler(
            JOB_TRANSCRIBE,
            Arc::new(TranscribeHandler {
                library: inner.library.clone(),
                events: inner.events.clone(),
                service: inner.ai.transcribe.clone(),
                captions: inner.ai.captions.clone(),
                settings: inner.settings.clone(),
                capture_locks: inner.capture_locks.clone(),
            }),
        )?;
        self.register_job_handler(
            JOB_TRANSLATE,
            Arc::new(TranslateHandler {
                library: inner.library.clone(),
                events: inner.events.clone(),
                service: inner.ai.translate.clone(),
                captions: inner.ai.captions.clone(),
                settings: inner.settings.clone(),
                inner: Arc::downgrade(&self.inner),
            }),
        )?;
        self.register_job_handler(
            JOB_DIARIZE,
            Arc::new(speakers::DiarizeHandler {
                library: inner.library.clone(),
                events: inner.events.clone(),
                service: inner.ai.speakers.clone(),
                settings: inner.settings.clone(),
                capture_locks: inner.capture_locks.clone(),
            }),
        )?;
        self.register_job_handler(
            JOB_NORMALIZE,
            Arc::new(normalize::NormalizeHandler {
                inner: Arc::downgrade(&self.inner),
            }),
        )?;
        self.register_job_handler(
            JOB_REPORT,
            Arc::new(reports::ReportHandler {
                inner: Arc::downgrade(&self.inner),
            }),
        )
    }

    /// Starts the automatic transcription after a recording (setting `ai.auto_transcribe`).
    /// When a recording stops normally the daemon enqueues a `transcribe` job, but only if the
    /// setting is on (default: on with 16 GB of RAM or more), a speech model is installed, a
    /// transcriber is registered and the recording has a microphone or system-audio track.
    /// Without an installed model nothing happens, silently: the app shows its gentle notice
    /// instead, and nothing is downloaded. Needs a tokio runtime; the task ends with the daemon.
    pub fn start_ai_auto_transcribe(&self) -> tokio::task::JoinHandle<()> {
        let mut rx = self.subscribe();
        let weak = Arc::downgrade(&self.inner);
        // Beside it: an audio recording is followed while it runs (M2h, see `live.rs`), and the
        // pieces it finished are left for the job at Stop.
        let mut live_rx = self.subscribe();
        let live_weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            while let Ok(ev) = live_rx.recv().await {
                let recording_id = ev.data.get("recording_id").and_then(Value::as_str);
                // The live transcript goes by the recording id, which every recording event
                // carries, also one that ends with no capture.
                if let Some(id) = recording_id {
                    if ev.name == events::RECORDING_STOPPED
                        || ev.name == events::RECORDING_DISCARDED
                    {
                        super::live_text::end(id);
                    }
                }
                let Some(capture_id) = ev.data.get("capture_id").and_then(Value::as_str) else {
                    continue;
                };
                let Some(inner) = live_weak.upgrade() else {
                    break;
                };
                let capture_id = capture_id.to_owned();
                if ev.name == events::RECORDING_STARTED
                    && ev.data.get("mode").and_then(Value::as_str) == Some("audio")
                {
                    if let Some(id) = recording_id {
                        let _ = inner.live_text_begin(id, &capture_id).await;
                    }
                    let _ = inner.live_begin(&capture_id).await;
                } else if ev.name == events::RECORDING_DISCARDED {
                    inner.live_discard(&capture_id).await;
                }
            }
        });
        tokio::spawn(async move {
            while let Ok(ev) = rx.recv().await {
                if ev.name != events::RECORDING_STOPPED {
                    continue;
                }
                let Some(capture_id) = ev.data.get("capture_id").and_then(Value::as_str) else {
                    continue;
                };
                let Some(inner) = weak.upgrade() else { break };
                let capture_id = capture_id.to_owned();
                // The live run ends first: the job must not read its state while it is written.
                super::live::finish(&capture_id).await;
                let _ = inner
                    .auto_transcribe(&capture_id, ev.data.get("tracks"))
                    .await;
            }
        })
    }

    /// Starts the automatic speaker step (setting `ai.auto_speakers`, on by default, AI-8). It
    /// queues the same `diarize` job the action does, as the user, with the count from the
    /// recording's own `people` answer or its preset. The speaker run needs no transcript (it
    /// reads the audio, and words are matched to it by time when they are read), so an automatic
    /// transcription (`transcript.started`) starts it at once and the two run side by side
    /// (PERF-1); otherwise it starts on `transcript.ready` (manual or automatic). It does
    /// nothing, silently, when the setting is off, no speaker model is usable, the recording is
    /// still being recorded, has no microphone or system track, was already diarized (an
    /// existing result, edited or not, is never overwritten) or the count is one person (a voice
    /// note). One transcript starts at most one run: a run started early is not started again
    /// when the same transcript becomes ready. Needs a tokio runtime.
    pub fn start_ai_auto_speakers(&self) -> tokio::task::JoinHandle<()> {
        let mut rx = self.subscribe();
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut tried: std::collections::HashMap<String, String> = Default::default();
            // Recordings whose speaker run was queued by `transcript.started`; their next
            // `transcript.ready` has nothing left to start.
            let mut early: std::collections::HashSet<String> = Default::default();
            while let Ok(ev) = rx.recv().await {
                let started = ev.name == events::TRANSCRIPT_STARTED;
                if !started && ev.name != events::TRANSCRIPT_READY {
                    continue;
                }
                let Some(capture_id) = ev.data.get("capture_id").and_then(Value::as_str) else {
                    continue;
                };
                let Some(inner) = weak.upgrade() else { break };
                let capture_id = capture_id.to_owned();
                if !started && early.remove(&capture_id) {
                    continue;
                }
                if let Ok(true) = inner.auto_diarize(&capture_id, &mut tried).await {
                    if started {
                        early.insert(capture_id);
                    }
                }
            }
        })
    }
}

impl Inner {
    /// The installed models, from the service, off the async threads.
    pub(super) async fn model_list(&self) -> Result<ModelList, DaemonError> {
        let svc = self.ai.models.clone();
        blocking(move || svc.list()).await
    }

    /// The model a transcription uses: the one asked for, else the active one, else the only
    /// or first installed one. `no_model` when nothing is installed.
    pub(super) fn pick_model(
        list: &ModelList,
        wanted: Option<&str>,
    ) -> Result<String, DaemonError> {
        let installed: Vec<&ModelInfo> = list
            .models
            .iter()
            .filter(|m| m.installed && m.kind == cm_ai::model::ModelKind::Speech)
            .collect();
        let ids = || installed.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        if let Some(w) = wanted {
            return if installed.iter().any(|m| m.id == w) {
                Ok(w.to_owned())
            } else if installed.is_empty() {
                Err(no_model_error())
            } else {
                Err(model_not_installed(w, &ids()))
            };
        }
        installed
            .iter()
            .find(|m| m.active)
            .or_else(|| installed.first())
            .map(|m| m.id.clone())
            .ok_or_else(no_model_error)
    }

    /// The dialog text and details of a Confirm-tier AI action, from the live model list, so the
    /// dialog says exactly what will happen (AGT-2). Refuses a request that cannot run now.
    pub(crate) async fn plan_ai(
        &self,
        p: &AiParams,
    ) -> Result<(String, Value, Value), DaemonError> {
        if matches!(
            p.op,
            AiOp::DownloadTextModel { .. } | AiOp::RemoveTextModel { .. }
        ) {
            return self.plan_text_model(p).await;
        }
        if matches!(p.op, AiOp::DownloadAskModel | AiOp::RemoveAskModel) {
            return self.plan_ask_model(p).await;
        }
        if matches!(
            p.op,
            AiOp::DownloadLiveModel { .. } | AiOp::RemoveLiveModel { .. }
        ) {
            return self.plan_live_model(p).await;
        }
        let list = self.model_list().await?;
        let (model, download) = match &p.op {
            AiOp::DownloadModel { model } => (model, true),
            AiOp::RemoveModel { model } => (model, false),
            _ => return Ok((summary(p), p.to_json(), confirm_params(p))),
        };
        let info = list.models.iter().find(|m| &m.id == model).ok_or_else(|| {
            CmError::invalid_field(
                "model",
                format!(
                    "unknown model `{model}`; use one of: {}",
                    list.models
                        .iter()
                        .map(|m| m.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        })?;
        if download && info.installed {
            return Err(
                CmError::invalid_field("model", format!("`{model}` is already installed")).into(),
            );
        }
        if !download && !info.installed {
            return Err(CmError::not_found(format!("`{model}` is not installed")).into());
        }
        if download && info.import_only {
            return Err(import_only_error(&info.id).into());
        }
        let kind = if info.kind == cm_ai::model::ModelKind::Speaker {
            "speaker"
        } else {
            "speech"
        };
        let mut details = Map::new();
        details.insert("model".into(), json!(info.id));
        details.insert("name".into(), json!(info.label));
        details.insert("size_mb".into(), json!(info.size_mb));
        if !info.license.is_empty() {
            details.insert("license".into(), json!(info.license));
        }
        if download {
            details.insert("destination".into(), json!(list.dir));
            details.insert(
                "network".into(),
                json!("Downloads the model from the internet"),
            );
            let params = json!({ "model": info.id, "name": info.label, "size_mb": info.size_mb,
                                 "destination": list.dir });
            Ok((
                format!(
                    "Download the {kind} model \"{}\" (about {} MB) from the internet",
                    info.label, info.size_mb
                ),
                Value::Object(details),
                params,
            ))
        } else {
            if let Some(path) = &info.path {
                details.insert("file".into(), json!(path));
            }
            let params = json!({ "model": info.id, "name": info.label, "size_mb": info.size_mb,
                                 "file": info.path });
            Ok((
                format!(
                    "Delete the {kind} model \"{}\" ({} MB) from this computer",
                    info.label, info.size_mb
                ),
                Value::Object(details),
                params,
            ))
        }
    }

    /// Runs one AI action.
    pub(crate) async fn ai_op(&self, actor: &Actor, p: AiParams) -> Result<Value, DaemonError> {
        match p.op {
            AiOp::GetLiveTranscript {
                recording_id,
                since,
            } => Ok(super::live_text::answer(&recording_id, since)),
            AiOp::StopLiveTranscript { recording_id } => {
                Ok(super::live_text::wait_until_stop(&recording_id))
            }
            AiOp::ListModels => Ok(serde_json::to_value(self.model_list().await?)
                .map_err(|e| DaemonError::Internal(e.to_string()))?),
            AiOp::DownloadModel { model } => self.download_model(actor, model).await,
            AiOp::ImportModel { model, path } => {
                let svc = self.ai.models.clone();
                let id = model.clone();
                let file = PathBuf::from(&path);
                blocking(move || {
                    if !file.is_file() {
                        return Err(CmError::invalid_field(
                            "path",
                            format!("`{}` is not a file", file.display()),
                        ));
                    }
                    svc.import(&id, &file)
                })
                .await?;
                self.events.publish(
                    events::MODEL_CHANGED,
                    json!({ "model": model, "change": "imported" }),
                );
                Ok(json!({ "model": model, "installed": true }))
            }
            AiOp::SelectModel { model } => {
                let svc = self.ai.models.clone();
                let id = model.clone();
                blocking(move || {
                    let installed = svc.list()?.models.iter().any(|m| m.id == id && m.installed);
                    if !installed {
                        return Err(CmError::invalid_field(
                            "model",
                            format!("`{id}` is not installed; download or import it first"),
                        ));
                    }
                    svc.select(&id)
                })
                .await?;
                self.events.publish(
                    events::MODEL_CHANGED,
                    json!({ "model": model, "change": "selected" }),
                );
                Ok(json!({ "active": model }))
            }
            AiOp::RemoveModel { model } => self.remove_model(model).await,
            AiOp::ListTextModels => Ok(serde_json::to_value(self.text_model_list().await?)
                .map_err(|e| DaemonError::Internal(e.to_string()))?),
            AiOp::DownloadTextModel { model } => self.download_text_model(actor, model).await,
            AiOp::SelectTextModel { model } => self.select_text_model(model).await,
            AiOp::RemoveTextModel { model } => self.remove_text_model(model).await,
            AiOp::DownloadAskModel => self.download_ask_model(actor).await,
            AiOp::RemoveAskModel => self.remove_ask_model().await,
            AiOp::ListLiveModels => Ok(serde_json::to_value(self.live_model_list().await?)
                .map_err(|e| DaemonError::Internal(e.to_string()))?),
            AiOp::DownloadLiveModel { model } => {
                self.download_live_model(actor, model.as_str()).await
            }
            AiOp::RemoveLiveModel { model } => self.remove_live_model(model.as_str()).await,
            AiOp::Transcribe {
                capture_id,
                language,
                model,
                original_audio,
            } => {
                self.transcribe(actor, capture_id, language, model, original_audio)
                    .await
            }
            AiOp::GetTranscript { capture_id } => self.get_transcript(&capture_id).await,
            AiOp::GetCaptions {
                capture_id,
                language,
            } => self.get_captions_in(&capture_id, language.as_deref()).await,
            AiOp::SetCaptions {
                capture_id,
                lines,
                language: None,
            } => self.set_captions(actor, capture_id, lines).await,
            AiOp::SetCaptions {
                capture_id,
                lines,
                language: Some(language),
            } => {
                self.set_translation_lines(actor, capture_id, language, lines)
                    .await
            }
            AiOp::ReplaceInCaptions {
                capture_id,
                replacements,
                language: None,
            } => {
                self.replace_in_captions(actor, capture_id, replacements)
                    .await
            }
            AiOp::ReplaceInCaptions {
                capture_id,
                replacements,
                language: Some(language),
            } => {
                self.replace_in_translation(actor, capture_id, language, replacements)
                    .await
            }
            AiOp::FixTranscriptWords {
                capture_id,
                word,
                replacement,
                at,
                language,
            } => {
                let spec = transcript_fix::FixSpec {
                    find: word,
                    with: replacement,
                    match_case: false,
                    whole_word: true,
                    which: at.map_or(transcript_fix::Which::All, transcript_fix::Which::At),
                    tool: "fix_transcript_words",
                };
                self.edit_transcript_words(actor, capture_id, language, spec)
                    .await
            }
            AiOp::CutTranscriptWords {
                capture_id,
                from,
                to,
            } => self.cut_transcript_words(actor, capture_id, from, to).await,
            AiOp::ReplaceInTranscript {
                capture_id,
                find,
                replace,
                match_case,
                whole_word,
                occurrence,
                language,
            } => {
                let spec = transcript_fix::FixSpec {
                    find,
                    with: replace,
                    match_case,
                    whole_word,
                    which: occurrence
                        .map_or(transcript_fix::Which::All, transcript_fix::Which::Nth),
                    tool: "replace_in_transcript",
                };
                self.edit_transcript_words(actor, capture_id, language, spec)
                    .await
            }
            AiOp::SuggestTitle {
                capture_id,
                language,
            } => self.suggest_title(capture_id, language).await,
            AiOp::AskLibrary {
                question,
                capture_ids,
                kinds,
                since,
                until,
                limit,
            } => {
                self.ask_library(question, capture_ids, kinds, since, until, limit)
                    .await
            }
            AiOp::GetAskStatus => self.get_ask_status().await,
            AiOp::ExportCaptions {
                capture_id,
                format,
                language,
                speaker_names,
            } => {
                self.export_captions_in(&capture_id, format, language.as_deref(), speaker_names)
                    .await
            }
            AiOp::TranslateCaptions {
                capture_id,
                target_language,
                engine,
            } => {
                self.translate_captions(actor, capture_id, target_language, engine)
                    .await
            }
            AiOp::Diarize {
                capture_id,
                hints,
                headset,
            } => self.diarize(actor, capture_id, hints, headset).await,
            AiOp::SetSpeakers { capture_id, edit } => {
                self.set_speakers(actor, capture_id, edit).await
            }
            AiOp::NormalizeTranscript {
                capture_id,
                language,
            } => self.normalize_transcript(actor, capture_id, language).await,
            AiOp::GetNormalizedTranscript { capture_id } => {
                self.get_normalized_transcript(capture_id).await
            }
            AiOp::ListReportTemplates => Ok(reports::list_templates()),
            AiOp::GenerateReport {
                capture_id,
                template,
                language,
                context,
                report_id,
            } => {
                self.generate_report(actor, capture_id, template, language, context, report_id)
                    .await
            }
            AiOp::GetReport {
                capture_id,
                report_id,
            } => self.get_report(capture_id, report_id).await,
            AiOp::ExportReport {
                capture_id,
                report_id,
                format,
                out_dir,
                include_times,
            } => {
                self.export_report(capture_id, report_id, format, out_dir, include_times)
                    .await
            }
            AiOp::DeleteReport {
                capture_id,
                report_id,
            } => self.delete_report(actor, capture_id, report_id).await,
            AiOp::EditReport {
                capture_id,
                report_id,
                markdown,
            } => {
                self.edit_report(actor, capture_id, report_id, markdown)
                    .await
            }
            AiOp::CheckReportItem {
                capture_id,
                report_id,
                section,
                index,
                checked,
            } => {
                self.check_report_item(actor, capture_id, report_id, section, index, checked)
                    .await
            }
            AiOp::SuggestZooms { capture_id } => self.suggest(&capture_id, true).await,
            AiOp::SuggestCuts { capture_id } => self.suggest(&capture_id, false).await,
        }
    }
}

/// `download_model` for a file that is only imported (a speaker model whose archive the app does
/// not unpack): `invalid_input` that names `import_model`.
pub(crate) fn import_only_error(model: &str) -> CmError {
    CmError::invalid_field(
        "model",
        format!(
            "`{model}` cannot be downloaded in this version: import the file with `import_model` \
             (list_models says where it comes from)"
        ),
    )
}
