//! Prompt, citation parsing and the "cited or silent" rule (M4). Pure functions: the model and the
//! scorer are passed in, so every rule here is tested without an engine.
//!
//! The rule (spec 02, FR-ASK-03/04): every factual sentence carries `[n]` pointing at a retrieved
//! passage that supports it. Under strict citations a sentence that fails is removed; if nothing is
//! left, the answer is "not found". Uncited model text is never shown as an answer.

use super::PassageRef;
use serde::{Deserialize, Serialize};

/// What the model must reply, exactly, when the passages don't answer.
pub const NOT_FOUND: &str = "NOT_FOUND";

/// The language of the question decides the language of the answer (FR-ASK-09).
pub fn question_language(q: &str) -> &'static str {
    // Letters only Vietnamese uses, plus the tone marks on a few vowels.
    const VI: &str = "ăâđêôơưĂÂĐÊÔƠƯạảãấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ";
    if q.chars().any(|c| VI.contains(c)) {
        "Vietnamese"
    } else {
        "English"
    }
}

/// Whether a question asks for several matches ("which candidates...", "who...", "list every..."), so the
/// answer should be one match per line with its supporting detail. Other questions get the plain prompt: the
/// extra instruction changes how the model phrases single facts (it spelled out "25" as words).
pub fn wants_list(question: &str) -> bool {
    let lower = question.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let en = ["which", "who", "list", "every", "everyone"];
    let vi_phrases = [
        "liệt kê",
        "danh sách",
        "những ai",
        "người nào",
        "ứng viên nào",
    ];
    // "Any candidates strong in Python?" and "Are there contracts that renew in 2027?" ask for the matches too.
    // Only as openers: "tell anyone" or "is there any clause" in the middle of a question do not.
    let opens_with_any =
        words.first() == Some(&"any") || lower.trim_start().starts_with("are there");
    words.iter().any(|w| en.contains(w))
        || opens_with_any
        || (question_language(question) == "Vietnamese"
            && (words.first() == Some(&"ai") || vi_phrases.iter().any(|p| lower.contains(p))))
}

/// How a passage is named in the prompt and on its card: file name plus page or section.
pub fn label(p: &PassageRef) -> String {
    let name = std::path::Path::new(&p.path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&p.path);
    match (p.page, p.section.as_deref()) {
        (Some(pg), _) => format!("{name} · page {pg}"),
        (None, Some(s)) => format!("{name} · {s}"),
        _ => name.to_owned(),
    }
}

/// The chat messages for the answer model: instructions, numbered passages, the last turns, the question.
/// `history` holds earlier (question, answer) pairs, oldest first; only the last two are used.
pub fn build_messages(
    question: &str,
    passages: &[PassageRef],
    history: &[(String, String)],
) -> Vec<(String, String)> {
    let mut system = format!(
        "You answer only from the numbered passages. After every sentence that states a fact, \
add the number of the passage that supports it, like [2]. Passages can look alike: cite the \
one that itself states the fact, not one that only mentions the same words or figure. If the passages don't answer the \
question, reply exactly {NOT_FOUND}. Answer in {}. Be concise. /no_think\n\n",
        question_language(question)
    );
    if wants_list(question) {
        system.push_str(
            "Give each match its own line, with the detail from the passage that supports it.\n\n",
        );
    }
    for (i, p) in passages.iter().enumerate() {
        system.push_str(&format!("[{}] {}\n{}\n\n", i + 1, label(p), p.text));
    }
    let mut msgs = vec![("system".to_owned(), system)];
    for (q, a) in history.iter().rev().take(2).rev() {
        msgs.push(("user".to_owned(), q.clone()));
        msgs.push(("assistant".to_owned(), a.clone()));
    }
    msgs.push(("user".to_owned(), question.to_owned()));
    msgs
}

/// The messages for the final check of a verified answer: do the passages it cites really state every fact
/// the answer gives? The reply is YES or NO.
pub fn build_check_messages(
    question: &str,
    answer: &str,
    cited: &[(usize, &PassageRef)],
) -> Vec<(String, String)> {
    let mut user = String::from("Passages:\n");
    for (n, p) in cited {
        user.push_str(&format!("[{}] {}\n{}\n\n", n, label(p), p.text));
    }
    user.push_str(&format!(
        "Question: {question}\nAnswer: {}\n\nIs every fact in the answer stated in the passages above? \
Reply with exactly YES or NO.",
        without_markers(answer)
    ));
    vec![
        (
            "system".to_owned(),
            "You check answers against passages, strictly. Reply with exactly YES or NO. /no_think"
                .to_owned(),
        ),
        ("user".to_owned(), user),
    ]
}

/// The messages for the relevance check of a verified answer: does it give what the question asks
/// for? A supported sentence can still answer another question (a statement about a different
/// person, a "no information" remark that kept its marker). The reply is YES or NO.
pub fn build_relevance_messages(
    question: &str,
    answer: &str,
    cited: &[(usize, &PassageRef)],
) -> Vec<(String, String)> {
    let mut user = String::from("Passages:\n");
    for (n, p) in cited {
        user.push_str(&format!("[{}] {}\n{}\n\n", n, label(p), p.text));
    }
    user.push_str(&format!(
        "Question: {question}\nAnswer: {}\n\nDoes the answer give the specific thing the question \
asks for about the very subject it names, as stated in the passages? An answer that says the \
information is missing, or that is about something else, is NO. Reply with exactly YES or NO.",
        without_markers(answer)
    ));
    vec![
        (
            "system".to_owned(),
            "You check whether an answer really answers the question. Reply with exactly YES or NO. /no_think"
                .to_owned(),
        ),
        ("user".to_owned(), user),
    ]
}

