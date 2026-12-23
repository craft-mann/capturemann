//! The answer to a question (ASK-2): the retrieved chunks go to the text model with the rule
//! "answer only from these excerpts, cite each statement"; every citation is then checked with
//! the ported `wm-answer` rules ([`super::answer::verify_ranked`]). A statement whose citation
//! names a chunk that was not given, or whose words are not supported by the chunk, is dropped
//! and counted. When nothing survives the answer is **"Not found in your recordings"** with the
//! nearest recordings listed, never a guess.

use std::collections::HashMap;

use cm_core::{CmError, TICKS_PER_SECOND};
use serde::Serialize;
use serde_json::json;

use super::answer::{
    build_messages, build_relevance_messages, check_passes, split_sentences, verify_ranked,
    without_markers, Lexical, Scorer, Status, NOT_FOUND,
};
use super::retrieve::Candidate;
use super::PassageRef;
use crate::text_model::{JsonRequest, Message, TextModel};

/// The text of a not-found answer.
pub const NOT_FOUND_TEXT: &str = "Not found in your recordings";
/// Share of a statement's content words a chunk must hold for the statement to be kept. A
/// starting value, to be set from the measurements the spec asks for before shipping.
pub const SUPPORT_THRESHOLD: f32 = 0.5;
const MAX_REPLY_TOKENS: u32 = 900;

/// One citation of an answer: the moment in a recording and the words it rests on.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AskCitation {
    pub n: usize,
    pub capture_id: String,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    /// The words of the transcript the statement rests on.
    pub quote: String,
}

/// A recording that came closest, shown when nothing answers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Nearest {
    pub capture_id: String,
    pub title: String,
    pub start_ms: i64,
}

/// What `ask_library` returns.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AskAnswer {
    pub answer: String,
    pub citations: Vec<AskCitation>,
    /// Statements removed because their citation failed.
    pub dropped: usize,
    pub found: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nearest: Vec<Nearest>,
}

fn ms(ticks: i64) -> i64 {
    ticks * 1000 / TICKS_PER_SECOND
}

