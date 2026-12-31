//! The fast live transcript engine's files on the AI page (N1): what the daemon's
//! `list_live_models` says and the downloads the user started. Display-free; the buttons' work is
//! in `ui::ai_live`. Nothing is downloaded before the user presses Download and confirms.

use serde_json::Value;

/// One recognizer as the page shows it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveRow {
    pub id: String,
    pub label: String,
    /// What a download fetches now, in MB.
    pub size_mb: u32,
    pub installed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LiveVm {
    /// The AI page asked for the list once this run.
    pub requested: bool,
    pub rows: Vec<LiveRow>,
    /// The folder the files are saved in.
    pub dir: String,
    /// The running downloads: (model id, job id).
    pub jobs: Vec<(String, String)>,
    pub note: Option<String>,
}

impl LiveVm {
    /// Reads the answer of `list_live_models`.
    pub fn apply_list(&mut self, v: &Value) {
        self.dir = v["dir"].as_str().unwrap_or_default().to_owned();
        self.rows = v["models"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|m| LiveRow {
                        id: m["id"].as_str().unwrap_or_default().to_owned(),
                        label: m["label"].as_str().unwrap_or_default().to_owned(),
                        size_mb: m["size_mb"].as_u64().unwrap_or(0) as u32,
                        installed: m["installed"].as_bool().unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default();
    }

    pub fn job_of(&self, model: &str) -> Option<&str> {
        self.jobs
            .iter()
            .find(|(m, _)| m == model)
            .map(|(_, j)| j.as_str())
    }

    /// Whether any recognizer is on the computer.
    pub fn any_installed(&self) -> bool {
        self.rows.iter().any(|r| r.installed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_list_answer_becomes_rows() {
        let mut vm = LiveVm::default();
        vm.apply_list(&json!({ "dir": "/x/live", "models": [
            { "id": "vi", "label": "Vietnamese", "size_mb": 41, "installed": false },
            { "id": "en-es-it-pt", "label": "English", "size_mb": 33, "installed": true } ] }));
        assert_eq!(vm.rows.len(), 2);
        assert_eq!(vm.rows[0].id, "vi");
        assert!(!vm.rows[0].installed && vm.rows[1].installed);
        assert!(vm.any_installed());
        vm.jobs.push(("vi".into(), "job_1".into()));
        assert_eq!(vm.job_of("vi"), Some("job_1"));
        assert_eq!(vm.job_of("en-es-it-pt"), None);
    }
}
