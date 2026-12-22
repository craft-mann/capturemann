use super::*;

// ---- settings ------------------------------------------------------------------------------

/// Installed RAM in GB, when this OS can tell without extra dependencies.
pub fn system_ram_gb() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let out = cm_platform::process::command("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        let bytes: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
        Some(bytes / 1_000_000_000)
    }
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb: u64 = text
            .lines()
            .find_map(|l| l.strip_prefix("MemTotal:"))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?;
        Some(kb / 1_000_000)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// Whether the settings ask for an automatic transcription: the user's choice if there is one,
/// otherwise on only when the machine has [`AUTO_MIN_RAM_GB`] of RAM or more (AI-1).
pub fn auto_transcribe_enabled(settings: &Map<String, Value>, ram_gb: Option<u64>) -> bool {
    match settings
        .get(SETTING_AUTO_TRANSCRIBE)
        .and_then(Value::as_bool)
    {
        Some(choice) => choice,
        None => ram_gb.is_some_and(|g| g >= AUTO_MIN_RAM_GB),
    }
}

/// Whether the settings ask for the automatic speaker step: the user's choice, else on.
pub fn auto_speakers_enabled(settings: &Map<String, Value>) -> bool {
    settings
        .get(SETTING_AUTO_SPEAKERS)
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// The speaker count the automatic step asks for: the recording's own `people` answer, else the
/// preset's guess (`room` 2, `note` 1, anything else 3). 1 means: skip, one voice has nothing to
/// tell apart.
pub fn auto_speaker_count(people: Option<u32>, preset: Option<&str>) -> u32 {
    people
        .filter(|n| (1..=8).contains(n))
        .unwrap_or(match preset {
            Some("room") => 2,
            Some("note") => 1,
            _ => 3,
        })
}

// ---- the progress line of a long audio job (A1) ----------------------------------------------

/// What a long transcription or speaker job says about itself: its stage, the percent, the time
/// left and the memory the app holds, in the `message` of the job (so the CLI, MCP and the app all
/// get it from the job events) as `Stage (about 35 min left, 1.2 GB in use) 42%`. The time left is the rate since the first report of this attempt,
/// said only once 2 % of the audio has been done, and it is rounded: "about 35 min left".
pub(super) struct LongJobLine {
    started: std::time::Instant,
    first: Option<f32>,
    last_reported: f32,
    waiting: bool,
}

impl LongJobLine {
    pub(super) fn new() -> LongJobLine {
        LongJobLine {
            started: std::time::Instant::now(),
            first: None,
            last_reported: -1.0,
            waiting: false,
        }
    }

    /// The line to report for `stage` at `p`, or `None` when nothing worth saying changed (less
    /// than one percent and not a change between waiting and working).
    pub(super) fn line(&mut self, stage: &str, p: f32) -> Option<String> {
        let waiting = cm_ai::audio::heavy::is_waiting();
        if p < 1.0 && (p - self.last_reported) < 0.01 && waiting == self.waiting {
            return None;
        }
        self.waiting = waiting;
        self.last_reported = self.last_reported.max(p);
        let first = *self.first.get_or_insert(p);
        let mut extra: Vec<String> = Vec::new();
        let done = p - first;
        if waiting {
            extra.push("waiting for the other audio job to finish a step".to_owned());
        } else if done >= 0.02 && p < 1.0 {
            let secs = self.started.elapsed().as_secs_f64() / f64::from(done) * f64::from(1.0 - p);
            extra.push(format!("{} left", left_text(secs)));
        }
        if let Some(rss) = cm_platform::memory::current_rss_bytes() {
            extra.push(format!("{:.1} GB in use", rss as f64 / 1e9));
        }
        // "Stage (extras) NN%": the percent stays the last word, so a reader that takes the stage
        // from everything before it (the app does) still works.
        let pct = (p * 100.0) as u32;
        Some(if extra.is_empty() {
            format!("{stage} {pct}%")
        } else {
            format!("{stage} ({}) {pct}%", extra.join(", "))
        })
    }
}

/// "about 35 min", "about 2 h 10 min", "under a minute".
pub(super) fn left_text(secs: f64) -> String {
    let mins = (secs / 60.0).round() as u64;
    match mins {
        0 => "under a minute".to_owned(),
        1..=59 => format!("about {mins} min"),
        _ => format!("about {} h {:02} min", mins / 60, mins % 60),
    }
}

// ---- jobs ----------------------------------------------------------------------------------

pub(super) fn no_model_error() -> DaemonError {
    DaemonError::WithData {
        error: CmError::invalid_input(
            "No speech model is installed, so nothing can be transcribed. Open the AI page in \
             CaptureMann, or run `capturemann ai models`, to download or import one. Nothing is \
             downloaded automatically.",
        ),
        data: json!({
            "reason": "no_model",
            "hint": "capturemann ai models download small",
        }),
    }
}

pub(super) fn model_not_installed(model: &str, installed: &[String]) -> DaemonError {
    DaemonError::WithData {
        error: CmError::invalid_input(format!(
            "The speech model `{model}` is not installed. Installed: {}. Download it from the AI \
             page or with `capturemann ai models download {model}`.",
            if installed.is_empty() {
                "none".to_owned()
            } else {
                installed.join(", ")
            }
        )),
        data: json!({ "reason": "model_not_installed", "model": model }),
    }
}

/// Writes `bytes` to `dir/name` through a temporary file, so a reader never sees half of it.
pub(super) fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, CmError> {
    let target = dir.join(name);
    let tmp = dir.join(format!(".{name}.tmp"));
    let written = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, &target));
    if let Err(e) = written {
        // Never leave a half-written temp file behind (the target is untouched).
        let _ = std::fs::remove_file(&tmp);
        return Err(CmError::internal(format!(
            "cannot write `{}`: {e}",
            target.display()
        )));
    }
    Ok(target)
}

