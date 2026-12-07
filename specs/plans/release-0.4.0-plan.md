# Release 0.4.0: meetings and live transcripts (plan)

Status: **scope confirmed by the maintainer, Dec 5, 2026** (reviewed the same day; decisions are written into the items). Written after 0.3.9 was released and checked (tag `v0.3.9`, cask and APT updated, install-over-0.3.8 tests stored for Windows and Linux x86_64). Sources: `specs/plans/audio-roadmap-0.3.8-0.4.0.md` section 5, the Known limits and Not run lists of `docs/development/release-0.3.9-github-text.md`, and the findings of the 0.3.9 release days. Board `release-0.4.0-status.md` is written at kick-off. Release text draft: `docs/development/release-0.4.0-github-text.md`, written as the work lands.

The release text is written from this plan in the order **New, Changed (enhancements), Fixed, Known limits**, so the plan uses the same headings.

**No cut for time.** 0.4.0 is a major release and waits for its items (maintainer, Dec 5): no item is moved to 0.4.x to make a date. An item leaves the release only by its own rule: a measurement that does not beat the baseline (ship rule), or a spike that ends in no-go (N7).

**Test machines.** An Apple M4 Pro MacBook, one Intel ThinkPad (UHD 620; Windows 11 and Ubuntu 24.04) and the aarch64 VM. No NVIDIA or AMD machine, no Intel Mac.

**Ship rule (as in 0.3.9).** A feature that changes what the transcript or the recording contains ships only when its measured numbers are better than the 0.3.9 baseline on the audio gate (`cm-regress --tier audio`); otherwise it is held back and named in the release text with the number. A spike ends in a written go or no-go with numbers, and only a "go" turns into work.

**Wording rule.** Never write "verified" without a stored report in `verification/`.

**Scope rule.** 0.4.0 is the meetings release: what happens during and around a call. Every new feature is off by default, and the live transcript (N1), the meeting notice (N3) and remembered voices (N4) are marked **Preview** through the feature registry (a label and a Send feedback button); one-app audio (N2) is not. Items that need hardware we do not have (NVIDIA, AMD, Intel Mac) stay out.

## New