/// True unless the checker said NO. An unclear reply keeps the answer: the check may only remove answers it
/// clearly rejects, never invent a rejection from noise.
pub fn check_passes(reply: &str) -> bool {
    !strip_thinking(reply)
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .to_uppercase()
        .starts_with("NO")
}

/// A sentence of the answer and the passage numbers it cites (valid ones only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    pub text: String,
    pub cites: Vec<usize>,
}

/// Remove `<think>…</think>` blocks (the model may still emit them) and trim.
pub fn strip_thinking(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("<think>") {
        out.push_str(&rest[..i]);
        match rest[i..].find("</think>") {
            Some(j) => rest = &rest[i + j + "</think>".len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// Cut text into sentences. A citation marker that lands after the full stop (". [2]") belongs to the
/// sentence before it. Newlines and list bullets also end a sentence.
pub fn split_sentences(text: &str, n_passages: usize) -> Vec<Sentence> {
    let mut raw: Vec<String> = vec![];
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        cur.push(c);
        let end_punct = matches!(c, '.' | '!' | '?' | '。');
        // A full stop inside a number or abbreviation ("3.5", "e.g.") does not end the sentence.
        let next = chars.get(i + 1).copied();
        let ends = (end_punct && next.is_none_or(|n| n.is_whitespace() || n == '[')) || c == '\n';
        if ends {
            // Take any citation markers that follow directly: ". [1][2]"
            let mut j = i + 1;
            loop {
                while j < chars.len() && chars[j] == ' ' {
                    j += 1;
                }
                if j < chars.len() && chars[j] == '[' {
                    if let Some(close) = chars[j..].iter().position(|&x| x == ']') {
                        let inner: String = chars[j + 1..j + close].iter().collect();
                        if inner.chars().all(|d| d.is_ascii_digit()) && !inner.is_empty() {
                            cur.push(' ');
                            cur.extend(&chars[j..=j + close]);
                            j += close + 1;
                            continue;
                        }
                    }
                }
                break;
            }
            raw.push(std::mem::take(&mut cur));
            i = j;
            continue;
        }
        i += 1;
    }
    if !cur.trim().is_empty() {
        raw.push(cur);
    }
    raw.into_iter()
        .map(|s| {
            s.trim()
                .trim_start_matches(['-', '*', '•'])
                .trim()
                .to_owned()
        })
        .filter(|s| s.chars().any(|c| c.is_alphanumeric()))
        .map(|s| {
            let cites = markers(&s, n_passages);
            Sentence { text: s, cites }
        })
        .collect()
}

/// Valid `[n]` markers in a sentence (1 to `n_passages`), in order, without repeats.
pub fn markers(s: &str, n_passages: usize) -> Vec<usize> {
    let mut out = vec![];
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '[' {
            if let Some(close) = b[i..].iter().position(|&x| x == ']') {
                let inner: String = b[i + 1..i + close].iter().collect();
                if let Ok(n) = inner.parse::<usize>() {
                    if (1..=n_passages).contains(&n) && !out.contains(&n) {
                        out.push(n);
                    }
                }
                i += close;
            }
        }
        i += 1;
    }
    out
}

/// Text without its `[n]` markers, for scoring.
pub fn without_markers(s: &str) -> String {
    let mut out = String::new();
    let mut depth_digits = false;
    let mut buf = String::new();
    for c in s.chars() {
        match (c, depth_digits) {
            ('[', false) => {
                depth_digits = true;
                buf.clear();
                buf.push(c);
            }
            (']', true) => {
                if buf[1..].chars().all(|d| d.is_ascii_digit()) {
                    // a marker: drop it
                } else {
                    out.push_str(&buf);
                    out.push(c);
                }
                depth_digits = false;
            }
            (_, true) => buf.push(c),
            (_, false) => out.push(c),
        }
    }
    if depth_digits {
        out.push_str(&buf); // an unclosed '[' is just text
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How well a passage supports a sentence, 0.0 to 1.0.
pub trait Scorer {
    fn support(&self, sentence: &str, passage: &str) -> f32;
}

/// Share of the sentence's content words that appear in the passage (diacritics and case ignored).
/// Cheap and exact for same-language answers; useless across languages, so the daemon combines it with
/// an embedding scorer.
pub struct Lexical;

fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ' | 'ẩ'
        | 'ẫ' | 'ậ' => 'a',
        'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => 'e',
        'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
        'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ' | 'ở'
        | 'ỡ' | 'ợ' => 'o',
        'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => 'u',
        'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
        'đ' => 'd',
        c => c,
    }
}

/// The numbers in a text ("75", "30", "2.5"), thousands separators removed.
/// `text` with its citation markers for `old` replaced by one marker for `new` ("... [2]. [3]" becomes "... [4].").
fn retarget(text: &str, old: &[usize], new: usize) -> String {
    let mut t = text.to_owned();
    for k in old {
        t = t.replace(&format!("[{k}]"), &format!("[{new}]"));
    }
    let one = format!("[{new}]");
    let dup = format!("{one} {one}");
    while t.contains(&dup) {
        t = t.replace(&dup, &one);
    }
    t.replace(&format!("{one}{one}"), &one)
}

fn figures(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut cur = String::new();
    for c in s.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || ((c == '.' || c == ',') && !cur.is_empty()) {
            cur.push(c);
        } else if !cur.is_empty() {
            let t = cur.trim_end_matches(['.', ',']).replace(',', "");
            if !t.is_empty() {
                out.push(t);
            }
            cur.clear();
        }
    }
    out
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .chars()
        .map(fold)
        .collect::<String>()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 2)
        .map(str::to_owned)
        .collect()
}

