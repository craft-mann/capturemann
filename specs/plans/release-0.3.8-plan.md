# Release 0.3.8: long audio made safe and measured, and a new audio editor (plan)

Status: **released Nov 30, 2026 (tag `v0.3.8`; see `release-0.3.8-status.md` and `docs/project/status.md`).** Written Nov 25, 2026 after the release of 0.3.7; restructured Nov 26, 2026 into Bugfix, Feature and Others. The maintainer's direction of Nov 25: 0.3.8 to 0.4.0 focus on the audio module, features and UI/UX. The roadmap is `specs/plans/audio-roadmap-0.3.8-0.4.0.md` (proposal): **0.3.8** makes long audio safe and measured and brings the audio editor to the level of the screenshot editor (this plan; the design is the canvas page "0.3.8 Audio", boards A0 to A4, https://claude.ai/artifact/FiiEkZwwjNHzs14DB6Q6CJ), **0.3.9** makes it faster and cleaner (Others, section 3), **0.4.0** adds the live and meeting features (Others, section 3). Everything in 0.3.8 is a precondition of the later two: without flat memory and a quality gate their changes cannot be judged. Every item states the end state and names where it was found; numbers marked *target* need a stored report before the release text may use them. Reports are in `verification/` (`*-0.3.7-*`).

**Ship rule (maintainer, Nov 26, 2026).** An item ships when its measured numbers are better than the 0.3.7 baseline (A2 gives the baseline); an item whose numbers are not better is held back and named in the release text. Targets below are what we aim for, not the line for shipping.

Item IDs (A1 to A6, 3a to 3g) are kept from the earlier draft so that references stay valid; the IDs are now listed under their new heading.

| Part | Items |
|---|---|
| 1. Bugfix | A3 (hallucination rule, closes D4), last word of a piece, Wayland placement, Long Shot first step, Edge second tab, `list_library` kind `guide`, Long Shot HUD Stop and Esc on macOS (1.5) |
| 2. Feature | A1 (flat memory for long audio), A6 (audio editor redesign, AU-1 to AU-8) |
| 3. Others | A2 (quality gate), A4 (spec hygiene), A5 (live-mode hardware gate), translations, `cm-regress`, release process and packaging, needs from the maintainer, after 0.3.8, not in 0.3.8, order of work |

# 1. Bugfix

Specs: `specs/features/07-ai.md` (AI-1, AI-8). The "Known open items after 0.3.7" of `docs/development/release-day-0.3.7.md`, one item each, then the findings of the public check.

## 1.1 Transcripts

### A3. One hallucination rule for every language (closes D4: invented words over room-only noise)

- Signals already computed are combined: the Silero speech share (`silero.rs`), the level against the room floor, Whisper's no-speech probability, average log-probability and words per second. Room-only audio has no speech reference, so the Silero share is the reference: a line over a stretch where Silero finds less than X % speech and the level is within Y dB of the floor is dropped or written as `[noise]`. X and Y are measured on the A2 probes and written into `specs/features/07-ai.md` with their numbers.
- The Vietnamese-only limit of the AC12 rule is removed once A2 shows English loses no real words (*target:* no more than 0.2 % of real words removed), on English and one more language.
- No phrase lists and no rule fitted to one recording (project rule). The known limit stays in the release text if no rule passes.
- Depends on A2 (its probes give X and Y).
- **Built Nov 26, 2026 (AI-1.AC17), `verification/benchmarks/hallucination-rule-0.3.8-2026-11-26.md`.** The shipped rule is level-only: a line of two or more words whose 80th-percentile 20 ms level is under Y = 5 dB over the room floor (the 10th percentile of the whole recording) is removed and written as `[noise]`, for every language, without a speech/room separation when the audio lasts 30 s or more. **The Silero share X was not measured** (the Silero model is not installed on the dev machine and nothing may be downloaded) and Whisper's own signals (no-speech probability, log-probability, words per second) did not separate invented from real lines, so the rule has no X. Measured against the 0.3.7 baseline (gate PASS, 74 numbers, 0 worse): invented words per hour English 178 to 30, Vietnamese 1823 to 648 (room 1710 to 338, muted 900 to 0, music 2940 to 1703); real words removed 21 of 10,217 (0.21 %, a little over the 0.2 % aim; all in the Vietnamese far-field set where WER fell from 29.3 % to 26.4 %), 0 of 5534 in English; WER and DER within the margins. The AC12 shape check stays Vietnamese-only (on English it removed 5 real AMI words and no invented ones). Known limits for the release text: music beds still get invented Vietnamese text (1703 per hour), the probes are synthetic, very flat speech under about 5 dB over the room would be written as `[noise]`.