fn clock(ms: i64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn passage(c: &Candidate, title: &str) -> PassageRef {
    let (a, b) = (ms(c.row.chunk.start_ticks), ms(c.row.chunk.end_ticks));
    let who = if c.row.chunk.speakers.is_empty() {
        String::new()
    } else {
        format!(" · {}", c.row.chunk.speakers.join(", "))
    };
    PassageRef {
        id: format!("{}:{}", c.row.capture_id, c.row.chunk.idx),
        file_id: c.row.capture_id.clone(),
        path: title.to_owned(),
        file_sha256: String::new(),
        page: None,
        section: Some(format!("{} to {}{who}", clock(a), clock(b))),
        char_start: 0,
        char_end: c.row.chunk.text.chars().count(),
        text: c.row.chunk.text.clone(),
        recognised: true,
    }
}

fn not_found(
    candidates: &[Candidate],
    titles: &HashMap<String, String>,
    dropped: usize,
) -> AskAnswer {
    let mut nearest: Vec<Nearest> = Vec::new();
    for c in candidates {
        if nearest.iter().all(|n| n.capture_id != c.row.capture_id) && nearest.len() < 3 {
            nearest.push(Nearest {
                capture_id: c.row.capture_id.clone(),
                title: titles.get(&c.row.capture_id).cloned().unwrap_or_default(),
                start_ms: ms(c.row.chunk.start_ticks),
            });
        }
    }
    AskAnswer {
        answer: NOT_FOUND_TEXT.into(),
        citations: Vec::new(),
        dropped,
        found: false,
        nearest,
    }
}

/// A small model often writes a correct sentence and forgets its `[n]`. A sentence with **no
/// marker at all** gets the number of the passage that supports it best, when that support
/// reaches [`SUPPORT_THRESHOLD`] (the same word check the verification uses, so nothing becomes
/// easier to cite than a marked sentence). A sentence with a marker, valid or not, is left as it
/// is: a citation of a passage that was not given is still removed (ASK-2.AC5).
fn attach_missing_markers(reply: &str, passages: &[PassageRef]) -> String {
    let sentences = split_sentences(reply, passages.len());
    let multiline = reply.trim().contains('\n');
    let fixed: Vec<String> = sentences
        .into_iter()
        .map(|s| {
            let has_marker = without_markers(&s.text).len() != s.text.len();
            if has_marker || s.text.contains(NOT_FOUND) {
                return s.text;
            }
            let best = passages
                .iter()
                .enumerate()
                .map(|(i, p)| (i + 1, Lexical.support(&s.text, &p.text)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((n, sc)) if sc >= SUPPORT_THRESHOLD => format!("{} [{n}]", s.text),
                _ => s.text,
            }
        })
        .collect();
    fixed.join(if multiline { "\n" } else { " " })
}

/// One more question to the model: does the checked answer give what was asked? Only a clear NO
/// removes it; a failed call or an unclear reply keeps the answer (the check never invents a
/// rejection from noise, as [`check_passes`]).
fn answers_the_question(
    model: &dyn TextModel,
    question: &str,
    text: &str,
    cites: &[crate::ask::answer::Citation],
    passages: &[PassageRef],
) -> bool {
    let cited: Vec<(usize, &PassageRef)> = cites
        .iter()
        .filter_map(|c| {
            passages
                .iter()
                .find(|p| p.id == c.passage_id)
                .map(|p| (c.n, p))
        })
        .collect();
    let mut msgs = build_relevance_messages(question, text, &cited);
    let system = msgs.remove(0).1;
    let mut req = JsonRequest::new(
        String::new(),
        json!({
            "type": "object",
            "properties": { "verdict": { "type": "string", "enum": ["YES", "NO"] } },
            "required": ["verdict"],
            "additionalProperties": false
        }),
    );
    req.system = Some(system);
    req.messages = msgs
        .into_iter()
        .map(|(_, content)| Message {
            role: "user",
            content,
        })
        .collect();
    req.schema_name = "ask_relevance".into();
    req.max_tokens = 48;
    let res = model.complete_json(&req);
    match res {
        Ok(r) => r.value["verdict"].as_str().is_none_or(check_passes),
        Err(_) => true,
    }
}

/// Asks `model` and checks what it says. `candidates` come from [`super::retrieve::rank`];
/// `titles` maps capture ids to their titles. With no candidates the model is not called.
pub fn answer(
    model: &dyn TextModel,
    question: &str,
    candidates: &[Candidate],
    titles: &HashMap<String, String>,
) -> Result<AskAnswer, CmError> {
    if candidates.is_empty() {
        return Ok(not_found(candidates, titles, 0));
    }
    let passages: Vec<PassageRef> = candidates
        .iter()
        .map(|c| {
            passage(
                c,
                titles
                    .get(&c.row.capture_id)
                    .map_or("Recording", String::as_str),
            )
        })
        .collect();
    let mut msgs = build_messages(question, &passages, &[]);
    let system = msgs.remove(0).1;
    let mut req = JsonRequest::new(
        String::new(),
        json!({
            "type": "object",
            "properties": { "answer": { "type": "string" } },
            "required": ["answer"],
            "additionalProperties": false
        }),
    );
    req.system = Some(system);
    req.messages = msgs
        .into_iter()
        .map(|(role, content)| Message {
            role: if role == "assistant" {
                "assistant"
            } else {
                "user"
            },
            content,
        })
        .collect();
    req.schema_name = "ask_answer".into();
    req.max_tokens = MAX_REPLY_TOKENS;
    let reply = model
        .complete_json(&req)
        .map_err(|e| e.into_cm_error("ask-answer"))?;
    let text = reply.value["answer"].as_str().unwrap_or_default();
    let text = attach_missing_markers(text, &passages);
    let v = verify_ranked(
        question,
        &text,
        &passages,
        &[],
        &Lexical,
        SUPPORT_THRESHOLD,
        true,
    );
    if v.status == Status::NotFound || v.text.trim().is_empty() || v.citations.is_empty() {
        return Ok(not_found(candidates, titles, v.removed_sentences));
    }
    if !answers_the_question(model, question, &v.text, &v.citations, &passages) {
        return Ok(not_found(candidates, titles, v.removed_sentences + 1));
    }
    let citations = v
        .citations
        .iter()
        .filter_map(|c| {
            let i = passages.iter().position(|p| p.id == c.passage_id)?;
            let (p, cand) = (&passages[i], &candidates[i]);
            let quote: String = p
                .text
                .chars()
                .skip(c.span_start)
                .take(c.span_end.saturating_sub(c.span_start))
                .collect();
            Some(AskCitation {
                n: c.n,
                capture_id: cand.row.capture_id.clone(),
                title: p.path.clone(),
                start_ms: ms(cand.row.chunk.start_ticks),
                end_ms: ms(cand.row.chunk.end_ticks),
                speaker: cand.row.chunk.speakers.first().cloned(),
                quote,
            })
        })
        .collect();
    Ok(AskAnswer {
        answer: v.text,
        citations,
        dropped: v.removed_sentences,
        found: true,
        nearest: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_model::{JsonReply, TextModelError};
    use cm_library::ask_store::{ChunkRow, StoredChunk};
    use std::sync::Mutex;

    struct Says(Mutex<String>, Mutex<usize>);
    impl Says {
        fn new(s: &str) -> Says {
            Says(Mutex::new(s.into()), Mutex::new(0))
        }
    }
    impl TextModel for Says {
        fn complete_json(&self, _: &JsonRequest) -> Result<JsonReply, TextModelError> {
            *self.1.lock().unwrap() += 1;
            Ok(JsonReply {
                value: json!({ "answer": *self.0.lock().unwrap() }),
                attempts: 1,
            })
        }
    }

    fn cand(id: &str, idx: usize, text: &str) -> Candidate {
        Candidate {
            row: ChunkRow {
                capture_id: id.into(),
                chunk: StoredChunk {
                    idx,
                    start_ticks: 120_000 * 65,
                    end_ticks: 120_000 * 95,
                    text: text.into(),
                    speakers: vec!["Linh".into()],
                    vector: vec![1.0],
                },
            },
            cosine: 0.9,
            lexical: 3.0,
            shared_words: 3,
        }
    }

    fn titles() -> HashMap<String, String> {
        [("r1".to_string(), "Pricing call".to_string())].into()
    }

    const CHUNK: &str = "we agreed to raise the price of the pro plan by ten percent next month";

    /// Says the same supported answer, and `verdict` to the relevance question.
    struct Judge(&'static str);
    impl TextModel for Judge {
        fn complete_json(&self, _: &JsonRequest) -> Result<JsonReply, TextModelError> {
            Ok(JsonReply {
                value: json!({
                    "answer": "They agreed to raise the price of the pro plan by ten percent [1].",
                    "verdict": self.0
                }),
                attempts: 1,
            })
        }
    }

    #[test]
    fn a_supported_answer_to_another_question_is_removed_by_the_relevance_check() {
        let c = [cand("r1", 0, CHUNK)];
        let no = answer(&Judge("NO"), "who is the ceo", &c, &titles()).unwrap();
        assert!(!no.found);
        assert_eq!(no.answer, NOT_FOUND_TEXT);
        assert_eq!(no.dropped, 1);
        let yes = answer(&Judge("YES"), "what did we decide", &c, &titles()).unwrap();
        assert!(yes.found);
    }

    #[test]
    fn a_supported_cited_statement_is_kept_with_its_moment_and_quote() {
        let m = Says::new("They agreed to raise the price of the pro plan by ten percent [1].");
        let a = answer(
            &m,
            "what did we decide about pricing",
            &[cand("r1", 0, CHUNK)],
            &titles(),
        )
        .unwrap();
        assert!(a.found);
        assert_eq!(a.dropped, 0);
        assert_eq!(a.citations.len(), 1);
        let c = &a.citations[0];
        assert_eq!(
            (c.capture_id.as_str(), c.start_ms, c.end_ms),
            ("r1", 65_000, 95_000)
        );
        assert_eq!(c.title, "Pricing call");
        assert_eq!(c.speaker.as_deref(), Some("Linh"));
        // AC3: the quoted words are in the transcript.
        assert!(CHUNK.contains(c.quote.trim()), "{:?}", c.quote);
    }

    #[test]
    fn a_citation_of_a_chunk_that_was_not_given_is_dropped_and_counted() {
        // AC5
        let m = Says::new("They agreed to raise the price of the pro plan by ten percent [7].");
        let a = answer(
            &m,
            "what did we decide about pricing",
            &[cand("r1", 0, CHUNK)],
            &titles(),
        )
        .unwrap();
        assert!(!a.found);
        assert_eq!(a.answer, NOT_FOUND_TEXT);
        assert!(a.dropped >= 1);
    }

    #[test]
    fn words_the_chunk_does_not_support_are_dropped() {
        // AC5
        let m = Says::new("The company will open a new office in Berlin next spring [1].");
        let a = answer(
            &m,
            "what did we decide about pricing",
            &[cand("r1", 0, CHUNK)],
            &titles(),
        )
        .unwrap();
        assert!(!a.found);
        assert_eq!(a.dropped, 1);
        assert_eq!(a.nearest.len(), 1);
        assert_eq!(a.nearest[0].title, "Pricing call");
    }

    #[test]
    fn a_supported_sentence_without_a_marker_gets_its_passage() {
        let m = Says::new("They agreed to raise the price of the pro plan by ten percent.");
        let a = answer(
            &m,
            "what did we decide about pricing",
            &[cand("r1", 0, CHUNK)],
            &titles(),
        )
        .unwrap();
        assert!(a.found);
        assert_eq!(a.citations.len(), 1);
        assert!(a.answer.contains("[1]"));
    }

    #[test]
    fn an_unsupported_sentence_without_a_marker_is_still_dropped() {
        let m = Says::new("The company will open a new office in Berlin next spring.");
        let a = answer(
            &m,
            "what did we decide about pricing",
            &[cand("r1", 0, CHUNK)],
            &titles(),
        )
        .unwrap();
        assert!(!a.found);
        assert_eq!(a.dropped, 1);
    }

    #[test]
    fn no_candidates_means_not_found_and_the_model_is_not_called() {
        // AC4
        let m = Says::new("anything [1]");
        let a = answer(&m, "q", &[], &titles()).unwrap();
        assert!(!a.found);
        assert_eq!(a.answer, NOT_FOUND_TEXT);
        assert_eq!(*m.1.lock().unwrap(), 0);
    }

    #[test]
    fn the_model_saying_not_found_is_not_found() {
        let m = Says::new("NOT_FOUND");
        let a = answer(&m, "q", &[cand("r1", 0, CHUNK)], &titles()).unwrap();
        assert!(!a.found);
        assert_eq!(a.nearest.len(), 1);
    }
}