/// Sets a flag when the job is interrupted (cancel, hold or shutdown), for blocking code.
pub(super) fn interrupt_flag(ctx: &JobContext) -> (Arc<AtomicBool>, tokio::task::JoinHandle<()>) {
    let flag = Arc::new(AtomicBool::new(false));
    let watcher = {
        let mut token = ctx.cancel.clone();
        let flag = flag.clone();
        tokio::spawn(async move {
            token.interrupted().await;
            flag.store(true, Ordering::SeqCst);
        })
    };
    (flag, watcher)
}

/// The download of one model store: `(model, progress) -> installed`, see
/// [`ModelService::download`].
pub(super) type DownloadFn = Arc<
    dyn Fn(&str, &mut dyn FnMut(DownloadProgress) -> bool) -> Result<bool, CmError> + Send + Sync,
>;

/// Runs `model_download` jobs (speech models) and `text_model_download` jobs (the built-in text
/// models): the same handler, a different store. Events of a text model carry `"kind": "text"`.
pub(super) struct ModelDownloadHandler {
    pub(super) events: EventBus,
    pub(super) download: DownloadFn,
    /// What the events say the model is for: `None` for speech models, `Some("text")` for the
    /// built-in text models, `Some("ask")` for the search model of Ask your recordings.
    pub(super) kind: Option<&'static str>,
}

impl ModelDownloadHandler {
    fn tag(&self, mut v: Value) -> Value {
        if let Some(k) = self.kind {
            if let Some(o) = v.as_object_mut() {
                o.insert("kind".into(), json!(k));
            }
        }
        v
    }
}