### The last word of a piece

- The check that every word has an end after its start runs on a long real recording on all three systems, and any piece that fails it is fixed in the engine. It needs the maintainer's consent for a real recording. (0.3.5 G3.)

## 1.2 Quick Capture

### Wayland placement (3b)

- On a Wayland session the bar opens centred on the display and the after-capture bar under the captured area wherever the portal or the compositor allows it; where nothing can place them the spec says where they open (today the top-left on GNOME, Linux limits and AC12). Checked on GNOME Wayland on the ThinkPad. (0.3.7 not done; Linux QA N-3.)

## 1.3 Windows (3c)

- **Long Shot first step.** The first scroll step of Long Shot on Windows is not lost. The scroll-back that recovers it stays. (Windows F-9.)
  **Closed (maintainer, Nov 26, 2026).** Measured on the ThinkPad (`verification/QA-0.3.8-windows-long-shot-edge-2026-11-26-claude.md`): the first step joins; the second step overshoots by about 19 % and the scroll-back recovers it in every run, with no content lost. A moderate second step was tried and broke two repeating-content tests, so it was reverted; the existing test `lsreal_a_first_step_that_overshoots_is_scrolled_back_and_joined` covers the recovery.
- **Edge second tab (P-3).** A maximised Edge window with a second tab no longer ends Long Shot after 2 frames. It is tried again with the traces kept (`refused-NN.txt`, `trace.txt`); if it does not reproduce, the item is closed with the traces named in the report. (P-3, not reproduced in 0.3.7.)
  **Closed (maintainer, Nov 26, 2026).** 5 of 6 runs reached the end; the one `no_overlap` came from Edge's own first-run pop-up dimming the window and closing mid-run, so the stop with its reason is the designed result. Traces and report: `verification/QA-0.3.8-windows-long-shot-edge-2026-11-26-claude.md`.

## 1.4 Library and the daemon (3d)

- **`list_library` kind `guide` with status.** `list_library` with kind `guide` and a status filter returns the same captures in the daemon, the MCP tool and the CLI as the library page shows for Click Guides with that status chip; a test covers the three. (Open since 0.3.7.)

## 1.5 Long Shot HUD on macOS (reported Nov 26, 2026)