### N1. Live transcript while recording (VOC-3, Preview)
- Built to `specs/features/15-voice.md` VOC-3, AC1 to AC10; this item names only what the release adds. Audio recordings only: a screen recording with a microphone gets no live transcript in this Preview (VOC-3 out of scope).
- An expandable panel on the audio HUD shows the last few lines while recording; a click on a line adds a marker there; a "Live" pill shows that it is on.
- Live text uses a small model (base or small). The final transcript after Stop uses the model the user chose and replaces the live text.
- The panel never blocks or degrades the recording: when the machine is behind, live pieces are dropped, not queued.
- The live text and the transcript read the microphone only; the panel and the release notes say that other people on a headset call are not in them. System audio is a later release (maintainer, Dec 7).
- Off by default. On a laptop on battery the panel says so and offers to wait until Stop.
- Measured targets (from VOC-3): text within 3 s of the pause that ends a phrase (at most 13 s after the start of unbroken speech); under 30 % of one core on the M4 Pro with base. The ThinkPad numbers are reported, not promised, and include the share of live pieces dropped over a 20 minute recording (live reading competes for the CPU with the recording, and the 0.3.8 A5 Stop-to-ready time on the ThinkPad was over an hour).
- Agent: `get_live_transcript { recording_id, since? }` and `capturemann ai transcript <ID> --live [--since <s>]`: a flag on the command of `get_transcript`, as `--words` is (a read goes under its area's command and variants are flags; a `live` subcommand would clash with the recording id). The CLI and MCP reference pages and VOC-3's agent-interface line name it.
- Not part of this item: a finished transcript within 30 s after Stop (still not met on any system; the live text is the 0.4.0 answer for audio, the number is reported again).

### N2. Record one app's audio (C2)
- In the Record sheet, under System audio: **All sounds** or a chosen app (the list of apps playing sound now).
- Windows: process loopback in include mode (the code has exclude mode today). macOS: ScreenCaptureKit application filter. Linux: PipeWire output node of the application.
- Agent: `start_recording { system_audio: { app } }` and `--system-audio-app` on the CLI; the VOC-1 scope note that excludes this is changed.
- A system where the app cannot be filtered says so in the sheet and records all sounds only when the user chooses it.
- Windows process loopback needs Windows 10 build 19041 or later; an older build offers All sounds only.
- A browser is one app: choosing Chrome or Edge records every tab of it, not only the call. Named in Known limits.

### N3. Notice when a meeting starts (C3, Preview)
- One quiet notification, "Meeting detected in Zoom. Record audio?", with **Record** and **Not now**, and a per-app **Never ask**. The detected app is preselected as the audio source of N2.
- Notices: the microphone becomes active in Zoom, Teams, Meet in a browser, Slack huddles or Webex. macOS: microphone-in-use APIs. Windows: the audio session list. Linux: PipeWire stream events.
- Never records without a click. Off by default; the consent line of VOC-1 is shown as before. No telemetry and no network.
- Needs N2 to be useful; if N2 slips on a system, N3 is held on that system.
- A meeting in a browser is seen as the browser using the microphone: the notice names the browser ("Microphone in use in Chrome"), never "Meet", because any tab can be the one using it. Named in Known limits.
- No notice for CaptureMann's own microphone use or while a recording is running.
- macOS before 14, where the system does not say which app uses the microphone: no meeting notice. The Settings switch is unavailable with "Needs macOS 14 or later"; recording, one-app audio (N2) and the live transcript work as before. The exact first version (14.0 or 14.2, Core Audio process objects) is confirmed on a real machine during the work, and the text names it. Named in Known limits.

### N4. Remembered voices (C4, Preview)
- Marked Preview: a wrong name is worse than "Speaker 2" and the threshold rests on a few sets, so the label tells the user to check names, with a Send feedback button.
- After renaming "Speaker 2" to "Lan", the app offers "Remember Lan's voice". Later recordings label a matching speaker "Lan?" for the user to confirm.
- Confirmed by the maintainer (Dec 5). The offer says plainly that a voice print is stored and that the person whose voice it is should agree; nothing is remembered without that click.
- Voice prints are biometric data: opt-in per person; stored only on this computer, in the library database; listed and deletable in Settings; never exported, uploaded or given to agents (tools return names, not prints).
- Voice prints are the one library item kept only in the database, on purpose: a bundle never carries them, so no export, copy or Drive upload of a recording does. A library re-index or rebuild keeps them.
- Agent and CLI, as for every user action: `remember_voice { recording_id, speaker }`, `list_voices`, `forget_voice { name }` and matching CLI commands named by the current convention (fixed in the spec). They take and return names only; `forget_voice` is Confirm, as delete.
- A wrong name is worse than "Speaker 2": the match threshold is set on the audio gate speaker sets, and the rule is to keep "Speaker 2" when unsure. A threshold tuned on one recording is not accepted; one set stays unseen until the final measurement. The threshold set needs the same people across several meetings: the AMI IS1009 series (a to d).
- Design: the offer, the "Lan?" confirmation and the voices list in Settings follow `design/CLAUDE.md`; when a surface needs a new layout, it is drawn first as a canvas design in Claude Design and built from it.

### N5. Ask your recordings (C5)
- Questions across the library, answered by the built-in text model with links to the moments: "What did we decide about pricing last month?"
- Retrieval over transcript chunks (the existing transcript search, LIB-1, plus a small local embedding model whose licence is checked first). Embeddings are computed by the built-in engine's `llama-server` (AI-7), so no new runtime is added. Every answer carries citations that are checked against the transcript the same way AI-9 checks report citations; "Not found in your recordings" when nothing matches.
- Tested on all three systems with a downloaded text model; 0.3.9 did not run its text-model features (action items) on Windows and Linux.
- Agent: `ask_library { question, kinds?, since? }` and `capturemann ai ask`. Needs the text model downloaded; says so when it is not.

### N6. Moved out of 0.4.0
- The slot for the CraftMann Vietnamese meeting model (roadmap C6) is not in this release (maintainer, Dec 5). It is planned in a later release when the model is published; the id N6 is kept so the other items keep their numbers.

### N7. GPU transcription on Windows and Linux (spike)
- Moved from 0.3.9: a Vulkan path for whisper.cpp. We have no NVIDIA or AMD machine, and the Intel UHD 620 could not reach the goal.
- Spike only, time-boxed, ending in a written go or no-go: does the Vulkan build run and give the same words on the Intel graphics and on the aarch64 VM's software path, and is any machine available to measure a real GPU? If no machine, it is a no-go and stays a Known limit. No feature without a measurement.

## Changed (enhancements)

- **E1. Clear voice never overwrites a plain export.** An export with Clear voice on gets its own file name, so a plain export of the same recording in the same folder is kept.
- **E2. Chapters dropped are said.** When chapters cannot be written because the FFmpeg in use has no `ffmetadata` demuxer, the Export audio sheet and the CLI/MCP answer say so instead of exporting without them.
- **E3. Linux upgrade replaces the running daemon.** The `.deb` upgrade (and `install.sh` over an old install) stops a running `cm-daemon` or says in its last line that one is still running the old version. Found on Dec 5 in the 0.3.9 install test: after the upgrade the 0.3.8 daemon kept answering as 0.3.8, and after `purge` it kept running from the deleted folder.
- **E4. Dropped** (maintainer, Dec 7): the avatar tooltip is not part of 0.4.0; the id is kept so the other items keep their numbers.
- **E5. Windows packaging.** The "NOT RUN ON WINDOWS YET" lines of the Windows packaging scripts (`packaging/ffmpeg/build-windows.sh`, the sherpa fetch script, the installer, `build-windows.ps1` and their READMEs) are corrected; each says what runs where.
- **E6. Audio-gate speed margins** measured again on a quiet machine (nothing else running) and narrowed; the report names the machine.
- **E7. Music beds.** The Silero check on top of the level rule was measured in 0.3.9 (`verification/benchmarks/music-beds-silero-0.3.9-2026-12-01.md`): it removed every invented word on the music and room probes (Vietnamese music 1,702 per hour) but also 0.5 to 1.4 % of real words. This release tries the next step named there: the Silero check combined with the recogniser's word confidence, so a line is dropped only when both doubt it. It ships only if it wins on the gate for English and Vietnamese; otherwise the number stays in Known limits.
- **E8. Echo from speakers.** The 0.3.9 spike (`verification/L1-0.3.9-echo-spike-aec3-2026-12-01-claude.md`) removed 97 % of repeated words but cost the local speaker 8 points in double talk. Try once more with the double-talk guard as the first test; ships only if it removes at least 80 % of the far-end words **and the local speaker's words kept are not worse** than without it, in double talk too (the 0.3.9 rule, kept by the maintainer on Dec 3 and Dec 5; no margin); otherwise it stays a Known limit. Build cost to include: on Windows x64 it builds only with four patches, and a vendored crate is needed on every system because meson downloads abseil at build time.

## Fixed

- **F1. Windows `rec.screen_cursor` after boot.** The first recording after a boot ran at 15.4 fps; the rerun passed. That first run also used an out-of-date test program (it failed `mcp.tools_list` too), so the cause is open: the test program, first-use encoder start-up or the machine. Repeat with the current test program on a freshly booted laptop; fix it if it is ours, or write the cause in the regression doc.
- Fixes from the 0.4.0 QA passes (findings `Q-1`... of `release-0.4.0-qa-plan.md`) are added here as they are found; the Fixed section of the release text is written from them.
- Anything the maintainer finds by hand on the first candidate is fixed or answered before the final tree.

## Known limits carried over (stay in the release text unless an item above removes them)

- Speaker finding can merge two voices or split one; no model or clustering change beat the current engine in 0.3.9.
- No "Faster" transcript model (quantised Turbo is worse on Vietnamese).
- Clear voice changes what a speech recogniser hears; it is for listening.
- Loudness: a very quiet recording is lifted by 30 dB at most, so it can land below the target.
- Action items: due dates are exported only when the report holds them as `YYYY-MM-DD`.
- New with N2 and N3: a browser is one app (every tab is recorded; a meeting in a browser is noticed as the browser).
- The meeting notice (N3) needs macOS 14 or later.
- Quick Capture bar on Wayland opens top-left; Preview features: Quick Capture, Long Shot, Click Guide, Boards (plus N1, N3 and N4).
- Windows files are not code-signed (SmartScreen will warn).
- Winget has no accepted package yet.

## Checks that 0.3.9 did not run (done in this release)

- Whole-app QA by area and the soak (passes 5 and 7 of the 0.3.9 QA plan), including the 20 minute recording and `kill -9`.
- By ear or by eye: chapters in a podcast app; Clear voice and the limiter on a very quiet recording; `.ics` in Reminders and Outlook; the to-do file in Thunderbird.
- Replace-over-0.3.8 install on macOS (the DMG over the app), the Windows wizard and the app window after an upgrade on Windows and Linux (needs the desktop session, not ssh).
- Windows 10, a second monitor, mixed DPI, Wayland (one pass on the ThinkPad), a 16 GB Mac for long recordings.

## Release items

- Version 0.4.0 in `Cargo.toml`, the README, the plugin file and the compare pages; CHANGELOG date at the end.
- Spec rows for each new item (`specs/features/15-voice.md`, `specs/features/07-ai.md`, `specs/02-agent-interface.md` for the new tools), acceptance criteria with ids, tests with fakes, a manual script in `tests/manual/` where automation cannot decide, and strings in `locales/vi.po` as drafts listed for the native reader. The MCP tool count and the CLI and MCP reference pages in `docs/reference/` are regenerated.
- **QA passes** in `release-0.4.0-qa-plan.md` (written at kick-off): features first on a candidate, whole-app and soak on the release candidate.
- **Real recordings in QA** (maintainer consent, Dec 5): the live transcript, one-app audio and the meeting notice are tested with real microphone and system-audio recordings, including a real call, and E8 with a call played through speakers. Runs are kept short and one at a time, and the recordings are deleted after the numbers are stored; nothing private goes into `verification/`.
- **Regression:** `cm-regress` on the final files of each system (Windows CI package, Linux x86_64 and aarch64, macOS DMGs), audio tier included, and the DMG's own app on macOS (screen, recording, desktop cases). An install-over-0.3.9 test on Windows and Linux with the public files, stored.
- **Gate once** (fmt, clippy, tests, `cargo deny`, Trivy) on the final tree.
- Files and process as 0.3.9 (`docs/development/release-day-0.3.9.md` pattern): 25 assets, `scripts/check-release-assets.sh`, minisign for Linux, DMGs built and notarized by the maintainer, Windows from the GitHub "Windows package" workflow, then Homebrew, APT and winget.

## Needs from the maintainer

- Listening to Clear voice and the limiter, and the by-eye checks above.
- The Vietnamese native review of the new drafts before the build.

## Order of work

1. Small items with code and tests only: E1 to E5.
2. Measurements that need free machines: E6, E7, F1, then the spikes N7 and E8 (each ends in a stored result or go or no-go).
3. N2 (app audio), then N3 (needs it); N1 (live transcript) in parallel on the audio side.
4. N4 and N5 once the speaker and search measurements are in.
5. First candidate: QA features pass; findings triaged and fixed.
6. The maintainer tries the build by hand; every comment is fixed or answered.
7. Final tree: gate once, release candidate, whole-app QA and soak, `cm-regress` on the final files, release text, tag, draft for the maintainer's review.
