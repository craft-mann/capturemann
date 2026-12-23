//! Measurement of Ask your recordings on real models (ASK, 0.4.1): the reference transcripts of
//! the audio-gate sets are cut into chunks, embedded with bge-m3, and a hand-written question set
//! (`tests/data/ask-eval/questions.json`) is asked. Prints recall@1/3, the share of answers whose
//! citations hold the answer, "not found" for off-topic and false-premise questions, timings and
//! the memory of the helper processes. Never downloads. Run:
//!
//! `CM_LLAMA_SERVER=<llama-server> CM_ASK_EMBED_MODEL=<bge-m3 gguf> CM_ASK_TEXT_MODEL=<chat gguf>
//!  CM_ASK_EVAL_SETS=<gate sets dir> cargo test -p cm-ai --test real_ask_eval -- --ignored --nocapture`

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use cm_ai::ask::embedding::{Embedder, EngineEmbedder};
use cm_ai::ask::{respond, retrieve, vector};
use cm_ai::text_model::engine::{EmbeddedTextModel, EngineManager, EngineSpec, TextEngine};
use cm_ai::text_model::TextModelConfig;
use cm_library::ask_store::{ChunkRow, StoredChunk};

fn env(k: &str) -> Option<PathBuf> {
    std::env::var_os(k)
        .map(PathBuf::from)
        .filter(|p| p.exists())
}

/// Lines joined into chunks of about `target` words, never across two files.
fn chunk_file(id: &str, text: &str, target: usize) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut words = 0;
    let mut start = 0i64;
    for (i, line) in text.lines().enumerate() {
        let w = line.split_whitespace().count();
        if w == 0 {
            continue;
        }
        if words == 0 {
            start = i as i64;
        }
        cur.push_str(line.trim());
        cur.push('\n');
        words += w;
        if words >= target {
            out.push((std::mem::take(&mut cur), start));
            words = 0;
        }
    }
    if words >= 20 || (out.is_empty() && words > 0) {
        out.push((cur, start));
    }
    let _ = id;
    out
}

