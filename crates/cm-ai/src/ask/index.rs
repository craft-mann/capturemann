//! Builds and keeps the "Ask your recordings" index (ASK-1): for each transcribed capture, chunks
//! with times and speakers, embedded by an [`Embedder`] and stored in the library
//! ([`cm_library::ask_store`]). A capture whose transcript, speaker names or embedding model
//! changed is replaced; a capture that is gone is dropped.

use std::sync::{Mutex, MutexGuard, PoisonError};

use cm_core::{CmError, MediaTime};
use cm_library::ask_store::StoredChunk;
use cm_library::index::{CaptureRecord, Library, ListQuery};
use cm_library::manifest::CaptureKind;
use sha2::{Digest, Sha256};

use super::chunk::{chunk_transcript, TextChunk};
use super::embedding::Embedder;
use super::vector::normalized;
use crate::speakers::SpeakerState;
use crate::transcribe::Transcript;

/// What happened to one capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexOutcome {
    /// New or changed: chunks were made and stored.
    Indexed { chunks: usize },
    /// Already indexed with the same text and model.
    Unchanged,
    /// No transcript yet (not counted as a failure).
    NoTranscript,
}

/// Progress of a [`sync_library`] run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SyncReport {
    /// Captures that have a transcript.
    pub total: usize,
    /// Of those, indexed now (including the ones already indexed).
    pub indexed: usize,
    /// Replaced or added in this run.
    pub changed: usize,
    /// Dropped because the capture is gone or lost its transcript.
    pub dropped: usize,
}

