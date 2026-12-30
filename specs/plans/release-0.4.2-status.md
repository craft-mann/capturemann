# Release 0.4.2: status board (Dec 30, 2026)

Plan: `release-0.4.2-plan.md`. "Done" means committed with tests or a stored report; not "verified" unless a report in `verification/` says so.

| Item | State | Where |
| --- | --- | --- |
| N1 Live engine (tinyasr) | Try-out done (PARTIAL): generated speech, one Mac and the ThinkPad on Windows 11; the engine has no dependencies, Apache-2.0, about 400 `unsafe` uses (SIMD kernels, C interface), reads a few debug environment variables (`TINYASR_*`, `MAX_SYMBOLS`, `INT8_DOT`); `cargo deny` has nothing new to check. Open: the measurement on checked English and Vietnamese recordings (needs the maintainer's recordings), then the integration only if the ship rule holds | `verification/benchmarks/live-engine-tryout-tinyasr-0.4.2-2026-12-30.md` |
| F1 Live transcript, parts not run | Open: Windows and macOS end to end with a person's voice, a language change, 20 minutes | |
| F2 Ask AI: wait for the index after an edit | Done, tested with fakes (control run: the new test fails without the wait) | `crates/cm-daemon/src/ai/ask_library.rs`, `ask_ops.rs`, `tests/ask_library.rs` |
| F2 Ask AI: search helper stopped before the answer helper | Done, tested with fakes (`AskService::release_embedder`; skipped while the indexer is building). The real memory figure is not measured | same |
| F2 Ask AI: saved chats and question templates in the Ask AI tab | Built and tested (store, editor round trip, layout and i18n guards, whole `cm-desktop` suite); chats are an owner-only file per recording in the config folder, removed when the recording is deleted. Open: the maintainer's look at the dev bundle; the 18 Vietnamese drafts for the native reader (`locales/vi-review-0.4.2-ask.md`) | `apps/desktop/src/ai/ask_chats.rs`, `ui/recording_editor/ask_tab.rs` |
| F2 Ask AI with the real models on Windows and Linux | Case `ai.ask_real` written; passed on the Mac dev build (12.8 s) and on the ThinkPad (Windows 11) against the installed 0.4.1 package (71.6 s; Gemma E2B, bge-m3, Whisper `small`; one question about generated speech, answered with a source in the recording, an off-topic question refused; PARTIAL, one run). Open: Linux x86_64 and aarch64, and a person reading answers to several questions | `crates/cm-regress/src/cases/models.rs`, `verification/L1-windows-0.4.2-ask-real-on-0.4.1-package-2026-12-30-claude.md` |
| F2 A fresh question set | Open (needs recordings of the maintainer's choice) | |
| F3 `ipc` socket test race | A cause is likely (a signal interrupting `connect` made the probe undecidable; it is now retried); the failure was **not reproduced** in 60 parallel runs under a low descriptor limit, so this is a hypothesis; the test is repeated 50 times without a failure | `crates/cm-daemon/src/ipc.rs` |
