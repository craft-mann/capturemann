//! Storage of the "Ask your recordings" index (ASK-1): transcript chunks and their vectors in
//! the library's SQLite file. Derived data: the bundles stay the source of truth, and a rebuilt
//! index is filled again by the indexer. Tables are created when missing (no version bump).

use crate::index::Library;
use crate::util::sql_err;
use cm_core::CmError;
use rusqlite::{params, Connection};

pub(crate) const ASK_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS ask_docs (
  capture_id TEXT PRIMARY KEY,
  text_hash  TEXT NOT NULL,
  model      TEXT NOT NULL,
  chunks     INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS ask_chunks (
  capture_id  TEXT NOT NULL,
  idx         INTEGER NOT NULL,
  start_ticks INTEGER NOT NULL,
  end_ticks   INTEGER NOT NULL,
  text        TEXT NOT NULL,
  speakers    TEXT NOT NULL DEFAULT '',
  vec         BLOB NOT NULL,
  PRIMARY KEY (capture_id, idx)
);
";

pub(crate) fn ensure(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(ASK_SCHEMA)
}

/// A chunk to store.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredChunk {
    pub idx: usize,
    pub start_ticks: i64,
    pub end_ticks: i64,
    pub text: String,
    pub speakers: Vec<String>,
    pub vector: Vec<f32>,
}

/// A chunk read back, with its capture.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkRow {
    pub capture_id: String,
    pub chunk: StoredChunk,
}

/// What the index holds for one capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskDoc {
    pub capture_id: String,
    pub text_hash: String,
    pub model: String,
    pub chunks: usize,
}

fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn from_blob(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

impl Library {
    /// Replaces everything stored for `capture_id` with `chunks` (possibly none: an empty
    /// transcript is still "indexed").
    pub fn ask_replace(
        &mut self,
        capture_id: &str,
        text_hash: &str,
        model: &str,
        chunks: &[StoredChunk],
    ) -> Result<(), CmError> {
        let tx = self.conn_mut().transaction().map_err(|e| sql_err(&e))?;
        tx.execute("DELETE FROM ask_chunks WHERE capture_id = ?1", [capture_id])
            .map_err(|e| sql_err(&e))?;
        {
            let mut st = tx
                .prepare(
                    "INSERT INTO ask_chunks (capture_id, idx, start_ticks, end_ticks, text, speakers, vec)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(|e| sql_err(&e))?;
            for c in chunks {
                st.execute(params![
                    capture_id,
                    c.idx as i64,
                    c.start_ticks,
                    c.end_ticks,
                    c.text,
                    c.speakers.join("\u{1f}"),
                    to_blob(&c.vector)
                ])
                .map_err(|e| sql_err(&e))?;
            }
        }
        tx.execute(
            "INSERT INTO ask_docs (capture_id, text_hash, model, chunks) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(capture_id) DO UPDATE SET text_hash = ?2, model = ?3, chunks = ?4",
            params![capture_id, text_hash, model, chunks.len() as i64],
        )
        .map_err(|e| sql_err(&e))?;
        tx.commit().map_err(|e| sql_err(&e))
    }

    /// Forgets a capture's chunks; whether it had any record.
    pub fn ask_drop(&mut self, capture_id: &str) -> Result<bool, CmError> {
        let tx = self.conn_mut().transaction().map_err(|e| sql_err(&e))?;
        tx.execute("DELETE FROM ask_chunks WHERE capture_id = ?1", [capture_id])
            .map_err(|e| sql_err(&e))?;
        let n = tx
            .execute("DELETE FROM ask_docs WHERE capture_id = ?1", [capture_id])
            .map_err(|e| sql_err(&e))?;
        tx.commit().map_err(|e| sql_err(&e))?;
        Ok(n > 0)
    }

    /// Forgets the whole index (setting turned off, model changed).
    pub fn ask_clear(&mut self) -> Result<(), CmError> {
        self.conn_mut()
            .execute_batch("DELETE FROM ask_chunks; DELETE FROM ask_docs;")
            .map_err(|e| sql_err(&e))
    }

    /// One row per indexed capture.
    pub fn ask_docs(&self) -> Result<Vec<AskDoc>, CmError> {
        let mut st = self
            .conn_ref()
            .prepare(
                "SELECT capture_id, text_hash, model, chunks FROM ask_docs ORDER BY capture_id",
            )
            .map_err(|e| sql_err(&e))?;
        let rows = st
            .query_map([], |r| {
                Ok(AskDoc {
                    capture_id: r.get(0)?,
                    text_hash: r.get(1)?,
                    model: r.get(2)?,
                    chunks: r.get::<_, i64>(3)? as usize,
                })
            })
            .map_err(|e| sql_err(&e))?;
        rows.collect::<Result<_, _>>().map_err(|e| sql_err(&e))
    }

    /// Every stored chunk of the captures `ids` (all captures when `None`), with vectors, for a
    /// cosine scan.
    pub fn ask_chunks(&self, ids: Option<&[String]>) -> Result<Vec<ChunkRow>, CmError> {
        let mut st = self
            .conn_ref()
            .prepare(
                "SELECT capture_id, idx, start_ticks, end_ticks, text, speakers, vec
                 FROM ask_chunks ORDER BY capture_id, idx",
            )
            .map_err(|e| sql_err(&e))?;
        let rows = st
            .query_map([], |r| {
                let sp: String = r.get(5)?;
                let blob: Vec<u8> = r.get(6)?;
                Ok(ChunkRow {
                    capture_id: r.get(0)?,
                    chunk: StoredChunk {
                        idx: r.get::<_, i64>(1)? as usize,
                        start_ticks: r.get(2)?,
                        end_ticks: r.get(3)?,
                        text: r.get(4)?,
                        speakers: sp
                            .split('\u{1f}')
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .collect(),
                        vector: from_blob(&blob),
                    },
                })
            })
            .map_err(|e| sql_err(&e))?;
        let all: Vec<ChunkRow> = rows.collect::<Result<_, _>>().map_err(|e| sql_err(&e))?;
        Ok(match ids {
            None => all,
            Some(ids) => all
                .into_iter()
                .filter(|c| ids.contains(&c.capture_id))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(i: usize, text: &str) -> StoredChunk {
        StoredChunk {
            idx: i,
            start_ticks: 120_000 * i as i64,
            end_ticks: 120_000 * (i as i64 + 1),
            text: text.into(),
            speakers: vec!["Ana".into(), "Bao".into()],
            vector: vec![0.5, -0.25, 1.0],
        }
    }

    #[test]
    fn blob_round_trips() {
        let v = vec![0.1f32, -2.5, 3.0];
        assert_eq!(from_blob(&to_blob(&v)), v);
    }

    #[test]
    fn schema_is_idempotent() {
        let c = Connection::open_in_memory().unwrap();
        ensure(&c).unwrap();
        ensure(&c).unwrap();
    }

    #[test]
    fn replace_reads_back_and_replaces_old_vectors() {
        let d = tempfile::tempdir().unwrap();
        let mut lib = Library::open(d.path()).unwrap();
        lib.ask_replace("c1", "h1", "m", &[chunk(0, "a"), chunk(1, "b")])
            .unwrap();
        lib.ask_replace("c2", "h2", "m", &[chunk(0, "z")]).unwrap();
        assert_eq!(lib.ask_chunks(None).unwrap().len(), 3);
        lib.ask_replace("c1", "h1b", "m", &[chunk(0, "new")])
            .unwrap();
        let rows = lib.ask_chunks(Some(&["c1".to_string()])).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].chunk.text, "new");
        assert_eq!(rows[0].chunk.speakers, vec!["Ana", "Bao"]);
        let docs = lib.ask_docs().unwrap();
        assert_eq!(docs[0].text_hash, "h1b");
        assert_eq!(docs[0].chunks, 1);
    }

    #[test]
    fn an_empty_transcript_is_still_recorded_and_drop_clears() {
        let d = tempfile::tempdir().unwrap();
        let mut lib = Library::open(d.path()).unwrap();
        lib.ask_replace("c1", "h", "m", &[]).unwrap();
        assert_eq!(lib.ask_docs().unwrap().len(), 1);
        assert!(lib.ask_drop("c1").unwrap());
        assert!(lib.ask_docs().unwrap().is_empty());
        assert!(!lib.ask_drop("c1").unwrap());
        lib.ask_replace("c3", "h", "m", &[chunk(0, "x")]).unwrap();
        lib.ask_clear().unwrap();
        assert!(lib.ask_chunks(None).unwrap().is_empty());
    }
}