- **Stop and Esc do nothing; the HUD hangs.** **Cause found and fixed (Nov 26, 2026, from a live hang the maintainer left open).** A `sample` of the hung app showed the UI thread idle and the Long Shot run thread in `Stitcher::push` → `find_join_robust` → `Lines::near` for 92 % of the samples at 93 % CPU, with the HUD open for minutes: the join search (shifts x overlapping lines x line width) on a 4K Chrome window ran without looking at the Stop token, which the run only reads between frames. Fix: every shift loop of the stitcher checks a per-search time budget (10 s) and the run's cancel token (`long_shot::set_cancel`, set by the daemon's run); Stop and Esc end the search at once (the run ends `stopped_by_user` and keeps its frames), and a search that is only too slow ends as `no_overlap` with "the page was too large to line up in time". Test: `a_cancelled_token_ends_a_running_join_search`. Not done: making the search cheaper on very large windows (why the exact search failed on that page is not known; `CM_LONG_SHOT_DEBUG_DIR` would show), and a retest by hand in the app. Reported by the maintainer on macOS: a Long Shot of a browser page, the Long Shot HUD does not react to the Stop button or to Esc, and the HUD hangs (stays on screen). Not reproduced yet. Known: Auto scroll, Chrome, seen once (the maintainer is not sure whether it happens every run); the macOS version is not known. To find: reproduce with the dev bundle on the Mac in Chrome with Auto scroll, many runs (it was seen once), then Safari and Hand scroll; read the log for the HUD window and the run state (`long_shot_hud` lines); check that Stop and Esc reach the run in the loop that waits on a scroll or a settle (`stop()` in `crates/cm-capture/src/long_shot/run.rs` is asked at the top of each round and after a failed join, so a run stuck inside a scroll or a frame grab never sees it) and that the HUD closes when the run ends. First look (Nov 26, no repro): the frame settle wait is bounded (150 ms) and `stop()` is asked every round, so a stuck Stop points at a call that does not return (a macOS frame grab or a scroll) or at the HUD's own wiring, not at the settle loop. **Repro attempt (Nov 26, 2026, dev bundle 0.3.7, isolated library, fresh Chrome profile, fixture page, Auto scroll):** not reproduced. Run 1 ended `stopped_by_user` after 17 s with one frame, both steps `NoChange`; runs 2 and 3 ended `nothing_scrolled` (the wheel did not move the page although the page scrolls and is at the top: other windows on a busy desktop may sit in front of the area, or the input was not delivered); no stuck Stop was seen, and no key or click was sent. A hypothesis from the code, not tested: after a Stop the run still scrolls the page back to where it started and looks again (up to 3 corrections, each with a settle wait), and does not look at `stop()` while doing it, so on a long page the HUD stays up for several seconds after Stop or Esc and a second Stop does nothing. To test: a scripted scroller that is slow in `scroll_back` and a Stop during it; if it holds, skip the restore when the run was stopped by the user (or make it stoppable and close the HUD first). **Correction (maintainer, Nov 26, 2026): the HUD of a run started by the CLI or an agent is the passive HUD, a different surface from the HUD of a run started in the app, so the CLI run above says nothing about this bug.** The reproduction must start Long Shot in the app (⌥⇧4 or Quick Capture, Auto scroll, Chrome) and use that HUD's Stop button and Esc. Code read: the app's HUD stops with `cancel_delayed_capture(request_id)` and the passive HUD with `cancel_long_shots()`; Esc is `cancel_long_shots()` for both; both register the same long-run token (`register_kind(.., true)`), so a wrong id alone cannot explain a failing Esc. Since both Stop and Esc failed, look first for a run that never looks at its token (stuck in a macOS frame grab or scroll call) or for a stalled UI thread; a log taken during a hang (`desktop.log`, a `sample` of the app process) would show which. Related earlier fixes: Windows pass 3 finding 3 (Stop during a scroll stored `no_overlap`), `esc_follows_the_daemons_long_shot_events`. Done when a test reproduces the stuck case with a scripted scroller or source, and a Stop or Esc ends the run and closes the HUD within a set time on macOS, with the image kept.

## 1.6 Screenshot crop (reported Nov 26, 2026)

- **Enter in the Crop tool moved the crop and nothing looked cropped.** Reported by the maintainer: a region selected with the Crop tool, Enter pressed, the crop changed to a different region and the image was not cropped. Cause: Enter on the canvas is "place a default-size op of the active tool at the centre", which for Crop sets a centred 80 % rectangle over the one the user drew; and the Crop tool shows the whole image until it is left, so the crop never looked applied. Fix: with a crop set, Enter in the Crop tool applies it (the tool closes, the canvas shows the cropped image, the drawn rectangle is kept); with no crop yet Enter still places the default one; the panel text says "then press Enter to apply it". Test: `enter_in_the_crop_tool_applies_the_crop_that_was_drawn`. Not seen by eye yet; ANN-1 spec text to follow with the build.

# 2. Feature

Specs: `specs/features/05-audio.md`, `15-voice.md` (VOC-1, VOC-2), `07-ai.md` (AI-1, AI-8). Each item becomes acceptance criteria there before it is built.

## A1. Flat memory for long audio ("windowed audio", carried since 0.3.2)

- Transcribing and finding speakers decode the audio by window, never the whole file: at most one piece plus its margin (300 s, plus or minus 20 s) is held, and the piece cutter finds the quietest 100 ms from a small level index built in one streaming pass.
- Speakers always run by window (`speaker_engine/windowed.rs`, today used over 20 minutes), whatever the length, with the voice-print linking that keeps "Speaker 2" the same in hour 1 and hour 3. The whole-file run stays only as a measured comparison.
- The transcript and the speaker job never run at full size together: they run in sequence or share one decoded window.
- Windows are stitched without changes at the seams: no repeated or dropped word at a boundary and no speaker split in two at a boundary (the window overlap is raised, not the clustering threshold retuned; the 0.2.7 review measured 17 % to 36 % whole-versus-windowed disagreement as a stitching problem).
- Cancel works at any point and frees the memory at once.
- *Target:* a peak under 3 GB for a 4-hour recording with speakers on a 16 GB computer, with WER and DER within 0.5 points of today's on the existing long-audio reports (the 0.3.2 figure to beat is 11.7 GB for the 4 h 14 min Vietnamese meeting; the transcript alone was 4.3 GB). The benchmark is re-run with speakers on and its report stored.
- A long job shows its stage, percent, time left and memory in use, with a Cancel that works; partial results stay visible while it runs.

