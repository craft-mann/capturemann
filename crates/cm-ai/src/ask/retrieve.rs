//! Finding the chunks that may answer a question (ASK-2): the nearest chunks by vector (cosine)
//! and the chunks that share the question's rarer words (IDF-weighted, no stopword list: a word
//! that is in most chunks weighs nothing), joined by reciprocal rank fusion. Pure.

use std::collections::{HashMap, HashSet};

use cm_library::ask_store::ChunkRow;

use super::vector::{cosine, rrf};

/// Chunks that go to the answer model.
pub const TOP_K: usize = 8;
/// ... as long as together they hold at most about this many words.
pub const MAX_WORDS: usize = 3000;
/// How many of each ranking enter the fusion.
const POOL: usize = 20;
/// Below this cosine a chunk is not a vector match. A starting value, to be set from the
/// measurements the spec asks for before shipping.
pub const MIN_COSINE: f32 = 0.35;

/// The IDF a question word needs to count as shared with a chunk (a word in under about a third
/// of the chunks).
const INFORMATIVE_IDF: f32 = 1.0;

/// A chunk with the numbers that ranked it.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub row: ChunkRow,
    pub cosine: f32,
    /// Sum of the IDF of the question words the chunk contains.
    pub lexical: f32,
    /// How many different question words the chunk contains.
    pub shared_words: usize,
}

/// Lowercase letters and digits, split on everything else; diacritics are kept (Vietnamese
/// words differ by them).
pub fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .map(str::to_owned)
        .collect()
}

/// The best candidates for a question, most relevant first. Empty when nothing is a match: no
/// chunk reaches [`MIN_COSINE`] and none shares two of the question's words.
pub fn rank(question: &str, qvec: &[f32], rows: &[ChunkRow], k: usize) -> Vec<Candidate> {
    if rows.is_empty() {
        return Vec::new();
    }
    let q_tokens: Vec<String> = {
        let mut seen = HashSet::new();
        tokens(question)
            .into_iter()
            .filter(|t| seen.insert(t.clone()))
            .collect()
    };
    let sets: Vec<HashSet<String>> = rows
        .iter()
        .map(|r| tokens(&r.chunk.text).into_iter().collect())
        .collect();
    let n = rows.len() as f32;
    let idf: HashMap<&str, f32> = q_tokens
        .iter()
        .map(|t| {
            let df = sets.iter().filter(|s| s.contains(t)).count() as f32;
            (t.as_str(), ((n + 1.0) / (df + 0.5)).ln().max(0.0))
        })
        .collect();
    let mut cands: Vec<Candidate> = rows
        .iter()
        .zip(&sets)
        .map(|(row, set)| {
            let mut lexical = 0.0;
            let mut shared = 0;
            for t in &q_tokens {
                if set.contains(t) {
                    let w = idf[t.as_str()];
                    lexical += w;
                    // A word found in most chunks ("the", "is", "của") says nothing: only words
                    // that tell chunks apart count as shared (no stopword list needed).
                    if w >= INFORMATIVE_IDF {
                        shared += 1;
                    }
                }
            }
            Candidate {
                row: row.clone(),
                cosine: cosine(qvec, &row.chunk.vector),
                lexical,
                shared_words: shared,
            }
        })
        .collect();
    let key = |c: &Candidate| (c.row.capture_id.clone(), c.row.chunk.idx);
    let mut by_cos: Vec<usize> = (0..cands.len()).collect();
    by_cos.sort_by(|&a, &b| cands[b].cosine.total_cmp(&cands[a].cosine).then(a.cmp(&b)));
    let mut by_lex: Vec<usize> = (0..cands.len())
        .filter(|&i| cands[i].lexical > 0.0)
        .collect();
    by_lex.sort_by(|&a, &b| {
        cands[b]
            .lexical
            .total_cmp(&cands[a].lexical)
            .then(a.cmp(&b))
    });
    let lists = [
        by_cos
            .iter()
            .take(POOL)
            .map(|&i| key(&cands[i]))
            .collect::<Vec<_>>(),
        by_lex
            .iter()
            .take(POOL)
            .map(|&i| key(&cands[i]))
            .collect::<Vec<_>>(),
    ];
    let fused = rrf(&lists);
    let mut out = Vec::new();
    let mut words = 0usize;
    for (id, _) in fused {
        let Some(pos) = cands.iter().position(|c| key(c) == id) else {
            continue;
        };
        let c = cands.swap_remove(pos);
        if c.cosine < MIN_COSINE && c.shared_words < 2 {
            continue;
        }
        let w = c.row.chunk.text.split_whitespace().count();
        if !out.is_empty() && words + w > MAX_WORDS {
            break;
        }
        words += w;
        out.push(c);
        if out.len() >= k {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::embedding::{Embedder, HashEmbedder};
    use cm_library::ask_store::StoredChunk;

    fn row(id: &str, idx: usize, text: &str) -> ChunkRow {
        let v = HashEmbedder.embed(&[text.to_owned()]).unwrap().remove(0);
        ChunkRow {
            capture_id: id.into(),
            chunk: StoredChunk {
                idx,
                start_ticks: idx as i64 * 1000,
                end_ticks: idx as i64 * 1000 + 900,
                text: text.into(),
                speakers: vec![],
                vector: crate::ask::vector::normalized(&v),
            },
        }
    }

    fn ask(q: &str, rows: &[ChunkRow]) -> Vec<Candidate> {
        let qv = crate::ask::vector::normalized(&HashEmbedder.embed(&[q.to_owned()]).unwrap()[0]);
        rank(q, &qv, rows, TOP_K)
    }

    #[test]
    fn the_chunk_that_states_the_answer_ranks_first() {
        let rows = vec![
            row("a", 0, "office move and new desks were discussed"),
            row(
                "b",
                0,
                "the pricing of the pro plan goes up by ten percent in march",
            ),
            row(
                "c",
                0,
                "lunch options near the station were discussed at length",
            ),
        ];
        let r = ask("what did we decide about the pro plan pricing", &rows);
        assert_eq!(r[0].row.capture_id, "b");
    }

    #[test]
    fn a_question_about_something_never_said_finds_nothing() {
        let rows = vec![
            row("a", 0, "we talked about the office move and the new desks"),
            row(
                "b",
                0,
                "lunch options near the station were discussed at length",
            ),
        ];
        assert!(ask("quarterly revenue forecast for submarines", &rows).is_empty());
    }

    #[test]
    fn a_word_in_every_chunk_weighs_nothing() {
        let rows = vec![
            row("a", 0, "the meeting started late"),
            row("b", 0, "the meeting covered the budget"),
            row("c", 0, "the meeting ended early"),
        ];
        let r = ask("the meeting budget", &rows);
        assert_eq!(r[0].row.capture_id, "b");
    }

    #[test]
    fn the_word_budget_and_k_limit_the_result() {
        let long = "pricing ".repeat(1900);
        let rows: Vec<ChunkRow> = (0..5).map(|i| row("a", i, &long)).collect();
        let r = ask("pricing", &rows);
        assert_eq!(r.len(), 1); // the second would pass 3000 words
        let many: Vec<ChunkRow> = (0..30)
            .map(|i| row("a", i, "pricing plan details"))
            .collect();
        assert!(ask("pricing plan", &many).len() <= TOP_K);
    }

    #[test]
    fn empty_index_and_vietnamese_tokens() {
        assert!(rank("x", &[1.0], &[], TOP_K).is_empty());
        assert_eq!(tokens("Giá của gói Pro"), vec!["giá", "của", "gói", "pro"]);
    }
}
