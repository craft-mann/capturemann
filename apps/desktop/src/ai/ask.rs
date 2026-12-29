//! Ask your recordings (ASK-4, `specs/features/22-ask-library.md`): the display-free state and
//! words behind the AI page section and the Ask page. The switch is `ai.ask_library` (app-only);
//! the work is the daemon's `ask_library`, `get_ask_status`, `download_ask_model` and
//! `remove_ask_model`. Nothing here downloads anything by itself: the search model arrives only
//! when the user presses Download and confirms.

use cm_i18n::tr;
use serde_json::Value;

use super::client::AiError;

/// The setting that turns the feature on.
pub const KEY_ASK_LIBRARY: &str = "ai.ask_library";

/// `get_ask_status`'s `status`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AskStatus {
    pub enabled: bool,
    pub model_installed: bool,
    pub building: bool,
    pub total: usize,
    pub indexed: usize,
}

impl AskStatus {
    /// Reads the whole `get_ask_status` answer.
    pub fn from_answer(v: &Value) -> AskStatus {
        let s = &v["status"];
        let n = |k: &str| s[k].as_u64().unwrap_or(0) as usize;
        AskStatus {
            enabled: s["enabled"].as_bool().unwrap_or(false),
            model_installed: s["model_installed"].as_bool().unwrap_or(false),
            building: s["building"].as_bool().unwrap_or(false),
            total: n("total"),
            indexed: n("indexed"),
        }
    }

    /// Ready to answer: on, the search model is there and nothing is being built.
    pub fn ready(&self) -> bool {
        self.enabled && self.model_installed && !self.building
    }

    /// The one line the AI page shows under the switch.
    pub fn line(&self) -> String {
        if !self.enabled {
            tr!("Off. Nothing is indexed while it is off.")
        } else if !self.model_installed {
            tr!("Download the search model to start.")
        } else if self.building {
            tr!(
                "Indexing your recordings: {done} of {total}",
                done = self.indexed,
                total = self.total
            )
        } else if self.total == 0 {
            tr!("No transcribed recordings yet.")
        } else {
            tr!(
                "{done} of {total} recordings are indexed.",
                done = self.indexed,
                total = self.total
            )
        }
    }
}

/// One citation of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationView {
    pub n: usize,
    pub capture_id: String,
    pub title: String,
    pub start_ms: i64,
    pub speaker: Option<String>,
    pub quote: String,
}

impl CitationView {
    /// `1:05` or `1:02:03`.
    pub fn moment(&self) -> String {
        clock(self.start_ms)
    }
}

/// `m:ss`, or `h:mm:ss` from an hour.
pub fn clock(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A recording that came closest to a question nothing answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NearestView {
    pub capture_id: String,
    pub title: String,
    pub start_ms: i64,
}

/// What `ask_library` answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerView {
    pub question: String,
    pub text: String,
    pub found: bool,
    pub dropped: usize,
    pub citations: Vec<CitationView>,
    pub nearest: Vec<NearestView>,
}