## A6. The audio editor redesign (design page "0.3.8 Audio", boards A038)

**Scope (maintainer, Nov 26, 2026): AU-1 to AU-5 first; AU-6, AU-7 and AU-8 were moved to 0.3.9 on the morning of Nov 26 and pulled back into 0.3.8 the same evening** ("fully follow the design": the first build deviated from board A1 and the maintainer asked for all of it). All eight items ship in 0.3.8, including the agent parity of AU-7 and AU-8. The panel tabs are **Speakers** and **Minutes**; the **Ask AI** tab of the board has no feature behind it before 0.4.0 (C5) and is not shown. **Speed, Suggestions and Output** (the old rail tabs) move to the player row (Speed) and the ⋯ menu / Export audio sheet so that no function is lost.

Specs: `15-voice.md` (VOC-2), `07-ai.md`; the design page is the reference for layout and states, and the requirements below are what is built. The audio editor keeps every function it has; this is layout, states and consistency. Agents keep the same tools (`transcribe`, `diarize`, `set_speakers`, `suggest_cuts`, `cut_segments`); naming a speaker in the app and `set_speakers` write the same names. **Agent parity (maintainer, Nov 26, 2026):** the transcript fixes (Fix this one, Fix all N), find and replace with Replace all, and the title suggestion each get an MCP tool and a CLI command with the same undo, confirmation and `agent:<name>` revision tagging; the tool count and `docs/reference` (`gen_agent_reference.py`) are updated. Speaker colour and the pause-review threshold are app-only view settings and have no tool.

