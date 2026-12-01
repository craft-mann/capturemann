# Release 0.3.9: QA agent regression plan

Status: **draft, Dec 1, 2026.** This plan produces the "Fixed" section of the 0.3.9 release text (`docs/development/release-0.3.9-github-text.md`): QA agents try the candidates, every defect found becomes a numbered finding (`Q-1`, `Q-2`, ...), and each finding is fixed, answered or listed under Known limits. It follows the 0.3.5 and 0.3.6 QA passes (`verification/QA-0.3.5-*`) and sits **between** the maintainer's own try-out and the final `cm-regress` run (plan order, step 5). It does not replace `cm-regress` (`docs/development/regression.md`), which checks the shipped package by script.

**Wording rule.** A finding is "reproduced" only with steps and evidence in a report in `verification/`; never "verified" without one.

## 1. Rules for every QA agent (put these in each brief)

- **Consent.** Ask the maintainer before any real screen, microphone, camera or system-audio recording, any injected keystroke or mouse input, and any clipboard use. State which sensors are on, keep runs to 10 to 20 s, delete media afterwards and keep the text report. Where a case can use the synthetic fixture (`cargo run -p cm-daemon --example make_fixture -- --library <dir>`), use it instead. See `recording-tests-need-consent`.
- **Own data.** A private library per run (`CAPTUREMANN_LIBRARY`, `CAPTUREMANN_CONFIG_DIR`, `CAPTUREMANN_SOCKET`); never the maintainer's library or running app. No files in `/tmp`; use the scratchpad folder.
- **macOS app under test.** Ask the maintainer to close the dev app, then `make bundle-dev`, refresh `~/Applications/CaptureMann-dev.app` and test that. No copy of a DMG app, no re-signed helpers (`feedback-macos-regress-routine`). The DMG's own app is checked in the final regression, not here.
- **Measure before changing.** A QA agent reports; it does not change code. A suspected cause is written as a suspicion with the control test that would settle it.
- **No hardcoded cases.** A finding names a general behaviour, never one phrase or one recording.
- **Window-only screenshots**, never kill other processes, no private audio content in reports (counts and times only, as in the audio gate).

## 2. Systems and builds

| System | Build | Machine |
|---|---|---|
| macOS arm64 | `CaptureMann-dev.app` of the candidate commit | M4 Pro MacBook |
| Linux x86_64 (X11 and Wayland) | tarball or `.deb` of the candidate | ThinkPad T490, Ubuntu 24.04 |
| Linux aarch64 | `.deb` of the candidate | headless VM (no desktop-session cases) |
| Windows 11 | GitHub "Windows package" artifact of the candidate | ThinkPad T490 (boot into Windows) |

Not run (no hardware): Intel Mac, NVIDIA or AMD, Windows 10, SmartScreen, second monitor, mixed DPI, 16 GB Mac.

## 3. Passes

Each pass is one agent brief, one report `verification/QA-0.3.9-<pass>-<system>-<date>-claude.md` with findings in the 0.3.5 format (id, severity, steps, expected, actual, suspected area, evidence).

1. **Speakers (B4).** The cases of the audio gate sets in the app: English two-speaker, English meeting, Vietnamese meeting (6 speakers), a monologue, a recording with short interjections.
   - Press **Find speakers**: one speaker per word span, turns change at pauses, count matches the reference within the gate margin, interjections under 0.8 s are not erased when they are a real third speaker.
   - Run again on a recording that already has speakers: the old speakers stay until the button is pressed; pressing replaces them; undo restores them.
   - Rename, merge and recolour a speaker; export with speakers (Markdown, SRT/VTT, Word-style) and compare the number of speaker turns with the editor.
   - Hint count (2, 3, auto) and cancelling the job half-way.
2. **Transcript speed options.** Transcribe the same 15 s, 5 min and 20 min clips with each model choice ("Faster", Medium, Turbo), flash attention on and off if it ships. Check: word times still line up when playing (read-along follows the audio), no empty word times, no crash on short windows, cancel and resume, the model download and removal flow, the size shown in Settings → AI. Compare word error with the 0.3.8 baseline from the gate.
3. **Editor and carry-overs (1.1 to 1.3).**
   - Fix all and Find and replace with a replacement longer than the line: pieces start and end on word times, no piece shorter than a word, speaker turn count in an export unchanged; undo and redo; saving and reopening.
   - Replacement at the start and end of a line, in a line with punctuation first, and in Vietnamese with diacritics.
   - A cut speaker name in the 330 px panel shows a tooltip in every UI language (English, Vietnamese, pseudo-locale).
   - `fix_transcript_words` and `replace_in_transcript` over MCP and CLI: `lines_touched` equals the lines changed in the editor.
4. **Echo removal (B2), only if the spike is a go.** A call recording played through speakers (consent) and a headphone recording: the first gets an echo-free file and shorter transcript duplicates; the second gets no file and no change; the setting turns it off; originals unchanged (hashes); delete and export of a bundle with and without the third file; crash during the job leaves no half file.
5. **Whole-app regression by area.** One checklist per area using the existing manual scripts as steps: screenshots and annotations (`ANN-2`), Long Shot and Click Guide, Quick Capture bar (`QC-1`), screen recording and HUD (`REC-1`, `REC-5`), camera bubble (`CAM-1`), audio recording and editor (`VOC-1`, `VOC-2`), export (`EXP-1`, `EXP-2`), library and Needs attention, Settings (all pages, shortcuts, Agents & CLI), first run and upgrade from 0.3.8 (`UPGRADE-0.2` pattern: a 0.3.8 library opened by 0.3.9, bundles and speakers intact).
6. **Agents and CLI.** Every MCP tool listed in `docs/reference/tools.json` is callable with valid and invalid input and returns the shared error codes; tiers (Free, Confirm, locked) behave as documented; the CLI and MCP give the same result for the 0.3.9 items; `docs/reference/` is regenerated and matches.
7. **Soak and stress** (maintainer consent for the long ones). A 20 min recording stopped and transcribed; a 1 h audio file imported and transcribed (flat memory, peak recorded); kill -9 during recording and during a speaker job, then restart (recovery, no lost recording); disk nearly full; two jobs at once.
8. **Localisation.** The new strings in Vietnamese and the pseudo-locale on the changed screens: no cut text, no overlap, the width tests pass.
9. **Install and update.** Fresh install and replace-over-0.3.8 on each system (DMG drag, Windows installer, `.deb` upgrade); the version shown in About and `capturemann --version`; Agents & CLI state; uninstall leaves the library.

## 4. Findings flow

1. The agent writes the report and returns the finding list only.
2. The maintainer (or I, with the maintainer's agreement) triages each into: **fix in 0.3.9**, **answer** (not a defect, with the reason), **Known limit** (with the number), or **0.4.0**.
3. Each fixed finding gets a test that fails before and passes after, an acceptance-criterion id where one exists, and a line in the "Fixed" section of the release text in the user's words (what was seen, what happens now).
4. A fix is retested by the same pass on the next candidate; the finding closes only with that retest recorded.
5. Findings found in 0.3.8 behaviour that the plan did not touch are still listed (as Fixed or Known limit), so the text stays honest.

## 5. Order and exit

- Pass 1 to 3 on the first candidate with the code items; pass 4 after the B2 decision; passes 5 to 9 on the release candidate (the final tree after the gate), with the final regression (`cm-regress`, including the macOS tiers on the DMG's own app) after them.
- **Exit:** no open finding of severity high (crash, data loss, wrong speaker or word times, wrong export); every other finding fixed, answered or written under Known limits; reports stored in `verification/`, all PARTIAL with the not-run list above.
