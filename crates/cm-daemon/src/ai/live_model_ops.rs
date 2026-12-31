//! The files of the fast live engine (N1): `list_live_models`, `download_live_model` and
//! `remove_live_model`. The same flow as the search model ([`super::ask_model`]), with a model
//! id: `vi` or `en-es-it-pt`. Both changing actions are Confirm: a download is network traffic
//! and a removal deletes files.

use super::*;

fn unknown(model: &str, list: &cm_ai::live_models::LiveModelList) -> DaemonError {
    let ids: Vec<&str> = list.models.iter().map(|m| m.id.as_str()).collect();
    CmError::not_found(format!(
        "there is no fast live model `{model}`; the models are: {}",
        ids.join(", ")
    ))
    .into()
}

impl Inner {
    pub(super) async fn live_model_list(
        &self,
    ) -> Result<cm_ai::live_models::LiveModelList, DaemonError> {
        let svc = self.ai.live_models.clone();
        blocking(move || Ok(svc.list())).await
    }

    /// The dialog text and details of the two actions, from the live list.
    pub(super) async fn plan_live_model(
        &self,
        p: &AiParams,
    ) -> Result<(String, Value, Value), DaemonError> {
        let list = self.live_model_list().await?;
        let (model, download) = match &p.op {
            AiOp::DownloadLiveModel { model } => (model, true),
            AiOp::RemoveLiveModel { model } => (model, false),
            _ => return Ok((summary(p), p.to_json(), confirm_params(p))),
        };
        let info = list
            .models
            .iter()
            .find(|m| &m.id == model)
            .ok_or_else(|| unknown(model, &list))?;
        if download && info.installed {
            return Err(
                CmError::invalid_field("model", format!("`{model}` is already installed")).into(),
            );
        }
        if !download && !info.installed {
            return Err(CmError::not_found(format!("`{model}` is not installed")).into());
        }
        let mut details = Map::new();
        details.insert("model".into(), json!(info.id));
        details.insert("name".into(), json!(info.label));
        details.insert("size_mb".into(), json!(info.size_mb));
        details.insert("license".into(), json!(info.license));
        let params = json!({ "model": info.id, "name": info.label, "size_mb": info.size_mb });
        if download {
            details.insert("destination".into(), json!(list.dir));
            details.insert(
                "network".into(),
                json!("Downloads the files from the internet"),
            );
            Ok((
                format!(
                    "Download the fast live transcript model \"{}\" (about {} MB; {}) from the \
                     internet to {}",
                    info.label, info.size_mb, info.license, list.dir
                ),
                Value::Object(details),
                params,
            ))
        } else {
            Ok((
                format!(
                    "Delete the fast live transcript model \"{}\" from this computer",
                    info.label
                ),
                Value::Object(details),
                params,
            ))
        }
    }

    pub(super) async fn download_live_model(
        &self,
        actor: &Actor,
        model: &str,
    ) -> Result<Value, DaemonError> {
        let list = self.live_model_list().await?;
        let info = list
            .models
            .iter()
            .find(|m| m.id == model)
            .ok_or_else(|| unknown(model, &list))?;
        if info.installed {
            return Err(
                CmError::invalid_field("model", format!("`{model}` is already installed")).into(),
            );
        }
        let queue = self.job_queue()?.queue.clone();
        if !queue.has_handler(JOB_LIVE_MODEL_DOWNLOAD) {
            return Err(DaemonError::NotImplemented(
                "the fast live model download is not available: this daemon has no downloader registered"
                    .to_owned(),
            ));
        }
        let (by, id) = (actor.to_string(), model.to_owned());
        let (job, reused) = blocking(move || {
            let active = queue.list(&JobFilter {
                job_type: Some(JOB_LIVE_MODEL_DOWNLOAD.to_owned()),
                states: Some(vec![JobState::Queued, JobState::Running, JobState::Paused]),
                limit: Some(20),
            })?;
            if let Some(j) = active
                .into_iter()
                .find(|j| j.inputs.get("model").and_then(Value::as_str) == Some(id.as_str()))
            {
                return Ok((j, true));
            }
            let job = queue.enqueue(NewJob::new(
                JOB_LIVE_MODEL_DOWNLOAD,
                json!({ "model": id, "by": by }),
            ))?;
            Ok((job, false))
        })
        .await?;
        Ok(
            json!({ "job_id": job.id, "model": model, "state": job.state.as_str(),
                   "reused": reused }),
        )
    }

    pub(super) async fn remove_live_model(&self, model: &str) -> Result<Value, DaemonError> {
        let list = self.live_model_list().await?;
        if !list.models.iter().any(|m| m.id == model) {
            return Err(unknown(model, &list));
        }
        if let Some(rt) = &self.jobs {
            let q = rt.queue.clone();
            let busy = blocking(move || {
                Ok(!q
                    .list(&JobFilter {
                        job_type: Some(JOB_LIVE_MODEL_DOWNLOAD.to_owned()),
                        states: Some(vec![JobState::Queued, JobState::Running, JobState::Paused]),
                        limit: Some(20),
                    })?
                    .is_empty())
            })
            .await?;
            if busy {
                return Err(CmError::busy(
                    "A fast live model is being downloaded; wait for it to finish or cancel the job first",
                )
                .into());
            }
        }
        let (svc, id) = (self.ai.live_models.clone(), model.to_owned());
        let removed = blocking(move || svc.remove(&id)).await?;
        if !removed {
            return Err(CmError::not_found(format!("`{model}` is not installed")).into());
        }
        self.events.publish(
            events::MODEL_CHANGED,
            json!({ "model": model, "change": "removed", "kind": "live" }),
        );
        Ok(json!({ "model": model, "removed": true }))
    }
}