/// A short sentence (up to six content words) whose words all appear in the passage text: it is a quotation of
/// the passage, not a claim that needs interpreting. This is what a list item looks like ("Ted Pham",
/// "Python, SQL"), where a relevance model has nothing to judge but a bare name.
pub fn is_quotation(sentence: &str, passage: &str) -> bool {
    let s = words(&without_markers(sentence));
    if s.is_empty() || s.len() > 6 {
        return false;
    }
    let p = words(passage);
    s.iter().all(|w| p.contains(w))
}

impl Scorer for Lexical {
    fn support(&self, sentence: &str, passage: &str) -> f32 {
        let s = words(&without_markers(sentence));
        if s.is_empty() {
            return 0.0;
        }
        let p = words(passage);
        s.iter().filter(|w| p.contains(w)).count() as f32 / s.len() as f32
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Citation {
    /// The number shown in the answer: one for each passage and span, in order of appearance (two sentences
    /// resting on different places of the same passage have two numbers).
    pub n: usize,
    pub passage_id: String,
    /// The part of the passage the sentence rests on, as character offsets into the passage text.
    pub span_start: usize,
    pub span_end: usize,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Status {
    Complete,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verified {
    pub status: Status,
    /// Markdown with `[n]` markers; empty when not found.
    pub text: String,
    pub citations: Vec<Citation>,
    pub removed_sentences: usize,
}

/// The passage sentence that best matches `sentence`, as character offsets into the passage text.
pub fn best_span(sentence: &str, passage: &str) -> (usize, usize) {
    let chars: Vec<char> = passage.chars().collect();
    let mut best = (0, chars.len(), -1.0f32);
    let mut start = 0usize;
    let consider = |from: usize, to: usize, best: &mut (usize, usize, f32)| {
        let text: String = chars[from..to].iter().collect();
        if text.trim().is_empty() {
            return;
        }
        let s = Lexical.support(sentence, &text);
        // On a tie the shorter span wins: it points at the words more closely.
        if s > best.2 || (s == best.2 && to - from < best.1 - best.0) {
            *best = (from, to, s);
        }
    };
    for (i, &c) in chars.iter().enumerate() {
        // A sentence ends at a line break, or at . ! ? that is followed by whitespace or the end: the dots in
        // "0.3.9", "e.g." glued to a word, "3.14" or "a.b" do not end one.
        let ends = c == '\n'
            || (matches!(c, '.' | '!' | '?') && chars.get(i + 1).is_none_or(|n| n.is_whitespace()));
        // A list bullet starts a new one: recognised scans often have no other mark between list items.
        if matches!(c, '•' | '◦' | '▪' | '●') && i > start {
            consider(start, i, &mut best);
            start = i;
        }
        if ends {
            consider(start, i + 1, &mut best);
            start = i + 1;
        }
    }
    if start < chars.len() {
        consider(start, chars.len(), &mut best);
    }
    narrow_span(sentence, &chars, best.0, best.1)
}

/// A "sentence" longer than this many words (a form or a scan with no full stops) is narrowed to a window.
const SPAN_MAX_WORDS: usize = 45;
const SPAN_WINDOW_WORDS: usize = 30;

/// Marking a whole page because it has no full stops helps nobody: inside a very long span, mark the stretch
/// of `SPAN_WINDOW_WORDS` words that holds most of the sentence's words (the earliest on a tie).
fn narrow_span(sentence: &str, chars: &[char], from: usize, to: usize) -> (usize, usize) {
    let mut words: Vec<(usize, usize)> = vec![]; // char offsets of each whitespace-separated word
    let mut i = from;
    while i < to {
        while i < to && chars[i].is_whitespace() {
            i += 1;
        }
        let a = i;
        while i < to && !chars[i].is_whitespace() {
            i += 1;
        }
        if i > a {
            words.push((a, i));
        }
    }
    if words.len() <= SPAN_MAX_WORDS {
        return (from, to);
    }
    let mut best = (0usize, -1.0f32);
    for w in 0..=words.len() - SPAN_WINDOW_WORDS {
        let text: String = chars[words[w].0..words[w + SPAN_WINDOW_WORDS - 1].1]
            .iter()
            .collect();
        let sc = Lexical.support(sentence, &text);
        if sc > best.1 {
            best = (w, sc);
        }
    }
    (words[best.0].0, words[best.0 + SPAN_WINDOW_WORDS - 1].1)
}

/// How well passage `p` supports `sentence`. The plain passage text is judged first. Only when that falls short
/// is the sentence tried against what the model was actually shown, the file name as well as the text: a CV's
/// passages don't repeat the candidate's name, but the label ("Ted Pham - Senior Developer.docx") does, and
/// the model rightly answers with it. The second look can only rescue a sentence, never reject one.
pub fn support_score(scorer: &dyn Scorer, sentence: &str, p: &PassageRef, threshold: f32) -> f32 {
    let score = scorer.support(sentence, &p.text);
    if score >= threshold {
        return score;
    }
    let shown = format!("{}\n{}", label(p), p.text);
    if is_quotation(sentence, &shown) {
        1.0
    } else {
        score.max(scorer.support(sentence, &shown))
    }
}

/// Apply the rule. `reply` is the model's text, `passages` the numbered passages it was shown.
/// A sentence is kept only if it cites a valid passage and the best of its citations scores at least
/// `threshold`. With `strict` off, failing sentences stay but without a citation (the UI marks them).
pub fn verify(
    reply: &str,
    passages: &[PassageRef],
    scorer: &dyn Scorer,
    threshold: f32,
    strict: bool,
) -> Verified {
    verify_for_question("", reply, passages, scorer, threshold, strict)
}

/// Retargeting a citation scores every passage per sentence, so it is skipped for long answers (lists).
const RETARGET_MAX_SENTENCES: usize = 6;
/// The passage that supports a sentence must beat the one the model named by this much to replace it.
const RETARGET_MARGIN: f32 = 0.15;

/// Fewer content words than this and a sentence says too little to judge alone ("$75 [1].", "No [1].").
const TERSE_WORDS: usize = 4;

/// `verify`, knowing the question. A very short answer is scored together with the question it answers
/// ("Above what amount do I need a receipt? $75"), because on its own a bare number or "No" cannot be matched to
/// a passage and a correct, cited answer would be removed. Longer sentences are scored as they are, and the
/// citation is still checked against the passage, so nothing becomes easier to cite than before except these
/// fragments.
pub fn verify_for_question(
    question: &str,
    reply: &str,
    passages: &[PassageRef],
    scorer: &dyn Scorer,
    threshold: f32,
    strict: bool,
) -> Verified {
    verify_ranked(question, reply, passages, &[], scorer, threshold, strict)
}

/// A passage the model cited must have scored at least this much below the best passage against the question
/// (both scores from the reranker) before the citation is moved to the best passage.
const RANK_GAP: f32 = 0.4;
/// ... and the best passage must itself be a clear match for the question.
const RANK_TOP_MIN: f32 = 0.5;

/// `verify_for_question` with the reranker's score of each shown passage against the question (`question_scores`,
/// same order as `passages`; empty when there is no reranker). A model sometimes writes the right answer under
/// the number of a look-alike passage (the same figure in another section). The reranker read the question with
/// every passage; when it put the cited passage far below its top one, and the top one also supports the
/// sentence, the citation moves there.
pub fn verify_ranked(
    question: &str,
    reply: &str,
    passages: &[PassageRef],
    question_scores: &[f32],
    scorer: &dyn Scorer,
    threshold: f32,
    strict: bool,
) -> Verified {
    let reply = strip_thinking(reply);
    if reply.trim().is_empty() || reply.trim().trim_matches(['.', '"', '`', ' ']) == NOT_FOUND {
        return not_found(0);
    }
    // A reply written as lines (a list of matches) stays one item per line; prose is joined with spaces.
    let multiline = reply.trim().contains('\n');
    let sentences = split_sentences(&reply, passages.len());
    let many = sentences.len() > RETARGET_MAX_SENTENCES;
    // Each kept sentence with the passage numbers it cites and the span it rests on in each.
    let mut kept: Vec<(String, Vec<Cited>)> = vec![];
    let mut removed = 0usize;
    for mut s in sentences {
        if s.text.contains(NOT_FOUND) {
            removed += 1;
            continue;
        }
        let plain = without_markers(&s.text);
        let terse = !question.is_empty() && words(&plain).len() < TERSE_WORDS;
        let scored = if terse {
            format!("{question} {plain}")
        } else {
            plain.clone()
        };
        let mut best = s
            .cites
            .iter()
            .map(|&n| {
                // The question can only help: a fragment keeps its own score if that is already enough.
                let alone = support_score(scorer, &plain, &passages[n - 1], threshold);
                let with_question = if terse && alone < threshold {
                    support_score(scorer, &scored, &passages[n - 1], threshold)
                } else {
                    alone
                };
                (n, alone.max(with_question))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        // The model sometimes writes the right sentence under the wrong number. When the passage it named does
        // not support the sentence but another passage it was shown does, cite that one instead of dropping a
        // right answer. (A citation that already passes is never replaced: the scorer is too loose to prefer
        // one passing passage over another, and the first try at that picked unrelated passages.)
        if !many {
            if let Some((cur, cur_score)) = best {
                let alt = passages
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !s.cites.contains(&(i + 1)))
                    .map(|(i, p)| (i + 1, support_score(scorer, &scored, p, threshold)))
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((n, sc)) = alt {
                    if cur_score < threshold && sc >= threshold && sc >= cur_score + RETARGET_MARGIN
                    {
                        s.text = retarget(&s.text, &s.cites, n);
                        s.cites = vec![n];
                        best = Some((n, sc));
                        let _ = cur;
                    }
                }
            }
        }
        // The reranker's view of the question: a cited passage far below the best one is a look-alike.
        if !many && question_scores.len() == passages.len() {
            let top = question_scores
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1));
            if let (Some((ti, &tsc)), Some((cur, _))) = (top, best) {
                if s.cites.len() == 1
                    && cur != ti + 1
                    && tsc >= RANK_TOP_MIN
                    && tsc - question_scores[cur - 1] >= RANK_GAP
                {
                    let sc = support_score(scorer, &scored, &passages[ti], threshold);
                    if sc >= threshold {
                        s.text = retarget(&s.text, &s.cites, ti + 1);
                        s.cites = vec![ti + 1];
                        best = Some((ti + 1, sc));
                    }
                }
            }
        }
        // A fragment is only as checkable as its figures: every number in it must be in the passage it cites (when that passage uses digits at all)
        // (a bare "No" or "Yes" has nothing to check, so it rests on the passage being the right one).
        let figures_ok = !terse
            || best.is_none_or(|(n, _)| {
                // A passage that writes its numbers as words ("twenty-five days") has no digits to compare.
                let there = figures(&passages[n - 1].text);
                there.is_empty() || figures(&plain).iter().all(|f| there.contains(f))
            });
        let supported = figures_ok && best.is_some_and(|(_, sc)| sc >= threshold);
        if supported {
            let spans = s
                .cites
                .iter()
                .map(|&n| (n, best_span(&plain, &passages[n - 1].text)))
                .collect();
            kept.push((s.text, spans));
        } else if strict {
            removed += 1;
        } else {
            kept.push((plain, vec![]));
        }
    }
    // Number the citations as the reader sees them: one number for each passage and span, in order of
    // appearance. Two sentences resting on the same passage at different places get two numbers, so a number
    // always opens the place it stands for. A number is not the passage's position in the list the model saw.
    let mut citations: Vec<Citation> = vec![];
    let mut table: Vec<(usize, (usize, usize))> = vec![];
    let mut texts = vec![];
    for (text, spans) in kept {
        let mut chips: Vec<(usize, usize)> = vec![]; // passage number the model wrote, number shown
        for (n, span) in spans {
            let at = table
                .iter()
                .position(|t| *t == (n, span))
                .unwrap_or_else(|| {
                    table.push((n, span));
                    citations.push(Citation {
                        n: table.len(),
                        passage_id: passages[n - 1].id.clone(),
                        span_start: span.0,
                        span_end: span.1,
                        verified: true,
                    });
                    table.len() - 1
                });
            chips.push((n, at + 1));
        }
        texts.push(remap_markers(&text, &chips));
    }
    if texts.is_empty() || (strict && citations.is_empty()) {
        return not_found(removed);
    }
    Verified {
        status: Status::Complete,
        text: texts.join(if multiline { "\n" } else { " " }),
        citations,
        removed_sentences: removed,
    }
}

/// A passage number the model cited and the span of that passage the sentence rests on.
type Cited = (usize, (usize, usize));

/// Rewrite the `[n]` markers of a sentence: `map` pairs the number the model wrote with the number to show.
/// A marker that is not in `map` stays as it is.
fn remap_markers(text: &str, map: &[(usize, usize)]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(close) = chars[i..].iter().position(|&x| x == ']') {
                let inner: String = chars[i + 1..i + close].iter().collect();
                if let Some(&(_, shown)) = inner
                    .parse::<usize>()
                    .ok()
                    .and_then(|k| map.iter().find(|(from, _)| *from == k))
                {
                    out.push_str(&format!("[{shown}]"));
                    i += close + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn not_found(removed: usize) -> Verified {
    Verified {
        status: Status::NotFound,
        text: String::new(),
        citations: vec![],
        removed_sentences: removed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, path: &str, page: Option<u32>, text: &str) -> PassageRef {
        PassageRef {
            id: id.into(),
            file_id: "f".into(),
            path: path.into(),
            file_sha256: "s".into(),
            page,
            section: None,
            char_start: 0,
            char_end: text.len(),
            text: text.into(),
            recognised: false,
        }
    }
    fn passages() -> Vec<PassageRef> {
        vec![
            p("p1", "/d/handbook.pdf", Some(2), "Employees receive twenty five days of annual leave. Remote work needs manager approval."),
            p("p2", "/d/contract.docx", None, "Either party may terminate with thirty days written notice."),
        ]
    }

    #[test]
    fn a_look_alike_citation_moves_to_the_passage_the_reranker_put_first() {
        // Both passages carry the figure; only the first is about probation pay.
        let both = vec![
            p(
                "1",
                "a.md",
                None,
                "Probation pay is at least 85% of the normal salary.",
            ),
            p(
                "2",
                "a.md",
                None,
                "Pay for temporary work is at least 85% of the old salary.",
            ),
        ];
        let reply = "Probation pay is at least 85% of the normal salary [2].";
        let q = "What share of salary is probation pay?";
        // Without reranker scores nothing is moved (the passage the model named passes the check).
        let v = verify_ranked(q, reply, &both, &[], &Lexical, 0.5, true);
        assert_eq!(v.citations[0].passage_id, "2");
        // The reranker put passage 1 far above passage 2: the citation follows it.
        let v = verify_ranked(q, reply, &both, &[0.95, 0.20], &Lexical, 0.5, true);
        assert_eq!(v.citations[0].passage_id, "1");
        assert_eq!(
            v.text,
            "Probation pay is at least 85% of the normal salary [1]."
        );
        // A small gap changes nothing.
        let v = verify_ranked(q, reply, &both, &[0.95, 0.80], &Lexical, 0.5, true);
        assert_eq!(v.citations[0].passage_id, "2");
        // The best passage must support the sentence too: here it does not, so the model's citation stands.
        let off = vec![
            p("1", "a.md", None, "Parking is free on Fridays."),
            both[1].clone(),
        ];
        let v = verify_ranked(q, reply, &off, &[0.95, 0.20], &Lexical, 0.5, true);
        assert_eq!(v.citations[0].passage_id, "2");
    }

    #[test]
    fn a_sentence_is_cited_to_the_passage_that_supports_it_best() {
        let passages = vec![
            p("1", "a.md", None, "Parking is free on Fridays."),
            p(
                "2",
                "a.md",
                None,
                "Employees receive twelve days of paid leave each year.",
            ),
        ];
        // The model wrote the right sentence but named passage 1, which says nothing about leave.
        let v = verify(
            "Employees receive twelve days of paid leave each year [1].",
            &passages,
            &Lexical,
            0.5,
            true,
        );
        assert_eq!(v.status, Status::Complete);
        assert_eq!(
            v.citations[0].passage_id, "2",
            "re-pointed to the passage that supports it"
        );
        assert!(v.text.ends_with("[1]."), "{}", v.text);
        // A sentence no shown passage supports is still removed.
        let v = verify(
            "The office has a rooftop pool [1].",
            &passages,
            &Lexical,
            0.5,
            true,
        );
        assert_eq!(v.status, Status::NotFound);
        let both = vec![
            p("1", "a.md", None, "Employees receive training."),
            p(
                "2",
                "a.md",
                None,
                "Employees receive twelve days of paid leave each year.",
            ),
        ];
        let v = verify(
            "Employees receive twelve days of paid leave each year [1].",
            &both,
            &Lexical,
            0.5,
            true,
        );
        assert_eq!(v.status, Status::Complete);
        assert_eq!(v.citations.len(), 1);
        assert_eq!(
            v.citations[0].passage_id, "2",
            "re-pointed to the passage that holds the figure"
        );
        assert!(
            v.text.contains("[1]") && !v.text.contains("[2]"),
            "{}",
            v.text
        );
    }

    #[test]
    fn a_citation_that_already_passes_is_not_replaced() {
        let passages = vec![
            p("1", "a.md", None, "Employees receive paid leave each year."),
            p(
                "2",
                "a.md",
                None,
                "Employees receive twelve days of paid leave each year.",
            ),
        ];
        let v = verify(
            "Employees receive twelve days of paid leave each year [1].",
            &passages,
            &Lexical,
            0.5,
            true,
        );
        assert_eq!(
            v.citations[0].passage_id, "1",
            "passage 1 already supports the sentence"
        );
    }

    #[test]
    fn the_final_check_rejects_only_a_clear_no() {
        assert!(check_passes("YES"));
        assert!(check_passes("<think>\n\n</think>\n\nYes."));
        assert!(check_passes("unsure"));
        assert!(check_passes(""));
        assert!(!check_passes("NO"));
        assert!(!check_passes(
            "<think></think>\nNo, the passage says 24 months."
        ));
        let passages = [p("1", "a.md", None, "Leave is twelve days.")];
        let m = build_check_messages("How much leave?", "Twelve days [1].", &[(1, &passages[0])]);
        assert!(m[1].1.contains("Question: How much leave?") && m[1].1.contains("[1] "));
        assert!(
            !m[1].1.contains("Answer: Twelve days [1]"),
            "markers are stripped from the answer"
        );
    }

    #[test]
    fn a_terse_answer_is_judged_with_its_question_and_its_figures_must_be_in_the_passage() {
        // A scorer that finds a passage about receipts relevant to anything that mentions receipts.
        struct About;
        impl Scorer for About {
            fn support(&self, sentence: &str, _passage: &str) -> f32 {
                if sentence.contains("receipt") {
                    0.9
                } else {
                    0.0
                }
            }
        }
        let passage = p(
            "1",
            "h.md",
            None,
            "Receipts are required for purchases over $75.",
        );
        let q = "Above what amount do I need to upload a receipt?";
        let ok = verify_for_question(
            q,
            "$75 [1].",
            std::slice::from_ref(&passage),
            &About,
            0.5,
            true,
        );
        assert_eq!(ok.status, Status::Complete, "{ok:?}");
        let wrong = verify_for_question(
            q,
            "$500 [1].",
            std::slice::from_ref(&passage),
            &About,
            0.5,
            true,
        );
        assert_eq!(
            wrong.status,
            Status::NotFound,
            "a figure that is not in the passage is removed"
        );
        // Without the question the fragment cannot be judged, as before.
        assert_eq!(
            verify("$75 [1].", &[passage], &About, 0.5, true).status,
            Status::NotFound
        );
    }

    #[test]
    fn language_follows_the_question() {
        assert_eq!(question_language("How many days of leave?"), "English");
        assert_eq!(question_language("Bao nhiêu ngày nghỉ phép?"), "Vietnamese");
    }

    #[test]
    fn the_prompt_numbers_passages_with_locations_and_keeps_two_turns() {
        let hist: Vec<(String, String)> =
            (0..3).map(|i| (format!("q{i}"), format!("a{i}"))).collect();
        let m = build_messages("And the second one?", &passages(), &hist);
        assert_eq!(m[0].0, "system");
        assert!(m[0]
            .1
            .contains("[1] handbook.pdf · page 2\nEmployees receive"));
        assert!(m[0].1.contains("[2] contract.docx\nEither party"));
        assert!(m[0].1.contains("reply exactly NOT_FOUND") && m[0].1.contains("Answer in English"));
        let roles: Vec<_> = m.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(
            roles,
            ["system", "user", "assistant", "user", "assistant", "user"]
        );
        assert_eq!(m[1].1, "q1", "only the last two turns");
    }

    #[test]
    fn a_name_listed_in_the_file_label_is_supported_by_that_passage() {
        // A CV passage never repeats the candidate's name; the file name carries it.
        let passage = PassageRef {
            id: "p1".into(),
            file_id: "f".into(),
            path: "/cvs/Ted Pham - Senior Developer.docx".into(),
            file_sha256: "x".into(),
            page: None,
            section: None,
            char_start: 0,
            char_end: 53,
            text: "10+ years of experience with .NET Core, C# and Azure.".into(),
            recognised: false,
        };
        let v = verify(
            "Ted Pham [1]",
            std::slice::from_ref(&passage),
            &Lexical,
            0.5,
            true,
        );
        assert_eq!(v.status, Status::Complete, "{v:?}");
        // ...but a name that is nowhere in the label or text is still not supported.
        let v = verify("Someone Else [1]", &[passage], &Lexical, 0.5, true);
        assert_eq!(v.status, Status::NotFound);
    }

    #[test]
    fn only_list_questions_get_the_one_match_per_line_instruction() {
        for q in [
            "Which candidates have experience with .NET Core?",
            "Who knows Python and machine learning?",
            "List every contract that renews in 2027",
            "Ai có kinh nghiệm về React?",
            "Liệt kê các ứng viên biết AWS",
            "Any candidates strong python?",
            "Are there contracts that renew in 2027?",
        ] {
            assert!(wants_list(q), "{q}");
        }
        for q in [
            "How many days of annual leave do employees get?",
            "What is the notice period for the Globex NDA?",
            "Bao nhiêu ngày nghỉ phép hàng năm?",
            "Is the AI engineer role remote?",
            "I'm moving to another country. Do I have to tell anyone?",
            "Is there any clause that lets the buyer match a lower price?",
            "Is there a probation period?",
        ] {
            assert!(!wants_list(q), "{q}");
        }
        let msgs = build_messages("Which candidates know AWS?", &[], &[]);
        assert!(msgs[0].1.contains("its own line"));
        let msgs = build_messages("How many days of leave?", &[], &[]);
        assert!(!msgs[0].1.contains("its own line"));
    }

    #[test]
    fn a_list_reply_keeps_one_item_per_line() {
        let cv = |n: &str, text: &str| PassageRef {
            id: n.into(),
            file_id: n.into(),
            path: format!("/cvs/{n} - Developer.docx"),
            file_sha256: "x".into(),
            page: None,
            section: None,
            char_start: 0,
            char_end: text.len(),
            text: text.into(),
            recognised: false,
        };
        let passages = [
            cv(
                "Ted Pham",
                "Seven years of experience with .NET Core and Azure.",
            ),
            cv("Vu Pham", "Four years of experience with .NET and SQL."),
        ];
        let reply = "Ted Pham: seven years of experience with .NET Core [1]\nVu Pham: four years of experience with .NET [2]";
        let v = verify(reply, &passages, &Lexical, 0.5, true);
        assert_eq!(v.status, Status::Complete, "{v:?}");
        assert_eq!(v.text.lines().count(), 2, "{:?}", v.text);
        // Prose stays on one line.
        let prose = verify("Ted Pham has seven years of experience with .NET Core [1]. Vu Pham has four years [2].", &passages, &Lexical, 0.5, true);
        assert_eq!(prose.text.lines().count(), 1, "{:?}", prose.text);
    }

    #[test]
    fn dots_inside_numbers_do_not_end_a_sentence() {
        // The release-table passage from the bug report: "0.3.9" must not be cut in two.
        let passage = "0.3.8 | Make long audio safe | Flat memory (A1) | 0.3.9 | Faster and cleaner audio | GPU Whisper on Windows (B1). Everything in 0.3.8 is a precondition.";
        let (a, b) = best_span("Release 0.3.9 brings faster and cleaner audio", passage);
        let got: String = passage.chars().skip(a).take(b - a).collect();
        assert!(got.contains("0.3.9 | Faster and cleaner audio"), "{got:?}");
        assert!(
            got.starts_with("0.3.8") || got.starts_with(" 0.3.8") || got.contains("0.3.8"),
            "{got:?}"
        );
        assert!(
            !got.starts_with("9 |"),
            "the span must not start inside a number: {got:?}"
        );
    }

    /// 0.2.4: recognised scans lose their line breaks, so a bulleted list arrived as one long "sentence" and the
    /// highlight covered all of it, along with whatever the stamp left behind.
    #[test]
    fn a_highlight_stops_at_list_bullets_and_prefers_the_shorter_match() {
        let passage = "The handover file includes: a delivery note \u{2022} a tax invoice \u{2022} payment by bank transfer to Example Trading Company 31787 XQ ZZT";
        let (a, b) = best_span("A tax invoice is needed.", passage);
        let cited: String = passage.chars().skip(a).take(b - a).collect();
        assert_eq!(cited.trim(), "\u{2022} a tax invoice");

        let (a, b) = best_span(
            "The office is closed.",
            "The office is closed. The office is closed on Sunday and on public holidays.",
        );
        assert_eq!((a, b), (0, 21));
    }

    /// 0.2.4: a number in an answer opens the place it stands for, even when two numbers are in one passage.
    #[test]
    fn two_sentences_on_one_passage_get_two_numbers_and_each_its_own_span() {
        let passages = vec![
            p("9", "a.md", None, "Other file entirely about parking."),
            p(
                "1",
                "handover.pdf",
                None,
                "The handover took place on 02/11/2026. The items were a laptop, a mouse and a hub.",
            ),
        ];
        let reply =
            "The handover was on 02/11/2026 [2]. The items were a laptop, a mouse and a hub [2].";
        let v = verify(reply, &passages, &Lexical, 0.5, true);
        assert_eq!(v.status, Status::Complete);
        assert_eq!(v.citations.len(), 2, "{v:?}");
        assert_eq!(v.citations[0].passage_id, "1");
        assert_eq!(v.citations[1].passage_id, "1");
        assert_ne!(
            (v.citations[0].span_start, v.citations[0].span_end),
            (v.citations[1].span_start, v.citations[1].span_end)
        );
        // Numbered from 1 in order of appearance, not by the passage's place in the list the model saw.
        assert_eq!(
            v.text,
            "The handover was on 02/11/2026 [1]. The items were a laptop, a mouse and a hub [2]."
        );
        assert_eq!(v.citations.iter().map(|c| c.n).collect::<Vec<_>>(), [1, 2]);
        // The same place cited twice keeps one number.
        let v = verify(
            "The handover was on 02/11/2026 [2]. It took place on 02/11/2026 [2].",
            &passages,
            &Lexical,
            0.5,
            true,
        );
        assert_eq!(v.citations.len(), 1, "{v:?}");
        assert_eq!(v.text.matches("[1]").count(), 2);
    }

    /// 0.2.4: a form recognised from a scan has no full stops; the highlight covered the whole page.
    #[test]
    fn a_very_long_sentence_is_narrowed_to_a_window_around_the_match() {
        let filler = |n: usize, tag: &str| {
            (0..n)
                .map(|i| format!("{tag}{i}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let target = "Equipment handed over: laptop mouse charger";
        let passage = format!("{} {} {}", filler(60, "alpha"), target, filler(60, "omega"));
        let (a, b) = best_span(
            "Which equipment was handed over: laptop, mouse and charger?",
            &passage,
        );
        let cited: String = passage.chars().skip(a).take(b - a).collect();
        assert!(cited.contains(target), "{cited}");
        assert_eq!(cited.split_whitespace().count(), 30);
        // A short passage is left whole.
        let (a, b) = best_span(
            "laptop mouse",
            "Equipment handed over: laptop mouse charger",
        );
        assert_eq!((a, b), (0, 43));
    }

    #[test]
    fn sentences_take_citations_before_or_after_the_full_stop() {
        let s = split_sentences(
            "Staff get 25 days [1]. Notice is 30 days. [2] See 3.5 below [9].",
            2,
        );
        assert_eq!(s.len(), 3, "{s:?}");
        assert_eq!(s[0].cites, [1]);
        assert_eq!(
            s[1].cites,
            [2],
            "marker after the stop belongs to the sentence before"
        );
        assert!(
            s[2].cites.is_empty(),
            "[9] is not a real passage, and 3.5 does not split"
        );
    }

    #[test]
    fn thinking_blocks_are_stripped() {
        assert_eq!(
            strip_thinking("<think>hmm</think>Answer [1]."),
            "Answer [1]."
        );
        assert_eq!(strip_thinking("<think>never closed"), "");
    }

    #[test]
    fn supported_cited_sentences_survive_with_spans() {
        let v = verify(
            "Employees receive twenty five days of annual leave [1]. Either party may terminate with thirty days notice [2].",
            &passages(),
            &Lexical,
            0.5,
            true,
        );
        assert_eq!(v.status, Status::Complete);
        assert_eq!(v.citations.iter().map(|c| c.n).collect::<Vec<_>>(), [1, 2]);
        assert!(v.citations.iter().all(|c| c.verified));
        let c1 = &v.citations[0];
        let span: String = passages()[0]
            .text
            .chars()
            .skip(c1.span_start)
            .take(c1.span_end - c1.span_start)
            .collect();
        assert!(
            span.starts_with("Employees receive"),
            "the span is the matching sentence: {span:?}"
        );
        assert!(!span.contains("Remote"));
        assert_eq!(v.removed_sentences, 0);
    }

    #[test]
    fn uncited_and_unsupported_sentences_are_removed_in_strict_mode() {
        let v = verify(
            "Employees receive twenty five days of annual leave [1]. The CEO likes tea. Pigs fly over the moon [2].",
            &passages(),
            &Lexical,
            0.5,
            true,
        );
        assert_eq!(v.status, Status::Complete);
        assert_eq!(
            v.removed_sentences, 2,
            "one uncited, one citing a passage that does not support it"
        );
        assert!(!v.text.contains("tea") && !v.text.contains("Pigs"));
        assert_eq!(v.citations.len(), 1);
    }

    #[test]
    fn nothing_left_means_not_found_never_invented_text() {
        for reply in [
            "NOT_FOUND",
            "NOT_FOUND.",
            "The CEO likes tea.",
            "Made up [1].",
            "",
            "<think>x</think>",
        ] {
            let v = verify(reply, &passages(), &Lexical, 0.5, true);
            assert_eq!(v.status, Status::NotFound, "{reply:?}");
            assert!(v.text.is_empty() && v.citations.is_empty());
        }
    }

    #[test]
    fn with_strict_off_failing_sentences_stay_without_citations() {
        let v = verify(
            "The CEO likes tea. Staff get twenty five days of annual leave [1].",
            &passages(),
            &Lexical,
            0.5,
            false,
        );
        assert_eq!(v.status, Status::Complete);
        assert!(v.text.contains("The CEO likes tea."));
        assert_eq!(v.citations.len(), 1, "only the supported sentence cites");
    }

    #[test]
    fn lexical_scoring_ignores_case_and_vietnamese_accents() {
        let s = Lexical.support("Nghỉ phép hàng năm", "NGHI PHEP hang nam la 25 ngay");
        assert!(s > 0.9, "{s}");
        assert_eq!(Lexical.support("", "x"), 0.0);
    }

    #[test]
    fn markers_are_removed_for_scoring() {
        assert_eq!(
            without_markers("Staff get 25 days [1][2]. See [a]."),
            "Staff get 25 days . See [a]."
        );
    }
}
