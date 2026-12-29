# Ask your recordings (ASK)

**0.4.1, maintainer scope of Dec 15, 2026** (`specs/plans/release-0.4.1-plan.md`, N5; moved from 0.4.0). **Status:** built as a Preview and tested with fakes and one real-model run (Dec 23, 2026): `verification/benchmarks/ask-retrieval-0.4.1-2026-12-23.md` (PARTIAL; one Mac, reference transcripts). Not done: the reranker (bge-reranker-v2-m3 is not pinned; ASK-2 retrieves by cosine and word match fused, then two model checks), runs on Windows and Linux, the screens by eye. Embedding model chosen: `verification/benchmarks/ask-embedding-model-0.4.1-2026-12-18.md`.

**Rules for the whole file**
- **Local only.** Embeddings and answers come from `llama-server` (AI-7) on this computer; no network once the models are downloaded; no telemetry. The question, the chunks and the answer never leave the computer.
- **Same actions.** The app, the CLI and MCP call one action, `ask_library`. It is read-only and Free (it changes nothing in the library); the model downloads keep their Confirm tier (AGT-2).
- **Off until chosen.** Preview, off by default (`ai.ask_library`, Settings → AI models → Ask your recordings, with the embedding-model download beside it). Nothing is indexed and no helper process runs while it is off or idle.
- **Say what is missing.** No text model, no embedding model or an index that is not ready give a named error (`no_text_model`, `no_embedding_model`, `index_building` with progress), never an empty answer.