/// A stable hash of what the chunks are made from.
pub fn content_hash(t: &Transcript, speakers: Option<&SpeakerState>, model: &str) -> String {
    let mut h = Sha256::new();
    h.update(model.as_bytes());
    h.update([0]);
    for w in &t.words {
        h.update(w.text.as_bytes());
        h.update(w.start.ticks().to_le_bytes());
        h.update(w.end.ticks().to_le_bytes());
    }
    if let Some(s) = speakers {
        for sp in &s.speakers {
            h.update(sp.id.to_le_bytes());
            h.update(sp.name.as_bytes());
        }
        for seg in &s.segments {
            h.update(seg.start.ticks().to_le_bytes());
            h.update(seg.end.ticks().to_le_bytes());
            h.update(seg.speaker.to_le_bytes());
        }
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn speaker_lookup(state: &SpeakerState) -> impl Fn(MediaTime) -> Option<String> + '_ {
    move |at| {
        state
            .segments
            .iter()
            .find(|s| s.start <= at && at < s.end)
            .map(|s| state.name_of(s.speaker))
    }
}

/// The texts to embed for `chunks` (the speaker names in front, as the answer will show them).
pub fn embed_texts(chunks: &[TextChunk]) -> Vec<String> {
    chunks.iter().map(|c| c.text.clone()).collect()
}

/// The work to do for one capture, decided under the library lock and done without it.
struct Plan {
    capture_id: String,
    hash: String,
    model: String,
    chunks: Vec<TextChunk>,
}

/// `None` when the capture is already indexed with the same text and model.
fn plan(
    lib: &Library,
    capture_id: &str,
    transcript: &Transcript,
    speakers: Option<&SpeakerState>,
    model: &str,
) -> Result<Option<Plan>, CmError> {
    let hash = content_hash(transcript, speakers, model);
    if lib
        .ask_docs()?
        .iter()
        .any(|d| d.capture_id == capture_id && d.text_hash == hash && d.model == model)
    {
        return Ok(None);
    }
    let lookup = speakers.map(speaker_lookup);
    let chunks = chunk_transcript(
        transcript,
        lookup
            .as_ref()
            .map(|f| f as &dyn Fn(MediaTime) -> Option<String>),
    );
    Ok(Some(Plan {
        capture_id: capture_id.to_owned(),
        hash,
        model: model.to_owned(),
        chunks,
    }))
}

/// Embeds a plan's chunks (no library access: this is the slow part).
fn embed_plan(p: Plan, embedder: &dyn Embedder) -> Result<(Plan, Vec<StoredChunk>), CmError> {
    let vectors = if p.chunks.is_empty() {
        Vec::new()
    } else {
        embedder
            .embed(&embed_texts(&p.chunks))
            .map_err(|e| e.into_cm_error("ask-index"))?
    };
    if vectors.len() != p.chunks.len() {
        return Err(CmError::internal(
            "the embedding model returned a different number of vectors than chunks",
        ));
    }
    let stored = p
        .chunks
        .iter()
        .zip(vectors)
        .map(|(c, v)| StoredChunk {
            idx: c.index,
            start_ticks: c.start.ticks(),
            end_ticks: c.end.ticks(),
            text: c.text.clone(),
            speakers: c.speakers.clone(),
            vector: normalized(&v),
        })
        .collect();
    Ok((p, stored))
}

/// Indexes one capture from its transcript.
pub fn index_transcript(
    lib: &mut Library,
    capture_id: &str,
    transcript: &Transcript,
    speakers: Option<&SpeakerState>,
    embedder: &dyn Embedder,
) -> Result<IndexOutcome, CmError> {
    let Some(p) = plan(lib, capture_id, transcript, speakers, &embedder.model_id())? else {
        return Ok(IndexOutcome::Unchanged);
    };
    let (p, stored) = embed_plan(p, embedder)?;
    lib.ask_replace(&p.capture_id, &p.hash, &p.model, &stored)?;
    Ok(IndexOutcome::Indexed {
        chunks: stored.len(),
    })
}

fn lock(lib: &Mutex<Library>) -> MutexGuard<'_, Library> {
    lib.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a capture's transcript and speaker names are, read from its bundle.
fn read_inputs(
    lib: &Library,
    rec: &CaptureRecord,
) -> Result<Option<(Transcript, Option<SpeakerState>)>, CmError> {
    let dir = lib.bundle_path(rec);
    let Some(t) = crate::recording::read_transcript(&dir)? else {
        return Ok(None);
    };
    let speakers = cm_library::rec::read_manifest(&dir)
        .ok()
        .and_then(|m| SpeakerState::from_manifest(&m));
    Ok(Some((t, speakers)))
}

/// Reads a capture's transcript and speaker names from its bundle and indexes it. The library
/// lock is held for the reads and the write, **not** while the chunks are embedded.
pub fn index_capture_shared(
    lib: &Mutex<Library>,
    rec: &CaptureRecord,
    embedder: &dyn Embedder,
    on_embed: &mut dyn FnMut(),
) -> Result<IndexOutcome, CmError> {
    let model = embedder.model_id();
    let planned = {
        let l = lock(lib);
        let Some((t, sp)) = read_inputs(&l, rec)? else {
            return Ok(IndexOutcome::NoTranscript);
        };
        plan(&l, &rec.id, &t, sp.as_ref(), &model)?
    };
    let Some(p) = planned else {
        return Ok(IndexOutcome::Unchanged);
    };
    on_embed();
    let (p, stored) = embed_plan(p, embedder)?;
    lock(lib).ask_replace(&p.capture_id, &p.hash, &p.model, &stored)?;
    Ok(IndexOutcome::Indexed {
        chunks: stored.len(),
    })
}

/// [`index_capture_shared`] for a library the caller owns.
pub fn index_capture(
    lib: &mut Library,
    rec: &CaptureRecord,
    embedder: &dyn Embedder,
) -> Result<IndexOutcome, CmError> {
    let Some((t, sp)) = read_inputs(lib, rec)? else {
        return Ok(IndexOutcome::NoTranscript);
    };
    index_transcript(lib, &rec.id, &t, sp.as_ref(), embedder)
}

/// Brings the index in line with the library: indexes new and changed transcripts, drops what is
/// gone. `progress(done, total)` is called after each capture; return `false` to stop (the work
/// done so far stays). `on_embed` is called before a capture's chunks are embedded, so a caller
/// can say "building" only when there is real work. The library lock is never held while
/// embedding, so other actions keep running.
pub fn sync_library(
    lib: &Mutex<Library>,
    embedder: &dyn Embedder,
    on_embed: &mut dyn FnMut(),
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<SyncReport, CmError> {
    let mut report = SyncReport::default();
    let with: Vec<CaptureRecord> = {
        let mut l = lock(lib);
        let recs: Vec<CaptureRecord> = l
            .list(&ListQuery::default())?
            .into_iter()
            .filter(|r| matches!(r.kind, CaptureKind::Recording | CaptureKind::Audio) && !r.broken)
            .collect();
        for d in l.ask_docs()? {
            if !recs.iter().any(|r| r.id == d.capture_id) {
                l.ask_drop(&d.capture_id)?;
                report.dropped += 1;
            }
        }
        let mut with = Vec::new();
        for r in recs {
            if crate::recording::transcript_path(&l.bundle_path(&r)).is_file() {
                with.push(r);
            } else if l.ask_drop(&r.id)? {
                report.dropped += 1;
            }
        }
        with
    };
    report.total = with.len();
    for (i, r) in with.iter().enumerate() {
        match index_capture_shared(lib, r, embedder, on_embed)? {
            IndexOutcome::Indexed { .. } => {
                report.changed += 1;
                report.indexed += 1;
            }
            IndexOutcome::Unchanged => report.indexed += 1,
            IndexOutcome::NoTranscript => {}
        }
        if !progress(i + 1, with.len()) {
            break;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::embedding::HashEmbedder;
    use crate::transcribe::{media_secs, Word, TRANSCRIPT_VERSION};

    fn transcript(words: &[&str]) -> Transcript {
        Transcript {
            version: TRANSCRIPT_VERSION,
            language: "en".into(),
            model: "t".into(),
            words: words
                .iter()
                .enumerate()
                .map(|(i, w)| Word {
                    text: (*w).into(),
                    start: media_secs(i as f64 * 0.4),
                    end: media_secs(i as f64 * 0.4 + 0.3),
                    confidence: 1.0,
                })
                .collect(),
            note: None,
            sounds: vec![],
            segments: vec![],
            dropped: vec![],
        }
    }

    fn lib() -> (tempfile::TempDir, Library) {
        let d = tempfile::tempdir().unwrap();
        let l = Library::open(d.path()).unwrap();
        (d, l)
    }

    #[test]
    fn indexes_then_reports_unchanged_then_replaces_on_an_edit() {
        let (_d, mut l) = lib();
        let t = transcript(&["we", "agreed", "on", "pricing"]);
        let e = HashEmbedder;
        assert_eq!(
            index_transcript(&mut l, "c1", &t, None, &e).unwrap(),
            IndexOutcome::Indexed { chunks: 1 }
        );
        assert_eq!(
            index_transcript(&mut l, "c1", &t, None, &e).unwrap(),
            IndexOutcome::Unchanged
        );
        // ASK-1.AC2: an edited transcript replaces the old chunks and vectors.
        let t2 = transcript(&["we", "agreed", "on", "the", "budget"]);
        assert_eq!(
            index_transcript(&mut l, "c1", &t2, None, &e).unwrap(),
            IndexOutcome::Indexed { chunks: 1 }
        );
        let rows = l.ask_chunks(None).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].chunk.text.contains("budget"));
        assert!(!rows[0].chunk.text.contains("pricing"));
    }

    #[test]
    fn stored_vectors_have_length_one() {
        let (_d, mut l) = lib();
        index_transcript(
            &mut l,
            "c1",
            &transcript(&["a", "b", "c"]),
            None,
            &HashEmbedder,
        )
        .unwrap();
        let v = &l.ask_chunks(None).unwrap()[0].chunk.vector;
        assert!((crate::ask::vector::norm(v) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_different_model_re_indexes() {
        struct Other;
        impl Embedder for Other {
            fn embed(
                &self,
                t: &[String],
            ) -> Result<Vec<Vec<f32>>, crate::text_model::TextModelError> {
                HashEmbedder.embed(t)
            }
            fn model_id(&self) -> String {
                "other".into()
            }
        }
        let (_d, mut l) = lib();
        let t = transcript(&["x", "y"]);
        index_transcript(&mut l, "c1", &t, None, &HashEmbedder).unwrap();
        assert_eq!(
            index_transcript(&mut l, "c1", &t, None, &Other).unwrap(),
            IndexOutcome::Indexed { chunks: 1 }
        );
        assert_eq!(l.ask_docs().unwrap()[0].model, "other");
    }

    #[test]
    fn an_empty_transcript_is_recorded_with_no_chunks() {
        let (_d, mut l) = lib();
        let out = index_transcript(&mut l, "c1", &transcript(&[]), None, &HashEmbedder).unwrap();
        assert_eq!(out, IndexOutcome::Indexed { chunks: 0 });
        assert_eq!(l.ask_docs().unwrap()[0].chunks, 0);
    }
}