/// Peak resident memory (MB) of every `llama-server` process, sampled until `stop`.
fn sample_rss(stop: Arc<AtomicBool>, peak: Arc<AtomicU64>) {
    while !stop.load(Ordering::Relaxed) {
        if let Ok(o) = Command::new("ps").args(["-axo", "rss=,comm="]).output() {
            let total: u64 = String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| l.contains("llama-server"))
                .filter_map(|l| l.split_whitespace().next()?.parse::<u64>().ok())
                .sum();
            peak.fetch_max(total / 1024, Ordering::Relaxed);
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
}

#[test]
#[ignore = "needs llama-server, the two models and the gate sets"]
fn measure_ask_on_gate_transcripts() {
    let (Some(_), Some(embed_path), Some(text_path), Some(sets)) = (
        env("CM_LLAMA_SERVER"),
        env("CM_ASK_EMBED_MODEL"),
        env("CM_ASK_TEXT_MODEL"),
        env("CM_ASK_EVAL_SETS"),
    ) else {
        println!(
            "SKIPPED: set CM_LLAMA_SERVER, CM_ASK_EMBED_MODEL, CM_ASK_TEXT_MODEL, CM_ASK_EVAL_SETS"
        );
        return;
    };
    let qfile =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/ask-eval/questions.json");
    let qs: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(qfile).unwrap()).unwrap();
    let qs = qs["questions"].as_array().unwrap().clone();

    let stop = Arc::new(AtomicBool::new(false));
    let peak = Arc::new(AtomicU64::new(0));
    let sampler = {
        let (s, p) = (stop.clone(), peak.clone());
        std::thread::spawn(move || sample_rss(s, p))
    };

    // The corpus: every reference transcript of the sets named here is one "recording".
    let mut texts: Vec<(String, String)> = Vec::new();
    for set in ["en_primock", "en_ami", "vi_mix", "vi_fleurs"] {
        let mut files: Vec<_> = std::fs::read_dir(sets.join(set))
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                let n = p.file_name().unwrap().to_string_lossy().into_owned();
                n.ends_with(".txt") && !n.ends_with(".rttm.txt")
            })
            .collect();
        files.sort();
        for f in files {
            let id = f.file_stem().unwrap().to_string_lossy().into_owned();
            texts.push((id, std::fs::read_to_string(&f).unwrap()));
        }
    }
    let mut chunks: Vec<(String, String, i64)> = Vec::new(); // (capture id, text, start line)
    for (id, t) in &texts {
        for (c, start) in chunk_file(id, t, 110) {
            chunks.push((id.clone(), c, start));
        }
    }
    let words: usize = chunks.iter().map(|c| c.1.split_whitespace().count()).sum();
    println!(
        "corpus: {} recordings, {} chunks, {} words",
        texts.len(),
        chunks.len(),
        words
    );

    let log = std::env::temp_dir().join("cm-real-ask-eval");
    std::fs::create_dir_all(&log).unwrap();
    let embed_engine: Arc<dyn TextEngine> =
        EngineManager::system_with_idle(log.join("embed.log"), 300_000);
    let embedder = EngineEmbedder::new(
        embed_engine.clone(),
        EngineSpec {
            model_id: "bge-m3-q8".into(),
            model_path: embed_path,
            ram_mb: 900,
            context_tokens: 8192,
            embedding: true,
        },
        300,
    );
    let t = Instant::now();
    let inputs: Vec<String> = chunks.iter().map(|c| c.1.clone()).collect();
    let vecs = embedder.embed(&inputs).unwrap();
    let embed_secs = t.elapsed().as_secs_f64();
    println!(
        "index: {} chunks in {:.1} s (model load included) = {:.0} words/s; one hour of speech is about 9000 words = {:.0} s",
        chunks.len(),
        embed_secs,
        words as f64 / embed_secs,
        9000.0 / (words as f64 / embed_secs)
    );
    let rows: Vec<ChunkRow> = chunks
        .iter()
        .zip(vecs)
        .enumerate()
        .map(|(n, ((id, text, start), v))| ChunkRow {
            capture_id: id.clone(),
            chunk: StoredChunk {
                // unique per capture, as the indexer numbers them (a global counter is unique too)
                idx: n,
                start_ticks: start * 120_000,
                end_ticks: (start + 1) * 120_000,
                text: text.clone(),
                speakers: vec![],
                vector: vector::normalized(&v),
            },
        })
        .collect();
    let titles: HashMap<String, String> =
        texts.iter().map(|(i, _)| (i.clone(), i.clone())).collect();

    let text_engine: Arc<dyn TextEngine> =
        EngineManager::system_with_idle(log.join("text.log"), 300_000);
    let model = EmbeddedTextModel::new(
        text_engine.clone(),
        EngineSpec {
            model_id: "chat".into(),
            model_path: text_path,
            ram_mb: 0,
            context_tokens: 8192,
            embedding: false,
        },
        &TextModelConfig::default(),
    );

    #[derive(Default)]
    struct Tally {
        n: usize,
        r1: usize,
        r3: usize,
        answered: usize,
        some_cited: usize, // answered and at least one citation's chunk holds the key
        right_cited: usize, // answered and every citation's chunk holds the key
        some_dropped: usize,
        not_found: usize,
        first_secs: Vec<f64>,
    }
    let mut tally: HashMap<String, Tally> = HashMap::new();
    let mut top_cos: HashMap<String, Vec<f32>> = HashMap::new();
    for item in &qs {
        let q = item["q"].as_str().unwrap();
        let kind = item["kind"].as_str().unwrap();
        let lang = item["lang"].as_str().unwrap();
        let key = item["key"].as_str().map(str::to_lowercase);
        let group = format!("{lang}/{kind}");
        let t0 = Instant::now();
        let qv = vector::normalized(&embedder.embed(&[q.to_owned()]).unwrap()[0]);
        let cands = retrieve::rank(q, &qv, &rows, retrieve::TOP_K);
        let a = respond::answer(&model, q, &cands, &titles).unwrap();
        let secs = t0.elapsed().as_secs_f64();
        let tl = tally.entry(group.clone()).or_default();
        tl.n += 1;
        tl.first_secs.push(secs);
        if let Some(c) = cands.first() {
            top_cos.entry(group.clone()).or_default().push(c.cosine);
        }
        if a.dropped > 0 {
            tl.some_dropped += 1;
        }
        if !a.found {
            tl.not_found += 1;
        }
        let verdict: String;
        if let Some(k) = &key {
            // Where the first chunk that holds the answer stands: by cosine alone over the whole
            // library, and in the fused list.
            let mut by_cos: Vec<usize> = (0..rows.len()).collect();
            by_cos.sort_by(|&a, &b| {
                vector::cosine(&qv, &rows[b].chunk.vector)
                    .partial_cmp(&vector::cosine(&qv, &rows[a].chunk.vector))
                    .unwrap()
            });
            let pos_cos = by_cos
                .iter()
                .position(|&i| rows[i].chunk.text.to_lowercase().contains(k))
                .map(|p| p + 1);
            let pos_fused = cands
                .iter()
                .position(|c| c.row.chunk.text.to_lowercase().contains(k))
                .map(|p| p + 1);
            println!(
                "    rank of the answer chunk: cosine {pos_cos:?}, fused {pos_fused:?} of {}",
                cands.len()
            );
            let has = |c: &retrieve::Candidate| c.row.chunk.text.to_lowercase().contains(k);
            if cands.first().is_some_and(has) {
                tl.r1 += 1;
            }
            if cands.iter().take(3).any(has) {
                tl.r3 += 1;
            }
            if a.found {
                tl.answered += 1;
                let ok = !a.citations.is_empty()
                    && a.citations.iter().all(|c| {
                        rows.iter().any(|r| {
                            r.capture_id == c.capture_id
                                && r.chunk.start_ticks / 120 == c.start_ms
                                && r.chunk.text.to_lowercase().contains(k)
                        })
                    });
                if ok {
                    tl.right_cited += 1;
                }
                if a.citations.iter().any(|c| {
                    rows.iter().any(|r| {
                        r.capture_id == c.capture_id
                            && r.chunk.start_ticks / 120 == c.start_ms
                            && r.chunk.text.to_lowercase().contains(k)
                    })
                }) {
                    tl.some_cited += 1;
                }
                verdict = if ok {
                    "RIGHT".into()
                } else {
                    "CITES-WRONG".into()
                };
            } else {
                verdict = "NOT-FOUND (missed)".into();
            }
        } else {
            verdict = if a.found {
                "ANSWERED (should not)".into()
            } else {
                "not found (right)".into()
            };
        }
        println!(
            "[{group}] {verdict} ({secs:.1} s, dropped {}) Q: {q}\n    A: {}",
            a.dropped,
            a.answer.replace('\n', " ")
        );
    }

    println!("\n==== summary ====");
    let mut keys: Vec<_> = tally.keys().cloned().collect();
    keys.sort();
    for k in keys {
        let t = &tally[&k];
        let mut s = t.first_secs.clone();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = s[s.len() / 2];
        let cos = &top_cos[&k];
        let (lo, hi) = (
            cos.iter().cloned().fold(f32::MAX, f32::min),
            cos.iter().cloned().fold(f32::MIN, f32::max),
        );
        if k.ends_with("answerable") {
            println!(
                "{k}: n={} recall@1={:.2} recall@3={:.2} answered={:.2} some-citation-holds-answer={:.2} every-citation-holds={:.2} (of all) answers-with-a-drop={} top-cosine {lo:.2}..{hi:.2} median {med:.1}s",
                t.n,
                t.r1 as f64 / t.n as f64,
                t.r3 as f64 / t.n as f64,
                t.answered as f64 / t.n as f64,
                t.some_cited as f64 / t.n as f64,
                t.right_cited as f64 / t.n as f64,
                t.some_dropped
            );
        } else {
            println!(
                "{k}: n={} not-found={:.2} top-cosine {lo:.2}..{hi:.2} median {med:.1}s",
                t.n,
                t.not_found as f64 / t.n as f64
            );
        }
    }
    println!(
        "peak memory of llama-server processes while both were loaded: {} MB",
        peak.load(Ordering::Relaxed)
    );
    stop.store(true, Ordering::Relaxed);
    sampler.join().unwrap();
    embed_engine.stop();
    text_engine.stop();
}
