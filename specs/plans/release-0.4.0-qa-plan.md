# Release 0.4.0: QA agent regression plan

Status: **written at kick-off, Dec 5, 2026.** This plan produces the "Fixed" section of the 0.4.0 release text (`docs/development/release-0.4.0-github-text.md`): QA agents try the candidates, every defect found becomes a numbered finding (`Q-1`, `Q-2`, ...), and each finding is fixed, answered or listed under Known limits. It follows the 0.3.9 QA plan; what changes is the feature passes and the recording consent.

**Wording rule.** A finding is "reproduced" only with steps and evidence in a report in `verification/`; never "verified" without one.

## 1. Rules for every QA agent (put these in each brief)

- **Consent.** The maintainer agreed on Dec 5 to real microphone and system-audio recordings for the live transcript (N1), one-app audio (N2) and the meeting notice (N3), including a real call, and to a call played through speakers for E8. Those runs are short, one at a time, and the media is deleted once the numbers are stored. **Anything else still needs a question first:** screen or camera recording, injected keystrokes or mouse input, clipboard use. Where a case can use the synthetic fixture (`make_fixture`), it does.
- **Own data.** A private library per run (`CAPTUREMANN_LIBRARY`, `CAPTUREMANN_CONFIG_DIR`, `CAPTUREMANN_SOCKET`); never the maintainer's library or running app. No files in `/tmp`; use the scratchpad folder.
- **macOS app under test.** Ask the maintainer to close the dev app, then `make bundle-dev`, refresh `~/Applications/CaptureMann-dev.app` and test that. No copy of a DMG app, no re-signed helpers. The DMG's own app is checked in the final regression, not here.
- **Measure before changing.** A QA agent reports; it does not change code. A suspected cause is written as a suspicion with the control test that would settle it.
- **No hardcoded cases.** A finding names a general behaviour, never one phrase or one recording.
- **Privacy.** Window-only screenshots, never kill other processes, no audio content, names or voice prints in reports (counts and times only, as in the audio gate). A real call's participants are not named.

## 2. Systems and builds

| System | Build | Machine |
|---|---|---|
| macOS arm64 | `CaptureMann-dev.app` of the candidate commit | M4 Pro MacBook |
| Linux x86_64 (X11 and Wayland) | tarball or `.deb` of the candidate | ThinkPad T490, Ubuntu 24.04 |
| Linux aarch64 | `.deb` of the candidate | headless VM (no desktop-session cases) |
| Windows 11 | GitHub "Windows package" artifact of the candidate | ThinkPad T490 (boot into Windows) |

Not run (no hardware): Intel Mac, NVIDIA or AMD, Windows 10, SmartScreen, a 16 GB Mac. macOS 13 for N3 only if a machine on 13 is found.

## 3. Passes

Each pass is one agent brief, one report `verification/QA-0.4.0-<pass>-<system>-<date>-claude.md` with findings (id, severity, steps, expected, actual, suspected area, evidence).

1. **Live transcript (N1).** VOC-3 AC1 to AC10 on each system: first line within 3 s (macOS, `base`), CPU share over 20 minutes, dropped pieces on the ThinkPad, `mic.wav` and `system.wav` unchanged against a run without live reading, a click on a line adds a marker (undo removes it), the final transcript replaces the live text after Stop, battery offer, a minute of room noise shows no invented words, Preview label and Send feedback, keyboard and accessible names, `get_live_transcript` and `capturemann ai transcript <ID> --live` give the same lines.
2. **One app's audio (N2).** Pick an app playing sound and another app playing sound at the same time: only the chosen one is in `system.wav`; the app list; an app that quits during the recording; All sounds unchanged; a browser records all its tabs (Known limit, checked as written); the system that cannot filter says so; `start_recording { system_audio: { app } }` and `--system-audio-app` match the sheet.
3. **Meeting notice (N3).** Microphone becomes active in a call app and in a browser: one notice, the right app named (the browser named as the browser), Record starts with that app preselected, Not now, Never ask per app, no notice for CaptureMann's own microphone or during a recording, off by default; macOS before 14 shows the switch unavailable; no network traffic.
4. **Remembered voices (N4).** Remember a speaker, then a later recording of the same person shows "Name?"; a different person stays "Speaker n"; confirm and reject; the offer's consent text; list and forget in Settings and through `remember_voice`, `list_voices`, `forget_voice` (names only; forget asks); a library re-index keeps the prints; no print in an export, a bundle or a tool reply.
5. **Ask your recordings (N5).** Questions with an answer in the library, without one ("Not found in your recordings"), with `kinds` and `since`; every citation opens the right moment; no text model downloaded gives the documented answer; on all three systems with a downloaded text model.
6. **Changed items (E1 to E5).** A Clear voice export next to a plain one keeps both; chapters with an FFmpeg that lacks `ffmetadata` say so in the sheet, CLI and MCP; `.deb` upgrade and `install.sh` with a running daemon; the avatar tooltip in English, Vietnamese and the pseudo-locale.
7. **Whole-app regression by area.** One checklist per area using the existing manual scripts as steps: screenshots and annotations (`ANN-2`), Long Shot and Click Guide, Quick Capture bar (`QC-1`), screen recording and HUD (`REC-1`, `REC-5`), camera bubble (`CAM-1`), audio recording and editor (`VOC-1`, `VOC-2`, `VOC-4`), export (`EXP-1`, `EXP-2`), library and Needs attention, Settings (all pages, shortcuts, Agents & CLI), first run and upgrade from 0.3.9 (a 0.3.9 library opened by 0.4.0, bundles and speakers intact).
8. **Agents and CLI.** Every MCP tool in `docs/reference/tools.json` callable with valid and invalid input, shared error codes, tiers as documented; CLI and MCP give the same result for the 0.4.0 items; `docs/reference/` regenerated and matching.
9. **Soak and stress.** A 20 minute recording with live reading on, stopped and transcribed; a 1 h audio file imported and transcribed (flat memory, peak recorded); `kill -9` during a recording with live reading and during a speaker job, then restart; two jobs at once.
10. **Localisation.** The new strings in Vietnamese and the pseudo-locale on the changed screens: no cut text, no overlap, the width tests pass.
11. **Install and update.** Fresh install and replace-over-0.3.9 on each system (DMG drag, Windows installer and its window afterwards, `.deb` upgrade); version in About and `capturemann --version`; uninstall leaves the library.

## 4. Findings flow

1. The agent writes the report and returns the finding list only.
2. The maintainer (or I, with the maintainer's agreement) triages each into: **fix in 0.4.0**, **answer** (not a defect, with the reason), **Known limit** (with the number), or **later release**.
3. Each fixed finding gets a test that fails before and passes after, an acceptance-criterion id where one exists, and a line in the "Fixed" section of the release text in the user's words.
4. A fix is retested by the same pass on the next candidate; the finding closes only with that retest recorded.
5. Findings in 0.3.9 behaviour that the plan did not touch are still listed (as Fixed or Known limit).

## 5. Order and exit

- Passes 1 to 6 on the first candidate with the code items (each feature pass once its item is built); passes 7 to 11 on the release candidate, with the final regression (`cm-regress` with the audio tier, and the macOS tiers on the DMG's own app) after them.
- **Exit:** no open finding of severity high (crash, data loss, a recording damaged by live reading, a wrong remembered name shown without the "?", a print leaving the computer, wrong export); every other finding fixed, answered or written under Known limits; reports stored in `verification/`, all PARTIAL with the not-run list above.
