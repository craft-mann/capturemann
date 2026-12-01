//! Voice prints of speaker turns, for clustering experiments (0.3.9, part 3; not shipped).
//!
//! ```text
//! turn_prints --sets <dir with manifest.json> [--set <name>] [--clip <substring>] --sherpa <dir> --out <dir>
//!             [--wav <file> --id <name>] [--fine 0.6]
//! ```
//!
//! Per clip: the turns of the shipped setting (threshold 1.0, count unknown, no folding) and the
//! turns of an over-split run (`--fine`, default 0.6), each fine turn with its voice print
//! (CAM++, 16 kHz, the middle 6 s of turns of 0.7 s or more), as `<id>.prints.json`. A recording
//! with no manifest can be given with `--wav` and `--id`. The clustering itself is tried in
//! Python on these files; nothing is written to the repository.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use cm_ai::audio::decode_16k_mono;
use cm_ai::model::{Catalog, ModelStore};
use cm_ai::speaker_engine::{
    resolve_models, ClusterParams, SherpaEngine, TurnEngine, AUTO_THRESHOLD,
};
use serde_json::{json, Value};

fn option(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

/// The two speaker models, linked into a private store (the app's file names).
fn model_store(dir: &Path, models: &Path) -> ModelStore {
    let store = ModelStore::with_catalog(dir, Catalog::builtin());
    std::fs::create_dir_all(store.models_dir()).unwrap();
    for (id, names) in [
        (
            cm_ai::speaker_engine::SEGMENTATION_ID,
            &["pyannote-segmentation-3-0.onnx", "model.onnx"][..],
        ),
        (
            cm_ai::speaker_engine::EMBEDDING_ID,
            &[
                "campplus-sv-zh-en-16k-advanced.onnx",
                "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx",
            ][..],
        ),
    ] {
        let from = names
            .iter()
            .map(|n| models.join(n))
            .find(|p| p.is_file())
            .unwrap_or_else(|| panic!("none of {names:?} in {}", models.display()));
        let file = &store.catalog().get(id).unwrap().file;
        let to = store.models_dir().join(file);
        #[cfg(unix)]
        std::os::unix::fs::symlink(from.canonicalize().unwrap(), to).unwrap();
        #[cfg(not(unix))]
        std::fs::copy(from, to).map(drop).unwrap();
    }
    store
}

fn turns_json(t: &[cm_ai::speaker_engine::Turn]) -> Vec<Value> {
    t.iter()
        .map(|x| json!({"start": x.start, "end": x.end, "speaker": x.speaker}))
        .collect()
}

fn one(id: &str, wav: &Path, models_dir: &Path, fine: f32, out: &Path) {
    let samples = decode_16k_mono(wav).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let store = model_store(tmp.path(), models_dir);
    let models = resolve_models(&store).unwrap();
    let engine = SherpaEngine::default();
    let base = engine
        .run(
            &models,
            &samples,
            ClusterParams {
                num_clusters: None,
                threshold: AUTO_THRESHOLD,
            },
            &mut |_| true,
        )
        .unwrap();
    let fine_turns = engine
        .run(
            &models,
            &samples,
            ClusterParams {
                num_clusters: None,
                threshold: fine,
            },
            &mut |_| true,
        )
        .unwrap();
    let mut clips: Vec<&[f32]> = Vec::new();
    let mut keep = Vec::new();
    for (i, t) in fine_turns.iter().enumerate() {
        if t.end - t.start < 0.7 {
            continue;
        }
        let mid = (t.start + t.end) / 2.0;
        let half = ((t.end - t.start).min(6.0)) / 2.0;
        let a = ((mid - half) * 16_000.0) as usize;
        let b = (((mid + half) * 16_000.0) as usize).min(samples.len());
        clips.push(&samples[a..b]);
        keep.push(i);
    }
    let prints = engine.embed_all(&models, &clips).unwrap().unwrap();
    assert_eq!(prints.len(), keep.len(), "every turn got a print");
    let fine_json: Vec<Value> = keep
        .iter()
        .zip(&prints)
        .map(|(i, e)| {
            let t = &fine_turns[*i];
            json!({"start": t.start, "end": t.end, "speaker": t.speaker, "emb": e})
        })
        .collect();
    let doc = json!({"id": id, "audio_secs": samples.len() as f64 / 16000.0,
        "base": turns_json(&base), "fine_threshold": fine, "fine": fine_json,
        "fine_turns_total": fine_turns.len()});
    std::fs::create_dir_all(out).unwrap();
    std::fs::write(out.join(format!("{id}.prints.json")), doc.to_string()).unwrap();
    eprintln!(
        "{id}: base {} turns, fine {} turns, {} prints",
        base.len(),
        fine_turns.len(),
        prints.len()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let models = std::path::PathBuf::from(option(&args, "--sherpa").expect("--sherpa"));
    let out = std::path::PathBuf::from(option(&args, "--out").expect("--out"));
    let fine: f32 = option(&args, "--fine").map_or(0.6, |v| v.parse().unwrap());
    if let (Some(wav), Some(id)) = (option(&args, "--wav"), option(&args, "--id")) {
        one(&id, Path::new(&wav), &models, fine, &out);
        return;
    }
    let sets = std::path::PathBuf::from(option(&args, "--sets").expect("--sets"));
    let set = option(&args, "--set");
    let sub = option(&args, "--clip");
    let m: Value =
        serde_json::from_str(&std::fs::read_to_string(sets.join("manifest.json")).unwrap())
            .unwrap();
    for c in m["clips"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        if set.as_deref().is_some_and(|s| c["set"] != s)
            || sub.as_deref().is_some_and(|s| !id.contains(s))
        {
            continue;
        }
        if c["rttm"].is_null() {
            continue;
        }
        one(
            id,
            &sets.join(c["wav"].as_str().unwrap()),
            &models,
            fine,
            &out,
        );
    }
}