impl AnswerView {
    pub fn from_answer(question: &str, v: &Value) -> Option<AnswerView> {
        let text = v["answer"].as_str()?.to_owned();
        let s = |x: &Value| x.as_str().unwrap_or_default().to_owned();
        let citations = v["citations"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|c| CitationView {
                        n: c["n"].as_u64().unwrap_or(0) as usize,
                        capture_id: s(&c["capture_id"]),
                        title: s(&c["title"]),
                        start_ms: c["start_ms"].as_i64().unwrap_or(0),
                        speaker: c["speaker"].as_str().map(str::to_owned),
                        quote: s(&c["quote"]).trim().to_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let nearest = v["nearest"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|c| NearestView {
                        capture_id: s(&c["capture_id"]),
                        title: s(&c["title"]),
                        start_ms: c["start_ms"].as_i64().unwrap_or(0),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(AnswerView {
            question: question.to_owned(),
            text,
            found: v["found"].as_bool().unwrap_or(false),
            dropped: v["dropped"].as_u64().unwrap_or(0) as usize,
            citations,
            nearest,
        })
    }

    /// The answer without its `[n]` markers (the citations are listed under it).
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        let mut chars = self.text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '[' {
                let mut inner = String::new();
                let mut closed = false;
                for d in chars.by_ref() {
                    if d == ']' {
                        closed = true;
                        break;
                    }
                    inner.push(d);
                    if inner.len() > 4 {
                        break;
                    }
                }
                if closed && !inner.is_empty() && inner.chars().all(|d| d.is_ascii_digit()) {
                    while out.ends_with(' ') {
                        out.pop();
                    }
                    continue;
                }
                out.push('[');
                out.push_str(&inner);
                if closed {
                    out.push(']');
                }
            } else {
                out.push(c);
            }
        }
        out.trim().to_owned()
    }
}

/// Where the Ask page is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AskState {
    #[default]
    Idle,
    Asking(String),
    Answered(AnswerView),
    /// What went wrong, in plain words, and the reason code for the page's button.
    Failed {
        reason: Option<String>,
        text: String,
    },
}

/// The app's view of Ask your recordings.
#[derive(Debug, Clone, Default)]
pub struct AskVm {
    /// The AI page asked for the status once this run.
    pub requested: bool,
    pub status: AskStatus,
    /// The search-model download job, while it runs.
    pub download_job: Option<String>,
    pub download_note: Option<String>,
    pub state: AskState,
}

/// The words for a failed `ask_library`, with what to do next.
pub fn failure_text(e: &AiError) -> String {
    match e.reason.as_deref() {
        Some("ask_library_off") => {
            tr!("Ask your recordings is off. Turn it on in AI models.")
        }
        Some("no_text_model") => {
            tr!("Answers need a text model. Download one in AI models, then ask again.")
        }
        Some("no_embedding_model") => {
            tr!("Search needs its model. Download the search model in AI models, then ask again.")
        }
        Some("no_transcript") => {
            tr!("This recording has no transcript yet. Transcribe it, then ask.")
        }
        Some("index_building") => {
            tr!("Your recordings are still being indexed. Ask again in a moment.")
        }
        _ => e.message.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn err(reason: &str) -> AiError {
        AiError {
            code: Some("invalid_input".into()),
            reason: Some(reason.into()),
            message: "raw".into(),
        }
    }

    #[test]
    fn the_status_line_says_what_to_do_next() {
        let mut s = AskStatus::default();
        assert!(s.line().starts_with("Off."));
        s.enabled = true;
        assert!(s.line().contains("Download the search model"));
        s.model_installed = true;
        assert_eq!(s.line(), "No transcribed recordings yet.");
        s.total = 4;
        s.indexed = 4;
        assert_eq!(s.line(), "4 of 4 recordings are indexed.");
        assert!(s.ready());
        s.building = true;
        s.indexed = 2;
        assert_eq!(s.line(), "Indexing your recordings: 2 of 4");
        assert!(!s.ready());
    }

    #[test]
    fn a_status_answer_is_read() {
        let v = json!({ "status": { "enabled": true, "model_installed": true,
                                     "building": false, "total": 3, "indexed": 2 } });
        let s = AskStatus::from_answer(&v);
        assert_eq!((s.total, s.indexed, s.enabled), (3, 2, true));
        assert_eq!(AskStatus::from_answer(&json!({})), AskStatus::default());
    }

    #[test]
    fn an_answer_with_citations_is_read_and_its_markers_are_hidden() {
        let v = json!({
            "answer": "They raised the price [1] and kept the starter plan [2].",
            "found": true, "dropped": 1,
            "citations": [
                { "n": 1, "capture_id": "rec_a", "title": "Pricing", "start_ms": 65000,
                  "end_ms": 95000, "speaker": "Linh", "quote": " raise the price " },
                { "n": 2, "capture_id": "rec_a", "title": "Pricing", "start_ms": 3_725_000,
                  "end_ms": 3_730_000, "quote": "starter plan stays" }
            ]
        });
        let a = AnswerView::from_answer("q?", &v).unwrap();
        assert!(a.found);
        assert_eq!(a.dropped, 1);
        assert_eq!(a.citations[0].moment(), "1:05");
        assert_eq!(a.citations[1].moment(), "1:02:05");
        assert_eq!(a.citations[0].quote, "raise the price");
        assert_eq!(a.citations[0].speaker.as_deref(), Some("Linh"));
        assert_eq!(
            a.plain_text(),
            "They raised the price and kept the starter plan."
        );
    }

    #[test]
    fn a_not_found_answer_lists_the_nearest_recordings() {
        let v = json!({ "answer": "Not found in your recordings", "found": false, "dropped": 0,
                        "citations": [],
                        "nearest": [{ "capture_id": "rec_b", "title": "Office move", "start_ms": 5000 }] });
        let a = AnswerView::from_answer("q", &v).unwrap();
        assert!(!a.found);
        assert_eq!(a.nearest[0].title, "Office move");
        assert!(AnswerView::from_answer("q", &json!({})).is_none());
    }

    #[test]
    fn a_bracket_that_is_not_a_marker_is_kept() {
        let a = AnswerView {
            question: String::new(),
            text: "Use [Option] then [x] and [12].".into(),
            found: true,
            dropped: 0,
            citations: vec![],
            nearest: vec![],
        };
        assert_eq!(a.plain_text(), "Use [Option] then [x] and.");
    }

    #[test]
    fn each_named_failure_has_plain_words() {
        for r in [
            "ask_library_off",
            "no_text_model",
            "no_embedding_model",
            "index_building",
        ] {
            assert_ne!(failure_text(&err(r)), "raw", "{r}");
        }
        assert_eq!(failure_text(&err("other")), "raw");
    }
}
