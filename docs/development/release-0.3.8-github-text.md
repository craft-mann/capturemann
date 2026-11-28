# GitHub release text for 0.3.8 (draft, not published)

Written on Nov 28, 2026 from `specs/plans/release-0.3.8-plan.md`, `specs/plans/release-0.3.8-status.md`, `CHANGELOG.md` and the reports `verification/*0.3.8*`. **Nothing here is final until the regression on the final files exists.** Every `<FILL: ...>` is a fact that only exists on the release day. Never write "passed" or "verified" without a stored report in `verification/` (CLAUDE.md wording rule); what the maintainer saw is written "reported by the maintainer". Steps: `release-day-0.3.8.md`.

- **Tag:** `v0.3.8` on the commit that holds the release docs, directly above the code commit (never reuse a tag). **Title:** `CaptureMann 0.3.8: long audio made safe, and a new audio editor`.
- **Type:** draft first; full release or pre-release is the maintainer's call.
- **Files to attach:** as 0.3.7: `capturemann-0.3.8-windows-x64-setup.exe` and `.zip`, `CaptureMann-v0.3.8-macos-<arch>.dmg` (arm64 and x86_64), the `.sha256` files and `SHA256SUMS.txt`, the four Linux files with their `.minisig`. Check with `scripts/check-release-assets.sh 0.3.8 <folder>`.
- **Headline numbers:** 93 MCP tools (90 in 0.3.7); Windows files unsigned; macOS DMGs signed, notarized and stapled by the maintainer (arm64 `5f44951a...a7a`, x86_64 `6abcf6fb...8e4`, checked on Nov 28).

---

## Release body

# CaptureMann 0.3.8: long audio made safe, and a new audio editor

0.3.8 makes long recordings safe to transcribe and measures the result, adds a new audio editor, and fixes two screenshot problems. Files for **Windows 11, macOS 13+ (Apple Silicon and Intel) and Linux** (Ubuntu 24.04 and newer, x86_64 and aarch64).

## New

- **A new audio editor.** The transcript comes first: a 330 px panel with **Speakers** and **Minutes** tabs (speaker cards, a markers list), **Save as** and **more** menus, **Speed** in the player row, a pause review bar, six speaker colours, read-along as you play, and moving from word to word with the keyboard. Words the engine was unsure of carry a wavy amber line; fix them one by one or all at once. **Find and replace** (Cmd/Ctrl+F). **Suggest title** asks the local text model only when you press it.
- **For agents and the CLI:** `fix_transcript_words` (`capturemann ai captions fix`), `replace_in_transcript` (`ai captions find-replace`) and `suggest_title` (`ai suggest title`): 93 MCP tools. Speaker colour and the pause threshold stay in the app.
- **Long audio uses flat memory.** Recordings are read, scored and labelled by speaker in windows. On a 4 h test with the Medium model the peak fell from 5.73 GB to 2.43 GB, speaker error fell (11.33 to 9.51 %) and word error did not change. A piece that loops is detected and read again.
- **An audio quality gate** (`cm-regress --tier audio`) measures invented words, word error and speed against stored margins.

## Changed

- **One rule against invented text over room noise, for every language.** Measured invented words per hour: English 178 to 30, Vietnamese 1823 to 648.
- 16 Vietnamese strings added as drafts (391 drafts in all).

## Fixed

- **Long Shot** no longer hangs its HUD on a 4K Chrome window with Auto scroll: the join search honours Stop and Esc (macOS).
- **Screenshot crop:** Enter applies the crop you drew instead of replacing it with a default one.
- A text field with a long text and the caret at its end no longer slides back and forth.

## Known limits

- **Live transcription while recording** keeps the recording clean on all three systems (no gaps, resyncs or dropped frames; drift 3 to 8 ppm in the lab runs), and the live words equal the offline words on macOS. The goal of a finished transcript within 30 s after Stop is **not met on any system**: 84 s on an M4 Pro with 48 GB; on the ThinkPad (Intel i5, large-v3-turbo) a 20 min recording was still not ready an hour after Stop.
- **Transcripts.** Music beds can still leak made-up Vietnamese text; the new rule was not measured with the Silero model. Windowed audio: the repeat check is validated on English only, one 80 ms omission was not caught, and there was no run on Windows, Linux or a 16 GB Mac.
- **Quick Capture on Linux.** On a Wayland session the bar opens at the top-left because a program cannot place itself there.
- **Last-word check** on a long real recording ran on Windows and Linux (0 defects), not on macOS.
- **Preview features:** Quick Capture, Long Shot, Click Guide and Boards.
- Windows files are not code-signed (SmartScreen will warn). They are the GitHub "Windows package" workflow's files and include the speaker engine.

## What was checked

**Which commit built what:** `<FILL: code commit of the Windows and Linux files; the macOS DMGs were built from the tree of dc33dfb6 (version 0.3.8)>`. The tag `v0.3.8` sits on the docs commit above it.

Reports are in `verification/` and all are **PARTIAL**.

| System | Result | Report |
|---|---|---|
| macOS DMGs (arm64, x86_64) | signature, notarization, staple and Gatekeeper checked on Nov 28; `cm-regress` `<FILL>` | `<FILL>` |
| Windows 11, final files | `<FILL>` | `<FILL>` |
| Linux x86_64 and aarch64 final files | `<FILL>` | `<FILL>` |
| A5 live mode (macOS M4 Pro, ThinkPad Windows and Ubuntu) | recording clean everywhere; Stop-to-ready not met | `L1-*-0.3.8-a5-live-mode-*` |
| Last-word check (Windows, Linux) | 5314 and 5321 words, 0 defects | `L1-*-0.3.8-last-word-*` |
| Wayland placement of the bar (GNOME) | top-left, as documented | `L1-linux-0.3.8-wayland-quick-capture-placement-*` |
| Maintainer's hand checks (reported, no stored report) | the audio editor on Nov 27 ("look good so far"), the Long Shot HUD and the crop fix on Nov 28 | none |

**Not run:** Intel Mac hardware, Windows 10, SmartScreen, a second monitor, mixed-DPI monitors, NVIDIA and AMD encoders, KDE, the audio editor's drop-downs and positions by eye on every system.
