# Release 0.4.1: status board (Dec 23, 2026)

Plan: `release-0.4.1-plan.md`. "Done" means committed with tests or a stored report; not "verified" unless a report in `verification/` says so.

| Item | State | Where |
| --- | --- | --- |
| F1 Live transcript delay | Fixed in the live reader (encoder window fitted to the phrase; language kept). ThinkPad end to end: mean 2.0 s and 3.3 s (0.4.0: 8.1 and 7.8 s). Open: Windows and macOS end to end, a person's voice, a language change, the 20 minute run | `verification/benchmarks/live-delay-0.4.1-2026-12-15.md` |
| F2 One app's sound on the Mac | The Dec 9 silence did not reproduce; fixed: an app process that starts later is added to the filter, notice `app_silent`. QuickTime restart follows. Open: Safari, Zoom, Teams | `verification/L1-macos-0.4.1-f2-*` |
| F3 Smaller items | CLI confirmation line done; `pkg.startup` slow first start explained and handled in the case; `cm-daemon --bogus` not reproduced; audio gate speed: code identical, back-to-back run not made | plan F3 |
| N5 Ask your recordings (Preview) | ASK-1 to ASK-4 built, tested with fakes; one real-model measurement (PARTIAL): answerable 27 of 32 right, off-topic 6 of 6, false premise 5 of 6, 4 s of indexing per hour of speech, 5.9 GB for both helpers. 99 MCP tools. Dec 29 scope decision: Ask AI is per recording in 0.4.1; across recordings needs a bigger plan (no page or library button in the app). Added the Ask AI tab for one recording (board A1; `ask_library` takes `capture_ids`); the maintainer looked at it on the Mac dev bundle and said it looks right (reported, no stored report); the first look found one defect, typing in the question box fired editor shortcuts (m added a marker), fixed with a test and confirmed by the maintainer. Later (0.4.2): saved chats, templates, the A3 sidebar page, A4 layouts. Open: the AI-page section by eye, Windows and Linux runs, recognised transcripts, the reranker, memory (stop the embedding helper before answering), a fresh question set | `verification/benchmarks/ask-retrieval-0.4.1-2026-12-23.md`, `specs/features/22-ask-library.md` |

## Gate and regressions (Dec 29, 2026)
- Full gate once on `f74b5b45`: fmt, clippy (Rust 1.101.0), 5883 tests, `cargo deny`, Trivy clean.
- `cm-regress` full: macOS dev bundle 57/0, Linux x86_64 `.deb` 65/0 (+ `.deb` install 1/0), Windows CI package 66/0 (all PARTIAL, `verification/L1-*-0.4.1-*`). Open: Linux aarch64, the DMG's own app on macOS.

## Before release
- Version bump, `CHANGELOG`, release text, `docs/project/status.md`, CLAUDE.md state paragraph.
- Full gate once on the final tree (fmt, clippy, tests, `cargo deny`, Trivy); `cm-regress` on macOS, Windows and Linux.
- Maintainer: look at the Ask page and the AI-page section; the lab machines for the Windows and Linux runs; Vietnamese review of the Ask drafts (49 strings now).
