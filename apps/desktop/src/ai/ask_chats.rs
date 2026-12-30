//! Saved Ask AI chats, one file per recording (0.4.2, board A1 of the design: "New chat" and the
//! history). Display-free.
//!
//! The chats are the app's own state, not part of the recording bundle and not an action: they
//! live in the configuration folder (`ask-chats/<capture id>.json`, owner-only), hold the question
//! and the answer exactly as the daemon returned it (so the sources and the times come back), and
//! never leave the computer. Only answered turns are kept. At most [`MAX_CHATS`] chats of
//! [`MAX_TURNS`] turns are kept per recording; the oldest go first. [`prune`] removes the files of
//! recordings that no longer exist, so a deleted recording leaves no quotes behind.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_CHATS: usize = 30;
pub const MAX_TURNS: usize = 100;

/// One answered question: the question, and the `ask_library` answer as returned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTurn {
    pub question: String,
    pub answer: Value,
}

/// A thread of questions about one recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedChat {
    /// Milliseconds since the epoch when the first question was asked; also the chat's id.
    pub started_ms: i64,
    pub turns: Vec<SavedTurn>,
}

impl SavedChat {
    /// The first question, which names the chat in the history.
    pub fn title(&self) -> &str {
        self.turns.first().map_or("", |t| t.question.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct ChatStore {
    dir: PathBuf,
}

/// A capture id is a folder-safe token; anything else gets no file (never a path out of `dir`).
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl ChatStore {
    /// The store under `config_dir/ask-chats`.
    pub fn new(config_dir: &Path) -> ChatStore {
        ChatStore {
            dir: config_dir.join("ask-chats"),
        }
    }

    fn file(&self, capture_id: &str) -> Option<PathBuf> {
        safe_id(capture_id).then(|| self.dir.join(format!("{capture_id}.json")))
    }

    /// The chats of one recording, newest first; none when there is no file or it cannot be read.
    pub fn load(&self, capture_id: &str) -> Vec<SavedChat> {
        let Some(file) = self.file(capture_id) else {
            return Vec::new();
        };
        let mut chats: Vec<SavedChat> = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        chats.sort_by_key(|c| std::cmp::Reverse(c.started_ms));
        chats
    }

    /// Stores `chat`, replacing the chat with the same `started_ms`; empty chats are not kept.
    pub fn save(&self, capture_id: &str, chat: &SavedChat) -> io::Result<()> {
        let Some(file) = self.file(capture_id) else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "capture id"));
        };
        let mut chats = self.load(capture_id);
        chats.retain(|c| c.started_ms != chat.started_ms);
        let mut chat = chat.clone();
        chat.turns.truncate(MAX_TURNS);
        if !chat.turns.is_empty() {
            chats.push(chat);
        }
        chats.sort_by_key(|c| std::cmp::Reverse(c.started_ms));
        chats.truncate(MAX_CHATS);
        self.write(&file, &chats)
    }

