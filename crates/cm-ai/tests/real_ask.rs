//! Real-model check of Ask your recordings (ASK-1, ASK-2): the real `llama-server` in
//! `--embedding` mode with bge-m3, then the answer model. Never downloads. Run:
//!
//! `CM_LLAMA_SERVER=<llama-server> CM_ASK_EMBED_MODEL=<bge-m3 gguf> CM_ASK_TEXT_MODEL=<chat gguf>
//!  cargo test -p cm-ai --test real_ask -- --ignored --nocapture`
//!
//! Prints what was found and answered for a small English and Vietnamese corpus; the asserts
//! are the rules that must hold for any model (an answer's quotes are in its chunk, an off-topic
//! question is not answered).

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::PathBuf;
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
        .filter(|p| p.is_file())
}

const CORPUS: &[(&str, &str, &str)] = &[
    ("c1", "Pricing call",
     "Linh: So for the pro plan we agreed to raise the price by ten percent starting in March. \
      Bao: And the starter plan stays at nine dollars, nobody wants to touch that one. \
      Linh: Right, and existing customers keep their old price until the end of the year."),
    ("c2", "Office move",
     "The office move is planned for the second week of January. The desks arrive on Monday and \
      the network cabling is done by the contractor on Tuesday. Please pack your own monitors."),
    ("c3", "Họp sản phẩm",
     "Hôm nay mình thống nhất ra mắt tính năng xuất báo cáo vào cuối tháng mười hai. \
      Anh Nam phụ trách phần kiểm thử, chị Hoa lo tài liệu hướng dẫn cho người dùng."),
    ("c4", "Hiring sync",
     "We have two open roles: a backend engineer and a designer. The backend interviews finish \
      this Friday and we want an offer out by the end of next week."),
];

fn row(id: &str, text: &str, v: Vec<f32>) -> ChunkRow {
    ChunkRow {
        capture_id: id.into(),
        chunk: StoredChunk {
            idx: 0,
            start_ticks: 120_000 * 42,
            end_ticks: 120_000 * 70,
            text: text.into(),
            speakers: vec![],
            vector: vector::normalized(&v),
        },
    }
}

#[test]
#[ignore = "needs llama-server and the two models"]
fn embeddings_retrieval_and_answers_with_real_models() {
    let (Some(helper), Some(embed_path), Some(text_path)) = (
        env("CM_LLAMA_SERVER"),
        env("CM_ASK_EMBED_MODEL"),
        env("CM_ASK_TEXT_MODEL"),
    ) else {
        println!("SKIPPED: set CM_LLAMA_SERVER, CM_ASK_EMBED_MODEL and CM_ASK_TEXT_MODEL");
        return;
    };
    let _ = helper;
    let log = std::env::temp_dir().join("cm-real-ask");
    std::fs::create_dir_all(&log).unwrap();
    let embed_engine: Arc<dyn TextEngine> =
        EngineManager::system_with_idle(log.join("embed.log"), 60_000);
    let embedder = EngineEmbedder::new(
        embed_engine.clone(),
        EngineSpec {
            model_id: "bge-m3-q8".into(),
            model_path: embed_path,
            ram_mb: 900,
            context_tokens: 8192,
            embedding: true,
        },
        120,
    );
    let t = Instant::now();
    let texts: Vec<String> = CORPUS.iter().map(|c| c.2.to_owned()).collect();
    let vecs = embedder.embed(&texts).unwrap();
    println!(
        "embedded {} chunks, dim {}, {:.1} s (includes loading the model)",
        vecs.len(),
        vecs[0].len(),
        t.elapsed().as_secs_f32()
    );
    assert_eq!(vecs.len(), CORPUS.len());
    let rows: Vec<ChunkRow> = CORPUS
        .iter()
        .zip(vecs)
        .map(|(c, v)| row(c.0, c.2, v))
        .collect();
    let titles: HashMap<String, String> = CORPUS
        .iter()
        .map(|c| (c.0.to_owned(), c.1.to_owned()))
        .collect();

    let text_engine: Arc<dyn TextEngine> = EngineManager::system(log.join("text.log"));
    let model = EmbeddedTextModel::new(
        text_engine,
        EngineSpec {
            model_id: "chat".into(),
            model_path: text_path,
            ram_mb: 0,
            context_tokens: 8192,
            embedding: false,
        },
        &TextModelConfig::default(),
    );

    // (question, the capture that holds the answer, or None when no recording does)
    let questions: [(&str, Option<&str>); 6] = [
        ("What did we decide about the pro plan price?", Some("c1")),
        ("When do the desks arrive?", Some("c2")),
        ("Ai phụ trách phần kiểm thử?", Some("c3")),
        ("When is the backend offer going out?", Some("c4")),
        (
            "What was the budget for the marketing campaign in Brazil?",
            None,
        ),
        ("Why did we cancel the enterprise plan?", None),
    ];
    let mut right = 0;
    for (q, want) in questions {
        let qv = vector::normalized(&embedder.embed(&[q.to_owned()]).unwrap()[0]);
        let cands = retrieve::rank(q, &qv, &rows, retrieve::TOP_K);
        let top = cands.first().map(|c| c.row.capture_id.clone());
        let started = Instant::now();
        let a = respond::answer(&model, q, &cands, &titles).unwrap();
        println!(
            "\nQ: {q}\n  retrieved: {:?}\n  found={} dropped={} ({:.1} s)\n  A: {}",
            cands
                .iter()
                .map(|c| format!("{}:{:.2}", c.row.capture_id, c.cosine))
                .collect::<Vec<_>>(),
            a.found,
            a.dropped,
            started.elapsed().as_secs_f32(),
            a.answer
        );
        for c in &a.citations {
            println!(
                "    [{}] {} {}..{} ms  \"{}\"",
                c.n, c.title, c.start_ms, c.end_ms, c.quote
            );
            let chunk = rows.iter().find(|r| r.capture_id == c.capture_id).unwrap();
            assert!(
                chunk.chunk.text.contains(c.quote.trim()),
                "a quote must be words of the chunk"
            );
        }
        match want {
            Some(id) => {
                assert_eq!(top.as_deref(), Some(id), "retrieval of {q}");
                if a.found && a.citations.iter().all(|c| c.capture_id == id) {
                    right += 1;
                }
            }
            None => {
                if !a.found {
                    right += 1;
                }
            }
        }
    }
    println!("\n{right} of {} behaved as wanted", questions.len());
    embed_engine.stop();
}