### Reuse from WiseMann (craft-mann/wisemann, Apache-2.0, same maintainer; checked Dec 18, 2026)
WiseMann already answers questions from documents with cited answers on the same pipeline this file describes (bge-m3 for search, bge-reranker-v2-m3 for ranking, Qwen3 for answers; hybrid search, rerank, answer with `[n]` markers, sentence-by-sentence citation check, "Not found in your documents"; measured: 91 % of citations support their sentence, 100 % of off-topic questions "not found", 75 % of false-premise ones; English and Vietnamese). What is taken and what is not:
- **Taken as source (copied into `cm-ai` with a NOTICE line, ported to `CmError`; about 1,600 lines):** `wm-answer` (prompt builders, `[n]` marker parsing, sentence splitting, quotation and best-span checks, the lexical and the embedding/rerank support scorers, the optional "Careful" double check) and `rrf` from `wm-retrieve`. These are pure functions with their own tests; ASK-2's citation check is this code, not a new one.
- **Not taken:** the LanceDB vector index (a heavy dependency; the library's SQLite index with a plain cosine scan is enough for a personal library of recordings); the in-process `llama-cpp-2` embedder, reranker and generator (their ggml would clash with whisper.cpp in one process, the reason AI-7 uses `llama-server`; embeddings and reranking go through `llama-server --embedding` and `--reranking` instead); the Tauri/Leptos UI and the document ingest crates.
- **Measurement method reused:** the `wm-eval` question sets and the same four numbers (citations that support their sentence, off-topic and false-premise "not found", answerable answered), run on transcripts of the gate recordings.
- **Later:** if both apps keep changing this code, move it to one shared crate (a git dependency needs a `cargo deny` sources entry); not for 0.4.1.

### ASK-1 Index of transcript chunks
**Priority** P1 · **Status** Ready · **Crates** cm-ai, cm-library, cm-daemon · **Depends on** LIB-1, AI-7
- Every transcript is cut into chunks along its speaker turns and pauses (about 80 to 120 words, at most 200, never across two recordings), each keeping the recording id, the start and end time and the speakers' names. Chunks and vectors are stored in the library's SQLite index (derived data, rebuilt from the bundles by `rescan_library`; bundles stay the source of truth).
- The embedding model is **bge-m3 Q8_0** (MIT, 635 MB; pin in the text-model catalogue style, `embedding_models.json`, SHA-256 checked, licence must be MIT or Apache-2.0). It runs in its own `llama-server --embedding` process, started to build or query the index and stopped after 60 s idle.
- The index follows the library: a new or edited transcript is indexed in the background when the setting is on; a deleted capture drops its chunks; a model change rebuilds.
- **AC1** Given a library of transcribed recordings and the setting turned on, then every transcript has chunks with times and the status shows "indexed n of m" with progress; given the setting off, then no chunk is made and no process runs.
- **AC2** Given a transcript edited after indexing (a fixed word, a title), then its chunks are replaced and old vectors are gone.

### ASK-2 Retrieve, answer, cite
**Priority** P1 · **Status** Ready · **Crates** cm-ai, cm-daemon · **Depends on** ASK-1, AI-9
- A question is searched in two ways and the results joined (reciprocal rank fusion, then reranked by bge-reranker-v2-m3 Q8_0 through `llama-server --reranking`, a second small download, as in WiseMann): the existing transcript search (LIB-1, words) and the nearest chunks by vector (cosine); the best 8 chunks (at most about 3,000 words) go to the text model with the rule "answer only from these excerpts; cite each statement as [n]; say so when they do not contain the answer". Filters: `kinds` (audio, video), `since`, `until`, and a recording or folder.
- Every citation is checked as AI-9 checks a report's: it must name a chunk that was given, and the quoted words must be found in that chunk's transcript text; a statement whose citation fails is dropped and counted. When no chunk scores above the cut-off, or every statement was dropped, the answer is **"Not found in your recordings"** with the nearest recordings listed, never a guess.
- Each citation links to the moment (recording, time) and opens the player there.
- **AC3** Given a question whose answer is in one recording, then the answer cites that recording and time, and the quoted words are in its transcript.
- **AC4** Given a question about something no recording mentions, then the answer is "Not found in your recordings".
- **AC5** Given a model reply that cites a chunk it was not given, or quotes words not in the chunk, then that statement is removed and `dropped` in the result counts it.
- **AC6** Given the built-in provider, a network monitor sees loopback traffic only during an answer (as AI-7.AC6).

### ASK-3 Agent and CLI
**Priority** P1 · **Status** Ready · **Crates** cm-core, cm-daemon, cm-mcp, cm-cli
- MCP `ask_library { question, kinds?, since?, until?, limit? }` (96 tools) returns `{ answer, citations: [{ n, capture_id, title, start_ms, end_ms, speaker?, quote }], dropped, found }`; CLI `capturemann ai ask "<question>" [--kind audio|video] [--since 2026-11-01] [--json]`, same name and behaviour (CLAUDE.md rule).
- **AC7** Given no text model, then exit code 2 and `data.reason = "no_text_model"` naming how to download one; given the feature off, `data.reason = "ask_library_off"`.

### ASK-4 Ask screen
**Priority** P2 · **Status** Ready (design: the Ask AI boards A0 to A4 of the design canvas; the shared canvas is published to only with the maintainer's OK) · **Crates** apps/desktop
- **One recording (board A1, added Dec 29, 2026):** an **Ask AI** tab (glyph `cm-ask`) in the editor of a screen recording (after Report) and of an audio recording (third tab of the side panel, after Minutes). The panel follows board A1 of the design (`AskEditor`): the question as a bubble at the right, the answer as a card with the assistant mark, source chips with the speaker dot, a play glyph and the time, Copy and Ask again, an amber "Not found in this recording" card, starter pills, a round send button, New chat. It is the same `ask_library` action with `capture_ids: [id]` (CLI `ai ask --capture <ID>`), so the answer is read from that recording only and each source moves the playhead to its moment. Empty thread: three starter questions and the Preview tag; off or no search model: one sentence and **Open AI models**; a recording with no transcript: `no_transcript` ("Transcribe it, then ask"). The thread is kept while the recording is open and dropped when another opens. **Later (0.4.2):** saved chats and their list (A3), report templates in a question (A2), the scope chips and the sources panel with a check box per recording, the sidebar entry, the A4 layouts for long recordings and remote models.
- A box in the library ("Ask your recordings…", key ⌘K or /), the answer with numbered citations that open the moment, the filters as chips, the **Preview** tag, the index status, and the not-found state. All text through `cm_i18n` with Vietnamese entries.

### Measurements to store before shipping
- Retrieval on real questions in English and Vietnamese (a question set written from the gate recordings; not hardcoded cases): recall@3 and the share of answers whose every citation passes; time to first answer and index time per hour of audio on all three systems; memory with the 2B text model.
- Ship rule: if the measured answers cite wrongly or miss in more than the maintainer accepts for a Preview, the feature stays off by default and says so.
