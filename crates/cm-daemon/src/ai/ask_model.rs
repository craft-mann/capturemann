//! The search model of Ask your recordings (ASK-1): `download_ask_model` and `remove_ask_model`.
//! The same flow as the text models ([`super::text_models`]) on the embedding store; one model,
//! so neither action takes a parameter. Both are Confirm: a download is network traffic and a
//! removal deletes a file.

use super::*;

impl Inner {
    async fn ask_model_info(
        &self,
    ) -> Result<(TextModelList, cm_ai::text_model::store::TextModelInfo), DaemonError> {
        let svc = self.ai.ask.clone();
        let list = blocking(move || svc.list()).await?;
        let info = list
            .models
            .first()
            .cloned()
            .ok_or_else(|| CmError::not_found("this build has no search model"))?;
        Ok((list, info))
    }

    /// The dialog text and details of the two actions, from the live list.
    pub(super) async fn plan_ask_model(
        &self,
        p: &AiParams,
    ) -> Result<(String, Value, Value), DaemonError> {
        let (list, info) = self.ask_model_info().await?;
        let download = matches!(p.op, AiOp::DownloadAskModel);
        let i = &info.info;
        if download && i.installed {
            return Err(CmError::invalid_input("The search model is already installed").into());
        }
        if !download && !i.installed {
            return Err(CmError::not_found("The search model is not installed").into());
        }
        let mut details = Map::new();
        details.insert("model".into(), json!(i.id));
        details.insert("name".into(), json!(i.label));
        details.insert("size_mb".into(), json!(i.size_mb));
        details.insert("license".into(), json!(info.license));
        let params = json!({ "model": i.id, "name": i.label, "size_mb": i.size_mb });
        if download {
            details.insert("destination".into(), json!(list.dir));
            details.insert(
                "network".into(),
                json!("Downloads the model from the internet"),
            );
            Ok((
                format!(
                    "Download the search model \"{}\" for Ask your recordings (about {} MB, {} \
                     licence) from the internet",
                    i.label, i.size_mb, info.license
                ),
                Value::Object(details),
                params,
            ))
        } else {
            Ok((
                format!(
                    "Delete the search model \"{}\" ({} MB) from this computer",
                    i.label, i.size_mb
                ),
                Value::Object(details),
                params,
            ))
        }
    }

    pub(super) async fn download_ask_model(&self, actor: &Actor) -> Result<Value, DaemonError> {
        let (_, info) = self.ask_model_info().await?;
        if info.info.installed {
            return Err(CmError::invalid_input("The search model is already installed").into());
        }
        let queue = self.job_queue()?.queue.clone();
        if !queue.has_handler(JOB_ASK_MODEL_DOWNLOAD) {
            return Err(DaemonError::NotImplemented(
                "the search model download is not available: this daemon has no downloader registered"
                    .to_owned(),
            ));
        }
        let (by, id) = (actor.to_string(), info.info.id.clone());
        let (job, reused) = blocking(move || {
            let active = queue.list(&JobFilter {
                job_type: Some(JOB_ASK_MODEL_DOWNLOAD.to_owned()),
                states: Some(vec![JobState::Queued, JobState::Running, JobState::Paused]),
                limit: Some(20),
            })?;
            if let Some(j) = active.into_iter().next() {
                return Ok((j, true));
            }
            let job = queue.enqueue(NewJob::new(
                JOB_ASK_MODEL_DOWNLOAD,
                json!({ "model": id, "by": by }),
            ))?;
            Ok((job, false))
        })
        .await?;
        Ok(
            json!({ "job_id": job.id, "model": info.info.id, "state": job.state.as_str(),
                   "reused": reused }),
        )
    }

    pub(super) async fn remove_ask_model(&self) -> Result<Value, DaemonError> {
        let (_, info) = self.ask_model_info().await?;
        if let Some(rt) = &self.jobs {
            let q = rt.queue.clone();
            let busy = blocking(move || {
                Ok(!q
                    .list(&JobFilter {
                        job_type: Some(JOB_ASK_MODEL_DOWNLOAD.to_owned()),
                        states: Some(vec![JobState::Queued, JobState::Running, JobState::Paused]),
                        limit: Some(20),
                    })?
                    .is_empty())
            })
            .await?;
            if busy {
                return Err(CmError::busy(
                    "The search model is being downloaded; wait for it to finish or cancel the job first",
                )
                .into());
            }
        }
        if self
            .ask
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .building
        {
            return Err(
                CmError::busy("Your recordings are being indexed; wait for it to finish").into(),
            );
        }
        let (svc, id) = (self.ai.ask.clone(), info.info.id.clone());
        blocking(move || svc.remove(&id)).await?;
        self.events.publish(
            events::MODEL_CHANGED,
            json!({ "model": info.info.id, "change": "removed", "kind": "ask" }),
        );
        Ok(json!({ "model": info.info.id, "removed": true }))
    }
}
