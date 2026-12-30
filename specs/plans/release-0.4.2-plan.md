# Release 0.4.2: plan

Status: **opened Dec 30, 2026 at the maintainer's request.** The first item comes from a try-out of tinyasr on Dec 30 (`verification/benchmarks/live-engine-tryout-tinyasr-0.4.2-2026-12-30.md`, PARTIAL); the fixes come from the 0.4.1 release (`docs/development/release-0.4.1-github-text.md`, Known limits and Not run). Board `release-0.4.2-status.md` is written at kick-off.

**Rules as in 0.4.1.** The ship rule (a change to what a transcript contains ships only when its measured numbers are not worse than the 0.4.1 baseline on the audio gate, and better where the item says so), the wording rule (never "verified" without a report in `verification/`; say "tested with fakes" or "reported"), the QA consent line (real microphone, camera and screen runs need the maintainer's consent; the ThinkPad is the maintainer's lab and may be used freely), "no hardcoded cases" (general techniques only), plain final requirements with no size estimates, and the full gate once on the final tree. The release text uses the order New, Changed, Fixed, Known limits.

## New

### N1. A faster live transcript engine (tinyasr)

What the try-out showed (one Mac, an M4 Pro, and the ThinkPad T490 on Windows 11; generated speech with a known script, plus four of the maintainer's own recordings read without a checked text):
- On generated speech the live reader (Whisper `small`, as shipped) made 0 errors in 70 English words twice and 12 errors in 75 Vietnamese words; tinyasr made 0, 1 and 0.
- tinyasr shows a word about 0.3 to 0.4 s after it is spoken; the live reader shows a phrase 2.8 to 3.6 s after it ends on the ThinkPad (1.2 s pause plus 1.0 to 2.7 s of reading).
- On the ThinkPad tinyasr runs English at 3.7 to 4.3 times real time and Vietnamese at 1.4 times with 4 threads (slowest single push 397 ms against a 320 ms chunk): Vietnamese has little margin there.
- On real recordings the two engines differ on about 20 % of words; on the differences read by eye tinyasr was right more often in Vietnamese and the two were level in English. There is no checked text for them yet.
- Licence: the library and the model files are Apache-2.0; the models were trained on YODAS v3 (CC BY 3.0), so the credit goes into `NOTICE`; Silero VAD is MIT.

Requirements:
- **Measure before building.** A short English and a short Vietnamese recording with a transcript the maintainer has checked (1 to 2 minutes each, plus a nearly silent microphone and a room with a music bed) are read by both engines; the word errors, the delay and the invented lines are stored in `verification/benchmarks/live-engine-0.4.2-<date>.md`. The tool is the `cm-ai` example `live_engine_compare` (feature `tinyasr`, the vendored crate in `vendor/tinyasr`): it runs the live reader as shipped and tinyasr on one recording and prints word errors (the project's scoring, with and without tone marks), reading speed and delay for each. The integration below is built only when tinyasr is not worse than the live reader on English, better on Vietnamese, and does not invent more lines on a nearly silent microphone (the 0.4.0 known weakness).
- The live transcript (`ai.live_text`, still a Preview) reads with tinyasr when its model for the recording's language is downloaded, and with Whisper otherwise. The transcript made after Stop is unchanged and still uses Whisper.
- Words appear while they are spoken and are corrected as more sound arrives; a line is final at the pause or end-of-turn the engine reports. Lines keep the shape the live transcript has today (`get_live_transcript`, `capturemann ai transcript <id> --live`, the bar and the editor panel), so agents and screens do not change.
- One language per recording, taken from the recording's language setting; with no language chosen the existing language lock picks it. A language tinyasr does not have uses Whisper.
- A machine that cannot keep up says so in the live panel and falls back to Whisper; the transcript never silently lags. Vietnamese on the ThinkPad is the test of this rule.
- The engine is the pinned Rust crate vendored in `vendor/` (the pattern of `vendor/sherpa-onnx`: the Cargo build downloads nothing), created and destroyed through one guard module like the Whisper and sherpa objects, with no `target_os` outside platform code. `cargo deny` stays clean and `THIRD_PARTY_LICENSES.md` and `NOTICE` carry the licence and the YODAS credit.
- Models (about 30 to 38 MB each, one per language group, plus the VAD file) are downloaded only when asked, with the confirmation dialog of every model download (name, size, licence, where saved), a pinned SHA-256, resume and `cancel_job`; the settings page lists them next to the other models; a tool pair like `download_model` and `remove_model` (or those tools with a new kind) carries them for agents and the CLI, with the same behaviour and the same tier.
- Memory stays near 120 MiB for one model; the live reader stays under 30 % of one core on the M4 Pro, and the 20 minute run on each system reports the share of lines dropped (0.4.0: 2 on Windows; 0.4.1 target: 0).

## Fixed

### F1. Live transcript, the parts not run in 0.4.1
- The live delay end to end on macOS and Windows with a person's voice, across a language change, and over a 20 minute recording, with the engine that ships (Whisper or tinyasr), stored as `L1-*-0.4.2-live-*` reports.
- Wording of the live panel when the engine falls back or cannot keep up (see N1).

### F2. Ask AI
- Ask AI is read with the real models on Windows and Linux (0.4.1 ran only the switch-off case there); the answers are read by a person and a report states the result per system.
- Memory: the search helper is stopped before the answer helper starts, so the two do not hold about 6 GB together.
- An answer asked right after a transcript edit waits for the index to follow (0.4.1 Known limit), or says that the index is catching up.
- A fresh question set, written without looking at the earlier one, on two or three recordings of the maintainer's choice, English and Vietnamese; the numbers are compared with `verification/benchmarks/ask-retrieval-0.4.1-2026-12-23.md` and any answer that names the wrong person is listed.
- Per recording, in the Ask AI tab: the chat is kept with the recording (the New chat button starts another) and a short list of question templates; board A1 of the design canvas is the style. Questions across all recordings, the library page and boards A3 and A4 are not in 0.4.2 (maintainer decision of Dec 29, 2026: they need a bigger plan).

### F3. Smaller items
- `ipc::tests::r2_7_stale_socket_is_replaced_live_one_is_not` failed once in the 0.4.1 gate and passed alone and in four repeats. Find the race (a socket path or timing shared with another test) and make the test deterministic; no `#[ignore]`.
- The Windows files are not code-signed (SmartScreen warns); winget and the plugin line are the maintainer's and are not release items.

## Regression and manual tests

- `cm-regress` gets, for each item that has a package-level behaviour: `ai.live_engine_setup` (the live engine's models are listed, a download asks for confirmation, a missing model falls back to Whisper and says which engine reads; no model is downloaded in the standard tier); `ai.live_engine_stream` (hardware tier, opt-in: a generated speech file played into a private session through the daemon's test input, the first words show within 1 s of being spoken and the final lines match the script within the agreed error count; skips when the models are not on disk); `ai.ask_real` (full tier on Windows and Linux when `CM_ASK_*` files are on disk: one question, a cited answer, a not-found question; skips otherwise). The existing `ai.ask_setup` and `mcp.tools_list` cases are updated for the new tool count.
- The audio gate (`cm-regress --tier audio`) gets a live-engine part: the generated English and Vietnamese files and the checked recordings of N1, with word errors, delay and the real-time factor per engine, compared with the stored baseline; it is the measurement that decides the ship rule.
- Unit tests with fakes: the engine guard (create and destroy, one lock), event parsing (`commit`, `replace`, `partial`, `eou`), the choice of engine per language and per downloaded model, the fall-back when the engine is too slow, and the Ask index wait after an edit. The `ipc` test of F3 is repeated 50 times in the gate run.
- Manual: `tests/manual/VOC-3.md` and `M2H-LIVE.md` get a section for the tinyasr engine (a person's voice, English, Vietnamese, a language change, a call with background music); `tests/manual/ASK-1.md` gets the saved chat and templates.
- Release-time runs as in 0.4.1: `cm-regress` full on the final files of each system, stored in `verification/`.

## Not in 0.4.2

Remembered voices, the Vietnamese meeting model, GPU transcription, echo removal and a system-audio live transcript stay in the backlog (`docs/project/plan.md`). Tinyasr's language identification (`tinylid`) and its paragraph model (`tinypar`) are not used. Items that need accounts or hardware we do not have (Zoom, Teams, Slack and Webex calls, Wayland, Windows 10, an Intel Mac) stay in Not run until they can be tested.