#[async_trait]
impl JobHandler for ModelDownloadHandler {
    async fn run(&self, ctx: JobContext) -> Result<Value, CmError> {
        let model = ctx
            .job
            .inputs
            .get("model")
            .and_then(Value::as_str)
            .ok_or_else(|| CmError::invalid_field("model", "is required"))?
            .to_owned();
        let (flag, watcher) = interrupt_flag(&ctx);
        let (download, events, reporter, run_flag, id, kind) = (
            self.download.clone(),
            self.events.clone(),
            ctx.reporter.clone(),
            flag.clone(),
            model.clone(),
            self.kind,
        );
        let joined = tokio::task::spawn_blocking(move || {
            let mut last = -1.0_f64;
            download(&id, &mut |p: DownloadProgress| {
                let fraction = if p.bytes_total == 0 {
                    0.0
                } else {
                    (p.bytes_done as f64 / p.bytes_total as f64).clamp(0.0, 1.0)
                };
                if fraction >= 1.0 || fraction - last >= 0.01 {
                    last = fraction;
                    reporter.report(
                        fraction,
                        Some(format!(
                            "Downloading {} {}%",
                            p.model,
                            (fraction * 100.0) as u32
                        )),
                    );
                    let mut ev = json!({ "model": p.model, "bytes_done": p.bytes_done,
                                "bytes_total": p.bytes_total, "fraction": fraction });
                    if let Some(k) = kind {
                        ev["kind"] = json!(k);
                    }
                    events.publish(events::MODEL_DOWNLOAD_PROGRESS, ev);
                }
                !run_flag.load(Ordering::SeqCst)
            })
        })
        .await;
        watcher.abort();
        match joined {
            Ok(Ok(true)) => {
                self.events.publish(
                    events::MODEL_CHANGED,
                    self.tag(json!({ "model": model, "change": "downloaded" })),
                );
                Ok(json!({ "model": model }))
            }
            Ok(Ok(false)) => Err(CmError::internal("The download was interrupted")),
            Ok(Err(e)) => Err(e),
            Err(e) => Err(CmError::internal(format!("download worker failed: {e}"))),
        }
    }
}

/// Runs `transcribe` jobs.
pub(super) struct TranscribeHandler {
    pub(super) library: Arc<std::sync::Mutex<cm_library::Library>>,
    pub(super) events: EventBus,
    pub(super) service: Arc<dyn TranscribeService>,
    pub(super) captions: Arc<dyn CaptionService>,
    pub(super) settings: Arc<dyn crate::engines::SettingsStore>,
    /// The per-capture lock `rename_capture` takes: held while the result is written.
    pub(super) capture_locks: Arc<crate::daemon::LockMap>,
}

/// `ai.languages` as the `language` of a run: codes joined by commas (`vi,en`), or `None` when it
/// is unset, empty or unusable (the codes are checked when the run starts).
/// Setting `ai.background_priority`: long AI jobs run at a lower priority (default on; `false`
/// turns it off, anything else leaves it on).
pub(super) const SETTING_BACKGROUND_PRIORITY: &str = "ai.background_priority";

