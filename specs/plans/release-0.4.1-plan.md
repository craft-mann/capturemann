# Release 0.4.1: plan

Status: **opened Dec 7, 2026** with the one item moved out of 0.4.0 by the maintainer. The rest of the scope is not decided.

## New

### N5. Ask your recordings (C5)
- Questions across the library, answered by the built-in text model with links to the moments: "What did we decide about pricing last month?"
- Retrieval over transcript chunks (the existing transcript search, LIB-1, plus a small local embedding model whose licence is checked first). Embeddings are computed by the built-in engine's `llama-server` (AI-7), so no new runtime is added. Every answer carries citations that are checked against the transcript the same way AI-9 checks report citations; "Not found in your recordings" when nothing matches.
- Tested on all three systems with a downloaded text model; 0.3.9 did not run its text-model features (action items) on Windows and Linux.
- Agent: `ask_library { question, kinds?, since? }` and `capturemann ai ask`. Needs the text model downloaded; says so when it is not.
- Moved from `release-0.4.0-plan.md` (id N5 kept). Design: start from the existing Ask AI boards (A0 to A4 of the design canvas).