    /// Removes one chat of a recording.
    pub fn remove(&self, capture_id: &str, started_ms: i64) -> io::Result<()> {
        let Some(file) = self.file(capture_id) else {
            return Ok(());
        };
        let mut chats = self.load(capture_id);
        chats.retain(|c| c.started_ms != started_ms);
        if chats.is_empty() {
            return match std::fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        self.write(&file, &chats)
    }

    /// Deletes every chat of one recording (it was deleted).
    pub fn forget(&self, capture_id: &str) {
        if let Some(file) = self.file(capture_id) {
            let _ = std::fs::remove_file(file);
        }
    }

    /// Deletes the files of recordings not in `existing`; returns how many went.
    pub fn prune(&self, existing: &HashSet<String>) -> usize {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut removed = 0;
        for e in rd.flatten() {
            let p = e.path();
            let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            if p.extension().is_some_and(|x| x == "json")
                && !existing.contains(id)
                && std::fs::remove_file(&p).is_ok()
            {
                removed += 1;
            }
        }
        removed
    }

    fn write(&self, file: &Path, chats: &[SavedChat]) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = file.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec(chats).map_err(|e| io::Error::other(e.to_string()))?,
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chat(at: i64, qs: &[&str]) -> SavedChat {
        SavedChat {
            started_ms: at,
            turns: qs
                .iter()
                .map(|q| SavedTurn {
                    question: (*q).into(),
                    answer: json!({ "answer": format!("answer to {q}"), "found": true,
                                    "citations": [{ "n": 1, "start_ms": 5000 }] }),
                })
                .collect(),
        }
    }

    #[test]
    fn a_saved_chat_comes_back_with_its_answers_newest_first() {
        let t = tempfile::tempdir().unwrap();
        let s = ChatStore::new(t.path());
        assert!(s.load("rec-1").is_empty());
        s.save("rec-1", &chat(100, &["first?"])).unwrap();
        s.save("rec-1", &chat(200, &["second?", "third?"])).unwrap();
        let l = s.load("rec-1");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].started_ms, 200);
        assert_eq!(l[0].title(), "second?");
        assert_eq!(l[0].turns[1].answer["citations"][0]["start_ms"], 5000);
        // Another recording has its own chats.
        assert!(s.load("rec-2").is_empty());
    }

    #[test]
    fn saving_a_chat_again_replaces_it_and_the_oldest_go_first() {
        let t = tempfile::tempdir().unwrap();
        let s = ChatStore::new(t.path());
        s.save("r", &chat(1, &["a"])).unwrap();
        s.save("r", &chat(1, &["a", "b"])).unwrap();
        assert_eq!(s.load("r").len(), 1);
        assert_eq!(s.load("r")[0].turns.len(), 2);
        for i in 2..(MAX_CHATS as i64 + 5) {
            s.save("r", &chat(i, &["q"])).unwrap();
        }
        let l = s.load("r");
        assert_eq!(l.len(), MAX_CHATS);
        assert_eq!(l.last().unwrap().started_ms, 5, "the oldest were dropped");
    }

    #[test]
    fn an_empty_chat_is_not_kept_and_remove_deletes_one() {
        let t = tempfile::tempdir().unwrap();
        let s = ChatStore::new(t.path());
        s.save("r", &chat(1, &[])).unwrap();
        assert!(s.load("r").is_empty());
        s.save("r", &chat(1, &["a"])).unwrap();
        s.save("r", &chat(2, &["b"])).unwrap();
        s.remove("r", 1).unwrap();
        assert_eq!(s.load("r").len(), 1);
        s.remove("r", 2).unwrap();
        assert!(!t.path().join("ask-chats").join("r.json").exists());
        s.remove("r", 2).unwrap();
    }

    #[test]
    fn an_id_that_is_not_a_plain_token_gets_no_file() {
        let t = tempfile::tempdir().unwrap();
        let s = ChatStore::new(t.path());
        for bad in ["", "../x", "a/b", "a b", "x\0y"] {
            assert!(s.save(bad, &chat(1, &["q"])).is_err(), "{bad:?}");
            assert!(s.load(bad).is_empty());
        }
        assert!(!t.path().join("x.json").exists());
    }

    #[test]
    fn a_damaged_file_reads_as_no_chats_and_prune_drops_deleted_recordings() {
        let t = tempfile::tempdir().unwrap();
        let s = ChatStore::new(t.path());
        s.save("keep", &chat(1, &["q"])).unwrap();
        s.save("gone", &chat(1, &["q"])).unwrap();
        std::fs::write(t.path().join("ask-chats").join("broken.json"), b"{not json").unwrap();
        assert!(s.load("broken").is_empty());
        let keep: HashSet<String> = ["keep".to_owned()].into();
        assert_eq!(s.prune(&keep), 2, "gone and broken");
        assert_eq!(s.load("keep").len(), 1);
        assert!(s.load("gone").is_empty());
    }

    #[test]
    fn forgetting_a_recording_removes_its_chats() {
        let t = tempfile::tempdir().unwrap();
        let s = ChatStore::new(t.path());
        s.save("r", &chat(1, &["q"])).unwrap();
        s.forget("r");
        s.forget("r");
        s.forget("../r");
        assert!(s.load("r").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let s = ChatStore::new(t.path());
        s.save("r", &chat(1, &["q"])).unwrap();
        let m = std::fs::metadata(t.path().join("ask-chats/r.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(m & 0o077, 0, "{m:o}");
    }
}
