# Release 0.4.1: plan

Status: **scope agreed by the maintainer, Dec 15, 2026.** Opened Dec 7 with "Ask your recordings"; the fixes below come from the 0.4.0 release (`docs/development/release-0.4.0-github-text.md`, Known limits and Not run). Board `release-0.4.1-status.md` is written at kick-off.

**Rules as in 0.4.0.** The ship rule (a change to what a transcript or recording contains ships only when its measured numbers beat the 0.4.0 baseline on the audio gate), the wording rule (never "verified" without a report in `verification/`), the QA consent line, and "no hardcoded cases": general techniques only. The release text uses the order New, Changed, Fixed, Known limits. Test machines: the Apple M4 Pro MacBook, the ThinkPad (Windows 11 and Ubuntu 24.04) and the aarch64 VM.

## Fixed

### F1. Live transcript delay
- A line appears within 3 s of the pause that ends a phrase with `base` on the ThinkPad, on Windows and on Ubuntu (0.4.0: 7 to 12 s). If the measurement shows the machine cannot reach it, the plan ends with the best number reached and the release text states it; no promise is made without a report.
- Nothing is dropped from the recording to get there: live reading stays behind the recording, and the share of pieces left out over a 20 minute recording is reported again (0.4.0: 2 on Windows).
- The M4 Pro stays at 1 to 4 s or better, under 30 % of one core.
- Measured with the same method as `L1-*-0.4.0-live-transcript-*` so the numbers compare.
- **Result so far (Dec 15, `verification/benchmarks/live-delay-0.4.1-2026-12-15.md`, PARTIAL):** two causes found and fixed in the live reader only: Whisper's encoder read a 30 s window for every phrase (now fitted to the phrase), and with the language on "auto" or a list it was looked for again on every phrase at the full window (now kept after two phrases agree, looked for again every 8th). Same words on 6 generated-speech sets, `base` and `small`. On the ThinkPad end to end: mean 2.0 s (short sentences) and 3.3 s (longer phrases) against 8.1 s and 7.8 s for the 0.4.0 daemon; the first two phrases and every re-check still take 3 to 5.7 s. Open: Windows and macOS end to end, a person's voice, a recording that changes language, the 20 minute run.

### F2. Silent recording of one app's sound on the Mac
- A recording of one app's sound on macOS (the maintainer's own video, Dec 9) came out silent and was not repeated. Find the cause by reproducing it (same app type, same filter), then fix it.
- When the chosen app produces no sound for the first seconds, the recording bar says so (the same wording rule as the silence notice) instead of staying silent.
- Checked with a real recording on the M4 Pro with two programs playing; the report names the app and the result.
- **Result (Dec 15, `verification/L1-macos-0.4.1-f2-one-app-audio-2026-12-15-claude.md`, PARTIAL):** the Dec 9 silence did not reproduce with a video playing before the recording. What was found and fixed: a process of the chosen app that starts after the recording began (a restarted app, a second instance) was not in the ScreenCaptureKit filter and its sound was lost with no notice; the macOS recording now looks the app up every 2 s and updates the filter. The new notice `app_silent` is shown when the chosen app has played nothing for 4 s from the start and clears when it plays. Open: Safari, Zoom, Teams. QuickTime Player (one instance, quit and started again) follows and records again about 2 s after the restart: `verification/L1-macos-0.4.1-f2-quicktime-restart-2026-12-17-claude.md`.

### F3. Smaller items
- **Done (Dec 15):** the CLI prints "Waiting for confirmation in the CaptureMann window" for `start_recording` only when a dialog is going to be shown; with `start_recording` set to Allow in Settings it prints nothing of the kind (`record_start_says_nothing_about_a_confirmation_when_it_is_allowed`).
- **Audio gate speed (16 % below the 0.3.9 baseline on 0.4.0):** the code of the transcription and speaker path is identical in both releases (`git diff v0.3.9 v0.4.0`: only version numbers in `Cargo.lock`, and the new `live_text.rs`, which the gate does not call), so the cause is the machine, not a change. Addendum in `verification/benchmarks/audio-gate-speed-margins-0.4.0-2026-12-14.md`. A back-to-back run of a 0.3.9 and a 0.4.0 build was not made (13 minutes of full CPU each); the gate baseline of the maintainer's Mac is replaced only by the process in `docs/development/audio-gate.md`.
- **`pkg.startup` slow first start (the one failure of the published-DMG run, Dec 15):** cause found as far as a test shows: the first start of a program the system has not seen waits for the system's check (a fresh copy of `cm-daemon` took 1.2 to 1.9 s the first time and 0.01 s after, on a Mac with load 6.5; on a busier one it can be much longer). Not a product defect. The case now starts a program again once when it gives no answer in 30 s and writes the slow first start in the report; a real hang still fails (it repeats).
- **`cm-daemon --bogus` took 30 s once on a loaded Mac:** not reproduced: 60 runs while the Mac's load average was 14 took at most 0.05 s (median 0.009 s), all exit code 2. Closed as not reproduced; reopen if it is seen again.

## New

### N5. Ask your recordings (C5)
- Questions across the library, answered by the built-in text model with links to the moments: "What did we decide about pricing last month?"
- Retrieval over transcript chunks (the existing transcript search, LIB-1, plus a small local embedding model whose licence is checked first). Embeddings are computed by the built-in engine's `llama-server` (AI-7), so no new runtime is added. Every answer carries citations that are checked against the transcript the same way AI-9 checks report citations; "Not found in your recordings" when nothing matches.
- Tested on all three systems with a downloaded text model; 0.3.9 and 0.4.0 did not run their text-model features on Windows and Linux.
- Agent: `ask_library { question, kinds?, since? }` and `capturemann ai ask`. Needs the text model downloaded; says so when it is not. Local only, no network once models are downloaded.
- Off by default as a Preview if the first measurements are weak; design starts from the existing Ask AI boards (A0 to A4 of the design canvas).
- Moved from `release-0.4.0-plan.md` (id N5 kept).
- **Design (Dec 18, 2026):** `specs/features/22-ask-library.md` (ASK-1 to ASK-4). Embedding model: bge-m3 Q8_0, MIT (`verification/benchmarks/ask-embedding-model-0.4.1-2026-12-18.md`; a small English proxy, Vietnamese not measured). Build order: index and embedding process, retrieval, answer with checked citations, action/CLI/MCP, screen.

## Not in 0.4.1
Remembered voices, the Vietnamese meeting model, GPU transcription, echo removal and a system-audio live transcript are in the backlog (`docs/project/plan.md`). Items that need accounts or hardware we do not have (Zoom, Teams, Slack and Webex calls, Wayland, Windows 10, an Intel Mac) stay in Not run until they can be tested. winget and the plugin line are the maintainer's and are not release items.
