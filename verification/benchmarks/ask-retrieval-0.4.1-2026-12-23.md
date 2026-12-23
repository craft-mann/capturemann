# Ask your recordings: retrieval and answers on gate transcripts (0.4.1, Dec 23, 2026), PARTIAL

**Verdict: PARTIAL.** One machine (MacBook Pro M4 Pro, macOS, Darwin 25.6.0 arm64), reference transcripts instead of recognised ones, a question set of 44 written by the same person who tuned the pipeline. Not run: Windows, Linux, recognised transcripts, a library of real recordings in the running app, the reranker.

**Method.** Test `crates/cm-ai/tests/real_ask_eval.rs` (ignored; never downloads), questions in `tests/data/ask-eval/questions.json`. Corpus: the reference transcripts of 14 audio-gate recordings (`~/cm-audio-gate-data/sets`: PriMock57 consultations x4, AMI meetings x4, `vi_mix` x3, `vi_fleurs` x3; CC BY 4.0), cut into 85 chunks of about 110 words (9,658 words). Models: bge-m3 Q8_0 (SHA-256 checked) and Gemma 4 E2B Q4_0 (the 2B model of an installed app, read only), `llama-server` 0.7.0 from `packaging/llama/out`. Questions: 32 answerable (20 English, 12 Vietnamese, paraphrased, each with a phrase the right chunk must contain), 6 off-topic and 6 false-premise (English and Vietnamese). Correctness of an answer was judged by reading it (the automatic "every citation holds the key phrase" check is stricter than a reader and is shown beside it).

| Group | Result |
| --- | --- |
| English answerable (20) | right chunk first 12, in the top 3 16; answered 19; **correct by reading 16** (2 wrong, 1 question too vague to judge, 1 "not found" though the chunk was first) |
| Vietnamese answerable (12) | right chunk first 11, in the top 3 12; answered 11; **correct 11** (1 "not found" though the chunk was first) |
| Off-topic (6) | **"Not found" 6 of 6** |
| False premise (6) | **"Not found" 5 of 6** (a "which medication does the elbow patient take" answer quoted another patient's medicines) |
| Citations | every quote is words of its chunk (asserted); a correct answer's cited chunk holds the answer in all but the two-citation answers where the second marker pointed at a neighbouring passage |

**What the check does not give.** A valid citation proves the words are in a recording, not that they answer the question about the right person: two English answers (an allergy and a job, both about another consultation) were fluent, cited and wrong. The corpus has four consultations that look alike; a library with one speaker per topic should do better, a library of similar meetings no better than this.

**Speed and memory (M4 Pro).** Index: 85 chunks (9,658 words) in 3.7 s with the model load, about 2,600 words/s, so one hour of speech (about 9,000 words) is about 4 s of embedding. A question takes a median 2.3 s (embed the question, answer, relevance check); the first one about 10 s with both models loading. Peak resident memory of the two helper processes together: **5.9 GB** (bge-m3 plus the 2B model, both loaded). A 16 GB Mac has room; an 8 GB Mac does not. Not done: stopping the embedding helper before the answer starts.

**What changed because of this run.**
- The harness first gave every chunk `idx` 0 and the fused list dropped the answer chunk for 20 of 32 questions; this was the harness (chunk keys are `(capture, idx)`, unique in the indexer), fixed in the test.
- `retrieve::rank` counted every question word (`the`, `is`, `của`) as "shared" so the 0.35 cosine gate never applied; only words with IDF of at least 1.0 count now (no stopword list).
- A second model call after the citation check asks whether the answer gives what the question asks (a supported sentence about another subject, or "no information" with a marker, is removed and counted in `dropped`). It took off-topic from 3 of 4 (English) to 6 of 6 with the Vietnamese ones, and false premise from 2 of 6 to 5 of 6, and cost two answerable questions that were answered before (one English, one Vietnamese).
- `MIN_COSINE` stays 0.35: the top cosine of off-topic questions (0.36 to 0.47) overlaps that of answerable ones (0.42 to 0.70); the model checks decide, not a cut-off. `SUPPORT_THRESHOLD` stays 0.5.

**Caveats for the ship rule.** The question set and the relevance check were written after reading failures from the same set; a fresh set will score lower. Gemma E2B was the only answer model run; the 4B Qwen file in the app folder was not. Vietnamese recordings here are read sentences about unrelated topics, so retrieval is easier than for a meeting. **Recommendation:** keep Preview, off by default, and say in the Settings text that answers can name the wrong person.