- **AU-1 Transcript first (P1).** The transcript is the main column. The one-line caption card that repeats the transcript is gone. One player row at the bottom holds play, the time, the tools, zoom and the shortcuts button, above the tracks; the empty space under the timeline is gone.
- **AU-2 Turns, times and read-along (P1).** Turns are built from whole sentences: a new turn starts only when the speaker changes or after a pause longer than 2 s. Every turn shows its start time (click a time to jump there). While playing, the current turn has the speaker's colour on its edge, played words are bright, the current word is marked and the rest is dimmer; the view follows playback ("Following playback") until the user scrolls, and a click on a word plays from there.
- **AU-3 Speaker names and colours (P1).** Six calm colours in order (blue, green, amber, pink, violet, sky), one per speaker on the avatar, name, transcript edge and Speakers lane; the colour can be changed when naming. "Name this speaker" renames every turn of that speaker at once and says how many turns it renames; the Speakers panel lists each speaker's time and share. The Mic lane is labelled with the speaker's name alone (for example "Du Fei Lian"), not the device name and without "'s mic".
- **AU-4 Pause review (P1).** Suggested cuts are shaded on the waveform. "Review N pauses" in the player row opens a review bar: Pause i of N with its length and time, Hear it (Space, with a second either side), Keep (Tab, moves on), Cut (Enter), Cut all N, and a threshold of 1, 1.5, 2 or 3 s whose count updates. The timeline zooms to each pause in turn. After the review the bar says how many were cut and kept and the new length, with Undo (⌘Z); cuts are joined with a short crossfade and the transcript times move with them. Filler words ("um", "uh") in the same bar are later.
- **AU-5 Times, shortcuts, red (P1).** One time format everywhere: m:ss (0:52, 6:10), m:ss.d only in the player clock, h:mm:ss past an hour, no leading zero, and a range never ends past the total. One chord style (as 0.3.7); toolbar icons show their key in the tooltip, the full list is behind the keyboard button and "?", and nothing is shown twice. Red means recording only; selection uses the neutral highlight, as in the screenshot editor. Space, J K L, M, I, O and Backspace keep their meaning, and the Speakers, Mic and System lanes keep their order.
- **AU-6 Panel and menus (P2).** Panel tabs are labelled (Speakers, Minutes, Ask AI; markers are listed under Speakers with their times). Downloads are one **Save as** menu (TXT, SRT, VTT); **Re-generate** lives in the more menu and asks first, saying what will be replaced (fixed words and speaker names are kept). One surface per area with thin dividers, no cards inside cards.
- **AU-7 Misheard words and find and replace (P2).** Words with low confidence have a dotted underline; clicking one opens a small editor with Play, the word, **Fix this one** and **Fix all N**; fixes go into the transcript, SRT and VTT and never change the audio. Find and replace (⌘F, Ctrl+F) shows the match count, steps through matches and has Replace all.
- **AU-8 Suggested title (P3).** A small AI suggest button sits next to the title box (as YouTube offers). It runs only when pressed: the local text model suggests a title, shown for the user to accept or edit; nothing is renamed or generated on its own. The suggestion is made on this computer and uses the transcript when there is one; without a text model the button says so and offers the AI page.
- **Decided (maintainer, Nov 25, 2026).** Recordings with speech (video) get the same transcript-first layout later, with the video editor upgrade after 0.4.0; editing text to cut audio (delete words, the audio follows) is later; Minutes and Ask AI stay separate tabs; the Mic lane shows the speaker's name alone; the suggested title is a button, not automatic (AU-8).
- **Transcript card chrome (maintainer, Nov 26, 2026, from a screenshot of the first build).** The first AU-1 build kept the old card: a big title, a separate meta line, large language chips, a hint and a bottom row of Save a copy, TXT, SRT, VTT, Re-generate and Speaker names left about two lines for the transcript. Board A1 has one title row ("Transcript · English · 2 speakers · 6:10"), one toolbar row (language, Translate…, **Save as**, **⋯**), the follow pill, and the list takes the rest; so the **Save as** menu (TXT, SRT, VTT) and the **⋯** menu (Re-generate, Speaker names) of AU-6 item 6 "Calmer chrome" are part of AU-1 (built first as a row under the toolbar; the design's drop-down comes with AU-6).
- **States and text.** Every 0.3.8 state on the design page (playing, naming, pause review, after the review; the misheard word and find and replace states belong to 0.3.9) exists and has a test of its text and layout; every new string is translatable (English and Vietnamese) and holds under the pseudo-locale; every new control is reachable by keyboard and has an accessible name.

# 3. Others

## A2. An audio quality gate in `cm-regress`

- Public, reproducible sets, with licences checked before use: English (the held-out clips already used from PriMock57, CC BY 4.0, plus AMI meeting excerpts, CC BY 4.0); Vietnamese (FLEURS vi_vn, CC BY 4.0, made far-field with room impulse responses, room noise and overlapping speakers, a synthetic mix as the review brief asked); hallucination probes (room-only clips, muted stretches and music beds, expected result no words).
- Reported per release and per system: WER, DER, the speaker-count error, words invented per hour of non-speech, time against real time, and peak memory. The reports go to `verification/benchmarks/`.
- The gate fails when a number is worse than the last release by more than a margin, per metric and per language, set from the run-to-run spread of three runs of the 0.3.7 baseline, so a change that helps English cannot silently hurt Vietnamese (the 0.2.7 speaker retune did).
- The maintainer's real meetings stay private: the gate reads a local folder of reference transcripts when one exists and never stores its content.
- The first run gives the first Vietnamese DER and the speaker-count error on the Vietnamese meeting (7 to 8 found for 6); these are measured in 0.3.8 and improved in 0.3.9.

## A4. Spec and status hygiene

- AUD-1, AUD-2, AUD-3 and AUD-6 state the Windows and Linux facts as shipped (WASAPI process loopback, PipeWire, the 0.2.8 and 0.3.0 hardware runs); VOC-3 moves from Draft to a real spec (0.4.0, C1).
- "Windowed audio" is defined in the spec (A1), so the item stops being carried over without a definition.
- `specs/features/09-library.md` describes the 0.3.7 sidebar and filter bar (SB-1 to SB-7 of `release-0.3.7-plan.md`).

## A5. The live-mode hardware gate

- The 20-minute live-mode check runs on Windows and Linux (the ThinkPad; consent given Nov 26, 2026) and on macOS (Apple Silicon; ask for consent before this run), Linux on X11 and Wayland, measuring CPU, memory, dropped live pieces and the time from Stop to the final transcript. Reports are stored. No user-facing change in 0.3.8; it unblocks 0.4.0 C1. There is no Intel Mac in the lab (maintainer, Nov 25, 2026): the Intel Mac run is not done until the maintainer says one is available. It is a known limit named in the release text, and Intel Mac problems are fixed from user feedback.

## 3e. Translations

- **Vietnamese.** The 16 strings still untranslated (3660 of 3676 translated, `cargo run -p cm-i18n -- coverage`) are translated, and the draft strings (375) are listed for the maintainer's review. `cm-i18n check` passes.

## 3f. The regression suite (`cm-regress`)

- **`installer.silent` baseline.** The Start-menu check compares the entries after the uninstall with the entries before the install and flags only entries that appeared with the install. A shortcut that existed before the run (a lab dev install's `CaptureMann (dev).lnk`) is never reported as left behind. (Windows public check, Nov 25, 2026: the case failed on that shortcut and passed once it was moved away.)
- **Screen Recording not granted (macOS).** When the package under test has no Screen Recording permission, the cases that need it skip with a message naming the permission, instead of failing with `permission_missing`, and the report header says so. (macOS public check, Nov 25, 2026: 9 failures on an app copy in `/tmp`.)

## 3g. Release process and packaging

- **APT listing.** `apt list -a capturemann` on an amd64 computer does not list arm64 rows, or `linux-apt.md` says why it does (the sources file names both architectures). (0.3.6 QA, cosmetic.)
- **winget.** The pull requests 472327, 477195 and 483031 are open and no 0.3.7 pull request exists. This is an account matter; the state is recorded in the release text and the README once the moderators answer.
- **Public check on the DMGs.** The macOS regression of the release is run on the notarized DMG's app copy with a Screen Recording grant, as in 0.3.6; a `brew install` test runs in a throwaway location. (0.3.7 not run.)

## Needs from the maintainer

- **A2 data:** approved (Nov 26, 2026): AMI excerpts and synthetic far-field FLEURS mixes. The 5-minute hand-corrected stretch of a real Vietnamese meeting stays private and out of the repository. Sources for room impulse responses, noise and music beds are named and their licences checked before use (candidates: OpenSLR RIRs, MUSAN).
- **A1, the last-word check and A5:** consent given (Nov 26, 2026) for real recordings on the Windows and Linux laptop (the ThinkPad). Not given for the macOS run: ask before it.

## After 0.3.8 (roadmap sections 4 and 5; not in this release)

**0.3.9, faster and cleaner audio:** GPU Whisper on Windows and Linux through Vulkan with a processor fallback, a setting that shows the device and a switch to force the processor, and flash attention and a quantised Turbo measured on the A2 set (B1); echo removal from the microphone track using the system track as the reference, as a post-process that leaves the masters alone (B2); compact FLAC masters after Stop (B3); speaker turns aligned to words and clustering with an estimated speaker count, adopted only where it wins on the A2 gate for both English and Vietnamese (B4); voice clean-up on export (B5).

**0.4.0, meetings and live:** live transcript as Preview (C1), recording one app's audio (C2), noticing when a meeting starts (C3), remembered voices as opt-in biometric data (C4), asking the library (C5), a slot for the CraftMann Vietnamese meeting model (C6).

## Not in 0.3.8

Everything under "After 0.3.8", new features beyond audio, and the 0.3.7 "Not run" list that needs a system the lab does not have: Intel Mac hardware (a known limit until the maintainer says a machine is available; fixed from user feedback), Windows 10, SmartScreen, a second monitor, mixed DPI, NVIDIA and AMD encoders, KDE.

## Order of work and exit

A2 (Others) starts first: it produces the baseline every other item is measured against. A1 (Feature) follows, then A3 (Bugfix; its X and Y come from A2's probes). The other Bugfix items, A4, A5 and the rest of Others run in parallel on disjoint files; the Windows items (1.3) and A5's Windows run need the ThinkPad on Windows, Wayland (1.2) and A5's Linux run need it on Ubuntu. During development only fmt, clippy and the tests of the touched crates run. After development the maintainer tries the build by hand; every item is fixed or answered with a line in the release text. Then the full gate runs once on the final tree (fmt, clippy, tests, `cargo deny`, Trivy), the Windows package workflow, the Linux and macOS builds, and `cm-regress` on the final files of each system, stored in `verification/`.
