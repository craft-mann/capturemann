# GitHub release text for 0.3.8 (draft, not published)

Written on Nov 28, 2026 from `specs/plans/release-0.3.8-plan.md`, `specs/plans/release-0.3.8-status.md`, `CHANGELOG.md` and the reports `verification/*0.3.8*`. Filled on Nov 30, 2026 from the reports of the final files. Never write "passed" or "verified" without a stored report in `verification/` (CLAUDE.md wording rule); what the maintainer saw is written "reported by the maintainer". Steps: `release-day-0.3.8.md`.

- **Tag:** `v0.3.8` on the commit that holds the release docs, directly above the code commit (never reuse a tag). **Title:** `CaptureMann 0.3.8: long audio made safe, and a new audio editor`.
- **Type:** draft first; full release or pre-release is the maintainer's call.
- **Files to attach:** as 0.3.7: `capturemann-0.3.8-windows-x64-setup.exe` and `.zip`, `CaptureMann-v0.3.8-macos-<arch>.dmg` (arm64 and x86_64), the `.sha256` files and `SHA256SUMS.txt`, the four Linux files with their `.minisig`. Check with `scripts/check-release-assets.sh 0.3.8 <folder>`.
- **Headline numbers:** 93 MCP tools (90 in 0.3.7); Windows files unsigned; macOS DMGs signed, notarized and stapled by the maintainer (arm64 `22909255...ef078b25`, x86_64 `9f7b8bf9...663042e2`, checked on Nov 30 with `verify-release.sh`: 0 warnings).

---

## Release body

# CaptureMann 0.3.8: long audio made safe, and a new audio editor

0.3.8 makes long recordings safe to transcribe and measures the result, adds a new audio editor, and fixes a crash and a few editor problems. Files for **Windows 11, macOS 13+ (Apple Silicon and Intel) and Linux** (Ubuntu 24.04 and newer, x86_64 and aarch64).

## New

- **A new audio editor.** The transcript comes first: a 330 px panel with **Speakers** and **Minutes** tabs (speaker cards, a markers list), **Save as** and **more** menus, **Speed** in the player row, a pause review bar, six speaker colours, read-along as you play, and moving from word to word with the keyboard. Words the engine was unsure of carry a wavy amber line; fix them one by one or all at once. **Find and replace** (Cmd/Ctrl+F). **Suggest title** asks the local text model only when you press it.
- **For agents and the CLI:** `fix_transcript_words` (`capturemann ai captions fix`), `replace_in_transcript` (`ai captions find-replace`) and `suggest_title` (`ai suggest title`): 93 MCP tools. Speaker colour and the pause threshold stay in the app.
- **Long audio uses flat memory.** Recordings are read, scored and labelled by speaker in windows. On a 4 h test with the Medium model the peak fell from 5.73 GB to 2.43 GB, speaker error fell (11.33 to 9.51 %) and word error did not change. A piece that loops is detected and read again.
- **An audio quality gate** (`cm-regress --tier audio`) measures invented words, word error and speed against stored margins.

## Changed

- **One rule against invented text over room noise, for every language.** Measured invented words per hour: English 178 to 30, Vietnamese 1823 to 648.
- **Vietnamese:** a native reader went through all 488 draft strings: 121 were changed and the rest accepted, so no string is marked as a draft any more (the Preview label on the sidebar tile is "Thử nghiệm" to fit its width).

## Fixed

- **Long Shot** no longer hangs its HUD on a 4K Chrome window with Auto scroll: the join search honours Stop and Esc (macOS).
- **Screenshot crop:** Enter applies the crop you drew instead of replacing it with a default one.
- A text field with a long text and the caret at its end no longer slides back and forth.
- **Crash when opening an audio recording** whose transcript has an uncertain word that starts with punctuation (for example `...cũng`): the wavy line under such a word ended inside a letter and the app stopped. Found and fixed before release in the build that was tested; no earlier release has the audio editor.
- **Fix all no longer fails on full caption lines.** Correcting a word with a longer one could push a caption line past 2 rows of 42 characters, and the whole fix was refused ("Couldn't change the transcript"). The line is now split into two or more lines (same words and order, the time shared between them). Translations keep the old limit.
- **Speaker cards** show the name on one line with the time and share under it, instead of wrapping in the 330 px panel.