pub(super) fn background_priority(settings: Option<&serde_json::Map<String, Value>>) -> bool {
    settings
        .and_then(|m| m.get(SETTING_BACKGROUND_PRIORITY))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

pub(super) fn languages_setting(
    settings: Option<&serde_json::Map<String, Value>>,
) -> Option<String> {
    let v = settings?.get(super::SETTING_LANGUAGES)?;
    let text = match v {
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(","),
        Value::String(s) => s.trim().to_owned(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

#[async_trait]
impl JobHandler for TranscribeHandler {
    async fn run(&self, ctx: JobContext) -> Result<Value, CmError> {
        let inputs = &ctx.job.inputs;
        let capture_id = inputs
            .get("capture_id")
            .and_then(Value::as_str)
            .ok_or_else(|| CmError::invalid_field("capture_id", "is required"))?
            .to_owned();
        let model = inputs
            .get("model")
            .and_then(Value::as_str)
            .ok_or_else(|| CmError::invalid_field("model", "is required"))?
            .to_owned();
        // No language asked for: the languages the user says they speak, else Whisper decides.
        let language = inputs
            .get("language")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| languages_setting(self.settings.all().ok().as_ref()));
        let original_audio = inputs
            .get("original_audio")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let dir = {
            let (library, id) = (self.library.clone(), capture_id.clone());
            blocking(move || {
                let lib = lock_library(&library);
                let r = lib.get(&id)?;
                let dir = lib.bundle_path(&r);
                if !dir.is_dir() {
                    return Err(CmError::not_found(format!(
                        "The recording folder `{}` was moved or deleted",
                        dir.display()
                    )));
                }
                Ok(dir)
            })
            .await
            .map_err(|e| match e {
                DaemonError::Cm(c) => c,
                other => CmError::internal(other.to_string()),
            })?
        };
        let (flag, watcher) = interrupt_flag(&ctx);
        // The glossary as it is when the run starts (AI-6a); a damaged setting is ignored.
        let glossary = cm_ai::glossary::from_value(
            self.settings
                .all()
                .ok()
                .as_ref()
                .and_then(|m| m.get(cm_ai::glossary::SETTING_GLOSSARY)),
        );
        let ignore_phrases = cm_ai::guard::phrases_from_value(
            self.settings
                .all()
                .ok()
                .as_ref()
                .and_then(|m| m.get(cm_ai::guard::SETTING_IGNORE_PHRASES)),
        );
        let req = TranscribeRequest {
            capture_id: capture_id.clone(),
            bundle_dir: dir.clone(),
            language,
            model: model.clone(),
            glossary: glossary.clone(),
            // Held (a recording started) or interrupted: go on from the last finished piece.
            resume: ctx.job.checkpoint.clone(),
            original_audio,
            pipeline: self.settings.all().ok().as_ref().map_or_else(
                Default::default,
                cm_ai::pipeline::PipelineSettings::from_settings,
            ),
            background: background_priority(self.settings.all().ok().as_ref()),
        };
        let (service, reporter, run_flag) = (self.service.clone(), ctx.reporter.clone(), flag);
        let saver = reporter.clone();
        // AI-1.AC6: the first part of a long transcription is readable while the rest runs. A
        // resumed job shows what its checkpoint already holds.
        let partial = (
            self.library.clone(),
            self.events.clone(),
            capture_id.clone(),
            dir.clone(),
            glossary.clone(),
        );
        if let Some(c) = &ctx.job.checkpoint {
            let (l, e, id, d, g) = partial.clone();
            let c = c.clone();
            let _ = blocking(move || {
                super::transcripts::refresh_partial(&l, &e, &id, &d, &c, &g);
                Ok(())
            })
            .await;
        }
        let joined = tokio::task::spawn_blocking(move || {
            let _low = cm_platform::priority::lower_current_thread(req.background);
            let mut line = LongJobLine::new();
            service.transcribe_resumable(
                &req,
                // A failed save only costs the resume, never the run.
                &mut |checkpoint| {
                    let _ = saver.save_checkpoint(&checkpoint);
                    let (l, e, id, d, g) = &partial;
                    super::transcripts::refresh_partial(l, e, id, d, &checkpoint, g);
                },
                &mut |p| {
                    // After the first reading of a piece the job re-reads suspect stretches; the
                    // bar moves through that too (see `cm_ai::pieces::Phase`).
                    let what = match cm_ai::pieces::progress_phase() {
                        cm_ai::pieces::Phase::Reading => "Transcribing",
                        cm_ai::pieces::Phase::Checking => "Checking the transcript",
                    };
                    if let Some(text) = line.line(what, p) {
                        reporter.report(f64::from(p), Some(text));
                    }
                    !run_flag.load(Ordering::SeqCst)
                },
            )
        })
        .await;
        watcher.abort();
        let mut transcript = match joined {
            Ok(Ok(Some(t))) => t,
            Ok(Ok(None)) => {
                // Cancelled: the first part goes. Held or shut down: it stays, the job goes on
                // from its checkpoint.
                if ctx.cancel.is_cancelled() {
                    self.remove_partial(&capture_id, &dir).await;
                }
                return Err(CmError::internal("The transcription was interrupted"));
            }
            Ok(Err(e)) => {
                // A failure that will not be retried leaves nothing behind.
                if !e.is_retryable() {
                    self.remove_partial(&capture_id, &dir).await;
                }
                return Err(e);
            }
            Err(e) => {
                return Err(CmError::internal(format!(
                    "transcription worker failed: {e}"
                )))
            }
        };
        // What Whisper tends to get wrong for this user, spelled their way (AI-6a). The words are
        // replaced before anything is stored, so captions, TXT and the suggestions all see them.
        // The user's ignore list (AI-1.AC13) goes first, on the text as heard; the lines it and the
        // shape check dropped stay in the transcript as time ranges (AI-1.AC12).
        let (words, ignored) =
            cm_ai::guard::drop_ignored(std::mem::take(&mut transcript.words), &ignore_phrases);
        transcript.dropped.extend(ignored);
        let count = |r: cm_ai::guard::DropReason| {
            transcript.dropped.iter().filter(|d| d.reason == r).count()
        };
        let (lines_dropped, lines_ignored) = (
            count(cm_ai::guard::DropReason::Unsupported)
                + count(cm_ai::guard::DropReason::Doubtful),
            count(cm_ai::guard::DropReason::Ignored),
        );
        let (words, glossary_replaced) = cm_ai::glossary::apply(words, &glossary);
        transcript.words = words;
        let bytes = serde_json::to_vec_pretty(&transcript)
            .map_err(|e| CmError::internal(format!("transcript: {e}")))?;
        let by = inputs
            .get("by")
            .and_then(Value::as_str)
            .and_then(|b| b.parse::<Actor>().ok())
            .unwrap_or(Actor::User);
        // The folder is asked for again here: the title may have been edited (the folder renamed) while the
        // model ran. The capture lock keeps a rename from moving it during the write.
        let _serial = self.capture_locks.lock(&capture_id).await;
        let (library, cid) = (self.library.clone(), capture_id.clone());
        let (captions, new_transcript) = (self.captions.clone(), transcript.clone());
        // The new transcript replaces the old one in one rename, only now that the run finished:
        // a failed or cancelled run never reached this point, so the previous transcript is intact.
        // Caption lines the user edited belong to the old transcript. They are kept where the same
        // words were heard again (`cm_ai::reapply`, AI-6a) and dropped otherwise; either way the
        // caption change is ONE undoable revision (`undo` brings the old lines back).
        let (path, replaced, revision, shown, reapplied, dropped) = blocking(move || {
            let write_dir = super::current_bundle_dir(&library, &cid)?;
            let old_transcript: Option<Transcript> =
                std::fs::read_to_string(write_dir.join(TRANSCRIPT_FILE))
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok());
            let replaced = write_dir.join(TRANSCRIPT_FILE).is_file();
            let manifest = cm_library::read_manifest(&write_dir)?;
            let stored = cm_library::rec_edit::captions_of(&manifest).cloned();
            // Work out what survives before the old transcript is overwritten.
            let kept = stored.as_ref().map(|v| {
                let stored_lines: Vec<CaptionLine> =
                    serde_json::from_value(v.clone()).unwrap_or_default();
                let old_auto = old_transcript.as_ref().and_then(|t| captions.lines(t).ok());
                let new_auto = captions.lines(&new_transcript).ok();
                match (old_auto, new_auto) {
                    (Some(old), Some(new)) => {
                        let r = cm_ai::reapply::reapply_edits(&old, &stored_lines, &new);
                        if r.reapplied > 0 {
                            (json!(r.lines), r.reapplied, r.dropped)
                        } else {
                            (json!([]), 0, r.dropped)
                        }
                    }
                    // No way to compare: nothing can be kept.
                    _ => (json!([]), 0, stored_lines.len()),
                }
            });
            let p = write_atomic(&write_dir, TRANSCRIPT_FILE, &bytes)?;
            // The whole is there: the first part is not needed any more.
            cm_ai::recording::remove_partial(&write_dir);
            // The pieces read while the recording ran are in the transcript now.
            cm_ai::recording::live::remove_live_state(&write_dir);
            let mut lib = lock_library(&library);
            let (revision, reapplied, dropped) = match kept {
                Some((lines, reapplied, dropped)) => {
                    let out = cm_library::rec_edit::apply_captions(
                        &write_dir,
                        lines,
                        by,
                        time::OffsetDateTime::now_utc(),
                    )?;
                    (Some(out.revision), reapplied, dropped)
                }
                None => (None, 0, 0),
            };
            // The recording's FIRST transcript switches the preview captions on (export stays off),
            // unless the user already decided: see `default_captions_on_first_transcript`. Not a
            // revision, so there is no extra undo step.
            let shown = if replaced {
                false
            } else {
                cm_library::rec_edit::default_captions_on_first_transcript(&write_dir)?
            };
            // A speaker run that finished first already knows where speech is: sounds it heard
            // become `[unclear]`.
            super::transcripts::upgrade_sounds(&write_dir);
            // The bundle changed: refresh the index row.
            lib.index_dir(&write_dir)?;
            Ok((p, replaced, revision, shown, reapplied, dropped))
        })
        .await
        .map_err(|e| match e {
            DaemonError::Cm(c) => c,
            other => CmError::internal(other.to_string()),
        })?;
        if let Some(rev) = &revision {
            self.events.publish(
                events::CAPTURE_REVISED,
                json!({ "capture_id": capture_id, "revision": rev.rev,
                        "action": rev.action, "by": rev.by }),
            );
        }
        self.events.publish(
            events::TRANSCRIPT_READY,
            json!({ "capture_id": capture_id, "model": transcript.model,
                    "language": transcript.language, "words": transcript.words.len(),
                    "replaced": replaced, "captions_cleared": revision.is_some(),
                    "captions_shown": shown, "reapplied": reapplied, "dropped": dropped,
                    "glossary_replaced": glossary_replaced,
                    "lines_dropped": lines_dropped, "lines_ignored": lines_ignored }),
        );
        Ok(json!({ "capture_id": capture_id, "model": transcript.model,
                   "language": transcript.language, "words": transcript.words.len(),
                   "path": path, "replaced": replaced,
                   "captions_cleared": revision.is_some(),
                   "captions_shown": shown, "reapplied": reapplied, "dropped": dropped,
                   "glossary_replaced": glossary_replaced,
                   "lines_dropped": lines_dropped, "lines_ignored": lines_ignored }))
    }
}

impl TranscribeHandler {
    /// Deletes the capture's partial transcript (cancel, or a failure for good).
    async fn remove_partial(&self, capture_id: &str, fallback: &Path) {
        let (library, id, fallback) = (
            self.library.clone(),
            capture_id.to_owned(),
            fallback.to_path_buf(),
        );
        let _ = blocking(move || {
            let dir = super::current_bundle_dir(&library, &id).unwrap_or(fallback);
            cm_ai::recording::remove_partial(&dir);
            Ok(())
        })
        .await;
    }
}

/// The recording's mic or system track is what a transcript is made from.
pub(super) fn has_speech_track(manifest: &cm_library::manifest::RecManifest) -> bool {
    ["mic", "system"].iter().any(|k| {
        manifest
            .tracks
            .get(*k)
            .is_some_and(|t| t.get("missing") != Some(&json!(true)))
    })
}

/// Enqueues a transcription unless an equal one is queued, running or paused (then that job is
/// returned, `true` = reused).
pub(super) fn enqueue_transcribe(
    queue: &JobQueue,
    capture_id: &str,
    model: &str,
    language: Option<&str>,
    by: &str,
    auto: bool,
    original_audio: bool,
) -> Result<(Job, bool), CmError> {
    static ENQUEUE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one_at_a_time = ENQUEUE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let active = queue.list(&JobFilter {
        job_type: Some(JOB_TRANSCRIBE.to_owned()),
        states: Some(vec![JobState::Queued, JobState::Running, JobState::Paused]),
        limit: Some(200),
    })?;
    if let Some(j) = active.into_iter().find(|j| {
        j.inputs.get("capture_id").and_then(Value::as_str) == Some(capture_id)
            && j.inputs.get("model").and_then(Value::as_str) == Some(model)
            && j.inputs.get("language").and_then(Value::as_str) == language
            // The same run is reused, not one on the other audio (a missing key is "no").
            && j.inputs
                .get("original_audio")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                == original_audio
    }) {
        return Ok((j, true));
    }
    let job = queue.enqueue(NewJob::new(
        JOB_TRANSCRIBE,
        json!({ "capture_id": capture_id, "model": model, "language": language,
                "by": by, "auto": auto, "original_audio": original_audio }),
    ))?;
    Ok((job, false))
}

#[cfg(test)]
mod long_line_tests {
    use super::*;

    #[test]
    fn the_time_left_is_rounded_and_worded() {
        assert_eq!(left_text(20.0), "under a minute");
        assert_eq!(left_text(35.0 * 60.0), "about 35 min");
        assert_eq!(left_text(130.0 * 60.0), "about 2 h 10 min");
    }

    /// The percent stays the last word, the stage the first, and a change under 1 % says nothing.
    #[test]
    fn the_line_keeps_stage_first_and_percent_last() {
        let mut l = LongJobLine::new();
        let first = l.line("Transcribing", 0.10).unwrap();
        assert!(first.starts_with("Transcribing"), "{first}");
        assert!(first.ends_with(" 10%"), "{first}");
        assert!(l.line("Transcribing", 0.103).is_none());
        let later = l.line("Transcribing", 0.5).unwrap();
        assert!(later.ends_with(" 50%"), "{later}");
        assert!(l.line("Transcribing", 1.0).unwrap().ends_with(" 100%"));
    }
}
