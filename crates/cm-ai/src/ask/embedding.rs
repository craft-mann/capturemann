//! The embedding model of Ask your recordings (ASK-1): its catalogue
//! (`data/embedding_models.json`, the text-model catalogue's shape and rules) and its own store
//! folder `<config dir>/ai/embedding`. Nothing is downloaded unless an action asks.

use std::path::{Path, PathBuf};

use cm_core::CmError;

use crate::model::ModelStore;
use crate::text_model::store::{TextCatalog, TextModelStore};

/// Environment variable naming a catalogue file that replaces the built-in embedding list.
pub const ENV_EMBEDDING_CATALOG: &str = "CAPTUREMANN_EMBEDDING_CATALOG";

const BUILTIN: &str = include_str!("../../data/embedding_models.json");

/// The built-in list.
pub fn builtin_catalog() -> TextCatalog {
    TextCatalog::parse(BUILTIN).unwrap_or(TextCatalog { models: Vec::new() })
}

/// `<config dir>/ai/embedding`.
pub fn default_root() -> PathBuf {
    ModelStore::default_root().join("embedding")
}

/// Opens the embedding store at `root`: the built-in catalogue, or a replacement named by
/// [`ENV_EMBEDDING_CATALOG`] or `<root>/catalog.json`. The second value says why an override was
/// not used.
pub fn open(root: impl Into<PathBuf>) -> (TextModelStore, Option<String>) {
    let root: PathBuf = root.into();
    let path = std::env::var_os(ENV_EMBEDDING_CATALOG)
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| Some(root.join("catalog.json")).filter(|p| p.is_file()));
    let Some(path) = path else {
        return (TextModelStore::with_catalog(root, builtin_catalog()), None);
    };
    match load_override(&path) {
        Ok(c) => (TextModelStore::with_catalog(root, c), None),
        Err(e) => (
            TextModelStore::with_catalog(root, builtin_catalog()),
            Some(format!("{}: {e}; using the built-in list", path.display())),
        ),
    }
}

fn load_override(path: &Path) -> Result<TextCatalog, CmError> {
    let t = std::fs::read_to_string(path).map_err(|e| CmError::invalid_input(e.to_string()))?;
    TextCatalog::parse(&t)
}

/// The message when no embedding model is installed.
pub fn no_embedding_model() -> CmError {
    CmError::invalid_input(
        "The search model for Ask your recordings is not downloaded. Open Settings -> AI models to download it.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalogue_parses_and_pins_bge_m3() {
        let c = builtin_catalog();
        assert_eq!(c.models.len(), 1);
        let m = &c.models[0];
        assert_eq!(m.base.id, "bge-m3-q8");
        assert_eq!(m.license, "MIT");
        assert!(m.recommended);
        assert_eq!(m.base.bytes, 634_553_760);
        assert!(m
            .base
            .url
            .contains("9eba04c5d75ba5a1595e45de734d36bef4e5cb98"));
    }

    #[test]
    fn an_empty_store_lists_the_model_as_not_installed_and_resolve_fails() {
        let d = tempfile::tempdir().unwrap();
        let (s, w) = open(d.path());
        assert!(w.is_none());
        let l = s.list();
        assert_eq!(l.models.len(), 1);
        assert!(!s.is_installed("bge-m3-q8"));
        assert!(s.resolve(None).is_err());
    }
}

// ---------------------------------------------------------------------------------------------
// The embedder: texts in, vectors out.
// ---------------------------------------------------------------------------------------------

use std::sync::Arc;

use crate::text_model::engine::{EngineSpec, TextEngine};
use crate::text_model::{ErrorKind, HttpTextModel, TextModelError};

/// Texts per request to the helper.
pub const BATCH: usize = 16;

/// Turns texts into vectors (all of the same length). The real one is [`EngineEmbedder`]; tests
/// use [`HashEmbedder`].
pub trait Embedder: Send + Sync {
    /// One vector per text, in order.
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, TextModelError>;
    /// The id of the model (stored with the vectors; a change rebuilds the index).
    fn model_id(&self) -> String;
}

/// The built-in engine in `--embedding` mode ([`EngineSpec::embedding`]), on its own
/// `EngineManager` so the answer model keeps its own helper.
pub struct EngineEmbedder {
    engine: Arc<dyn TextEngine>,
    spec: EngineSpec,
    timeout_s: u64,
}

impl EngineEmbedder {
    pub fn new(engine: Arc<dyn TextEngine>, mut spec: EngineSpec, timeout_s: u64) -> Self {
        spec.embedding = true;
        EngineEmbedder {
            engine,
            spec,
            timeout_s,
        }
    }

    fn once(&self, batch: &[String]) -> Result<Vec<Vec<f32>>, TextModelError> {
        let base = self.engine.acquire(&self.spec)?;
        let http = HttpTextModel::new(base, self.spec.model_id.clone(), self.timeout_s);
        let r = http.embed(batch);
        self.engine.release();
        r
    }
}

impl Embedder for EngineEmbedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, TextModelError> {
        let mut out = Vec::with_capacity(texts.len());
        for batch in texts.chunks(BATCH) {
            let v = match self.once(batch) {
                // The helper died since the last request: `acquire` starts it again, once.
                Err(e) if e.kind == ErrorKind::Unreachable => self.once(batch)?,
                other => other?,
            };
            out.extend(v);
        }
        Ok(out)
    }

    fn model_id(&self) -> String {
        self.spec.model_id.clone()
    }
}

/// A scripted embedder for tests: hashes each lowercase word into one of 64 slots, so texts that
/// share words are close and others are not. Needs no model.
pub struct HashEmbedder;

impl Embedder for HashEmbedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, TextModelError> {
        Ok(texts
            .iter()
            .map(|t| {
                let mut v = vec![0.0f32; 64];
                for w in t
                    .to_lowercase()
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| !w.is_empty())
                {
                    let h = w
                        .bytes()
                        .fold(5381u32, |h, b| h.wrapping_mul(33) ^ u32::from(b));
                    v[(h % 64) as usize] += 1.0;
                }
                v
            })
            .collect())
    }

    fn model_id(&self) -> String {
        "hash-test".into()
    }
}

#[cfg(test)]
mod embedder_tests {
    use super::*;
    use crate::ask::vector::cosine;

    #[test]
    fn hash_embedder_puts_shared_words_close() {
        let e = HashEmbedder;
        let v = e
            .embed(&[
                "pricing for the new plan".into(),
                "the new pricing plan".into(),
                "weather in hanoi today".into(),
            ])
            .unwrap();
        assert!(cosine(&v[0], &v[1]) > cosine(&v[0], &v[2]));
        assert!(v.iter().all(|x| x.len() == 64));
    }
}