## Known limits

- **Live transcription while recording** keeps the recording clean on all three systems (no gaps, resyncs or dropped frames; drift 3 to 8 ppm in the lab runs), and the live words equal the offline words on macOS. The goal of a finished transcript within 30 s after Stop is **not met on any system**: 84 s on an M4 Pro with 48 GB; on the ThinkPad (Intel i5, large-v3-turbo) a 20 min recording was still not ready an hour after Stop.
- **Transcripts.** Music beds can still leak made-up Vietnamese text; the new rule was not measured with the Silero model. Windowed audio: the repeat check is validated on English only, one 80 ms omission was not caught, and there was no run on Windows, Linux or a 16 GB Mac.
- **Quick Capture on Linux.** On a Wayland session the bar opens at the top-left because a program cannot place itself there.
- **Fix all with a much longer word.** A split line shares its time between its parts, so a very long replacement (up to 200 characters) on a short line gives short caption lines, and the number of speaker turns in an export can change. Replacing a word with one of about the same length is not affected.
- **Last-word check** on a long real recording ran on Windows and Linux (0 defects), not on macOS.
- **Preview features:** Quick Capture, Long Shot, Click Guide and Boards.
- Windows files are not code-signed (SmartScreen will warn). They are the GitHub "Windows package" workflow's files and include the speaker engine.

## What was checked

**Which commit built what:** the Windows files are the GitHub "Windows package" run 46381615307 and the Linux files were built on the ThinkPad and in the VM, both from `644fb6f8`; the macOS DMGs were built by the maintainer from the code of `4ed5e8ba`. `644fb6f8` differs from `4ed5e8ba` only in one line of a documentation file. The tag `v0.3.8` sits on the docs commit above it. Reports named after an earlier commit (`dc33dfb6`, `ecfc3329`, `0e0791c7`) are of builds that were replaced when a crash and the Fix all problem were found; only the `final` and `644fb6f8` ones are of the released files.

Reports are in `verification/` and all are **PARTIAL**.

| System | Result | Report |
|---|---|---|
| macOS DMGs (arm64, x86_64) | `verify-release.sh` passed with 0 warnings for both; `cm-regress` installer case passed for both. The rest of the suite ran on the dev bundle of the same code: standard 50, full 56, hardware 56 passed, 0 failed (screen access only: microphone and camera cases skipped) | `L1-macos-0.3.8-regression-standard-dmg-{arm64,x86_64}-final-*`, `L1-macos-0.3.8-regression-*-dev-bundle-final-*` |
| Windows 11, final files (CI package) | full 65 passed, hardware 65 passed, 0 failed (15 and 23 skipped) | `L1-windows-0.3.8-regression-{full,hardware}-ci-644fb6f8-*` |
| Linux x86_64 (ThinkPad, Ubuntu 24.04, X11) | standard 57, full 65, `.deb` install passed; 0 failed | `L1-linux-0.3.8-regression-*-x11-final-x11-*` |
| Linux aarch64 (headless VM, no desktop session) | standard 42, full 44, `.deb` install passed; 0 failed; every desktop-session case skipped | `L1-linux-aarch64-0.3.8-644fb6f8-regression-*` |
| A5 live mode (macOS M4 Pro, ThinkPad Windows and Ubuntu) | recording clean everywhere; Stop-to-ready not met | `L1-*-0.3.8-a5-live-mode-*` |
| Last-word check (Windows, Linux) | 5314 and 5321 words, 0 defects | `L1-*-0.3.8-last-word-*` |
| Wayland placement of the bar (GNOME) | top-left, as documented | `L1-linux-0.3.8-wayland-quick-capture-placement-*` |
| Maintainer's hand checks (reported, no stored report) | the audio editor on Nov 27 ("look good so far"), the Long Shot HUD and the crop fix on Nov 28; on Nov 30 the recording that crashed opens, Fix all 10 works and the speaker panel "looks good" | none |
| QA of the audio changes (agent, headless) | the split of long lines, undo, exports and 35,000 text ranges of a real 12,000-word transcript: no panic; no GUI check | not stored |

**Not run:** Intel Mac hardware, Windows 10, SmartScreen, a second monitor, mixed-DPI monitors, NVIDIA and AMD encoders, KDE, the audio editor's drop-downs and positions by eye on every system.
