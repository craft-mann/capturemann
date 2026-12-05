# GitHub release text for 0.3.9 (final of Dec 4, 2026)

Written from `specs/plans/release-0.3.9-plan.md` and the board `release-0.3.9-status.md`. Never write "passed" or "verified" without a stored report (CLAUDE.md wording rule). Steps: as `release-day-0.3.8.md`.

- **Tag:** `v0.3.9` on the docs commit above the code commit. **Title:** `CaptureMann 0.3.9: edit audio by its transcript, clearer voice, chapters and action items`.
- **Files:** as 0.3.8 (25 assets, `scripts/check-release-assets.sh 0.3.9 <folder>`).
- **Open before publishing:** nothing; the eye checks left (podcast chapters, Clear voice and the limiter by ear) are in the not-run list.

---

## Release body

# CaptureMann 0.3.9: edit audio by its transcript, clearer voice, chapters and action items

0.3.9 lets you cut audio by selecting words, cleans the voice in an audio export, writes chapters into M4A files and sends action items to your task list or calendar, and it fixes the known limits of the 0.3.8 audio editor. Files for **Windows 11, macOS 13+ (Apple Silicon and Intel) and Linux** (Ubuntu 24.04 and newer, x86_64 and aarch64).

## New

- **Edit by transcript.** In the audio editor, select words in the transcript (Shift+click, or Shift+arrows) and press **Cut** or Delete: the words and the sound under them are removed as one step you can undo. Cut words show struck through; **Restore** brings them back; Escape clears the selection. The cut starts at the first word and ends at the last, with the pauses next to them kept short, and a 12 ms crossfade hides the join. Agents get the same with `capturemann ai captions cut` and the MCP tool `cut_transcript_words` (94 tools).
- **Clear voice** (Export audio). One switch removes background noise and room sound from your microphone in the exported file; the recording and its transcript are not changed. It runs on your computer with a small speech model that ships with the app (about 5 to 9 times faster than real time on an M4 Pro), and it comes with a loudness choice: Off, **-16 LUFS** for podcasts or **-23 LUFS** for broadcast. CLI: `capturemann export <id> --audio --clear-voice --loudness podcast`; MCP: `clear_voice` and `loudness` on `export_audio`.
- **Chapters in M4A.** The markers you set while recording become chapters in an exported M4A, moved to match your cuts (a marker inside a cut is dropped); the file starts with a first chapter named after the recording.
- **Action items out.** A report's tasks export as a Markdown checklist or as a calendar file: `--format ics-events` writes one all-day event per task (on the due date when the report has one as `YYYY-MM-DD`, else on the day of the export), the file that Apple Calendar opens; `--format ics` writes to-dos (`VTODO`) for apps that take them, such as Thunderbird, because Apple Calendar and Google Calendar do not import to-dos: `capturemann ai report export <id> <report> --format tasks|ics|ics-events` (and `export_report` over MCP); `--times` adds the moments in the recording.

## Changed

- **Split lines keep word times.** When Fix all or Find and replace splits a long line, each cut falls on the end of a real word. (A line that has to be split into more pieces than it has words, for example a one-word line given a very long replacement, still shares its time by characters.)
- **`lines_touched`** in `fix_transcript_words` and `replace_in_transcript` counts the lines you would call changed, not the pieces after a split.
- **Cut speaker names** in the 330 px panel show the full name in a tooltip, in every language.
- **Export audio** reports the loudness the file really has, not the target you asked for.
- Vietnamese: the new texts were read by a native reader.

## Fixed

- In the features QA (`specs/plans/release-0.3.9-qa-plan.md`, findings `Q-1`...), the loudness answer of an audio export said the target instead of the level written (`Q-1`), and the `.ics` always carried the moments in each task although `--times` is off by default (`Q-2`); very quiet speech with strong peaks now reaches the loudness target (it landed about 1 LU low because the peak ceiling stopped `loudnorm`; gain and a limiter now lift it, `Q-4`), an interrupted job that kills the app is stopped after three crashes instead of crashing it at every start (`Q-8b`), on Linux (x86_64) Clear voice and Find speakers no longer abort the app (`Q-8`), a chapter title ending in a backslash no longer breaks the chapters after it (`Q-9`); the Export audio sheet's loudness choice squeezed its text into a narrow column and the sheet could be cut off in a short window.

## Known limits

- **Speakers:** three ways to improve speaker finding were measured and none beat the current engine, so it is unchanged: smoothing the speaker of each word (11.36 % to 11.44 % words with the wrong speaker), grouping the voice prints again (better on 11 clips, worse on 11 unseen ones: 8.6 % against 10.0 %) and the WeSpeaker model (34 % against 19 %). Speaker finding can still merge two voices or split one, and with a very quiet speaker it can find too few; check the names before you share a transcript.
- **No "Faster" transcript model yet.** A quantised Turbo was 14 % faster with 0.28 points more word error overall, but 0.6 to 0.9 points worse on Vietnamese, so it is not offered; flash attention cannot be used because it switches off the word times.
- **Music beds** can still leak invented text (Vietnamese music: 1,702 invented words per hour on a generated probe): the check that would remove them also removed 0.5 to 1.4 % of real words.
- **Echo from speakers.** On a call played through speakers the microphone records the other people again, and a transcript of the microphone has their words twice. Removing the echo took 97 % of the repeated words away in a test, but it also cost the local speaker 8 points of words kept in double talk, so it is not in this release.
- **Clear voice** changes what a speech recogniser hears: on one meeting with overlapping voices the transcript of the cleaned file differed from the original's by 5.4 % of words against 1.9 % for the plain file; it is meant for listening, not for transcribing. It needs your microphone in the export.
- **Loudness on very quiet recordings:** a recording that needs more than 30 dB of gain to reach the target is lifted by 30 dB at most (more would only raise the noise), so it can land below the target; the answer of the export always says the level written.
- **Action items:** due dates are exported only when the report holds them as `YYYY-MM-DD`; otherwise they stay in the task text.
- **No GPU transcription yet.** A Vulkan path for Windows and Linux moved to 0.4.0: we have no NVIDIA or AMD machine to measure it, and the Intel graphics of our test laptop cannot reach the goal. A finished transcript within 30 s after Stop is still not met on any system.
- Windowed audio is checked on English and, in this release, on a 1 h Vietnamese file on Windows and Linux (flat memory, about 1.1 GB with the `small` model; word error 35.4 % and 35.3 %, the same on both); speakers on that file were checked on Linux only; no 16 GB Mac run.
- Quick Capture bar on Wayland opens top-left; Preview features: Quick Capture, Long Shot, Click Guide, Boards.
- Windows files are not code-signed (SmartScreen will warn).
- Not run: Intel Mac hardware, NVIDIA or AMD, Windows 10, SmartScreen, a second monitor, mixed DPI, Wayland, chapters in a podcast app, the `.ics` in Reminders and Outlook, and the to-do file in any app (the events file was imported by Apple Calendar), a replace-over-0.3.8 install on macOS, the installer wizard and the app window after an upgrade, the 20 minute recording and the `kill -9` soak, and a listen to Clear voice and to the limiter on a very quiet recording.

## What was checked

**Which commit built what:** the Windows files are the GitHub "Windows package" run 47279556120 (built from `c7e2bd25`); the Linux files were built on the ThinkPad and in the VM from `d1d12896`; the macOS DMGs were built by the maintainer on Dec 4 from the tree at `d1d12896`. `c7e2bd25` differs from `d1d12896` only in `THIRD_PARTY_LICENSES.md` (the DPDFNet 2 section and one crate version line); in the macOS and Linux files that list is one revision older, and the DPDFNet 2 notice itself ships beside the model (`Models/speaker/LICENSES/dpdfnet2-NOTICE.txt`). The tag `v0.3.9` sits on the docs commit above them.

Reports are in `verification/` and all are **PARTIAL**. Gate on `d1d12896`: fmt, clippy, 5756 tests (0 failed), `cargo deny`, Trivy (vulnerabilities and secrets; the misconfiguration scan runs in CI's Security scan, green).

| System | Result | Report |
|---|---|---|
| macOS DMGs (arm64, x86_64) | both Developer ID signed, notarized and stapled; arm64: `cm-regress` full with screen access on the DMG's own app 57 passed, 0 failed (23 skipped), including the installer case (`verify-release.sh` clean); x86_64: installer case passed (signature, notarization, version; no Intel hardware) | `L1-macos-0.3.9-regression-full-dmg-d1d12896-screen-*`, `L1-macos-0.3.9-regression-full-dmg-x86_64-d1d12896-*` |
| Windows 11, final files (CI package) | full 65 passed, 0 failed (15 skipped); silent installer case passed; the installed `ffmpeg.exe` has the `ffmetadata` demuxer (chapters). A first run used an out-of-date test program and failed two cases (`mcp.tools_list`, and `rec.screen_cursor` at 15.4 fps on the first recording after boot); the rerun with the current test program passed both, and the first report is kept as `-stale-runner-` | `L1-windows-0.3.9-regression-full-ci-c7e2bd25-*` |
| Linux x86_64 (ThinkPad, Ubuntu 24.04, X11) | full 64 passed with screen access (54 without), `.deb` install passed; 0 failed | `L1-linux-0.3.9-regression-full-x11-final-*` |
| Linux aarch64 (headless VM, no desktop session) | full 44, `.deb` install passed; 0 failed; every desktop-session case skipped | `L1-linux-aarch64-0.3.9-d1d12896-regression-*` |
| Install over 0.3.8 (public files) | Windows: silent setup over 0.3.8, state kept, uninstall keeps the library. Linux x86_64: `.deb` and tarball over 0.3.8, state kept, remove and purge keep the library. Finding: the `.deb` upgrade does not stop a running `cm-daemon`, which keeps answering as 0.3.8 until restarted | `L1-windows-0.3.9-install-over-0.3.8-*`, `L1-linux-0.3.9-install-over-0.3.8-*` |
| Features 1 to 4 (edit by transcript, Clear voice, chapters, action items) | macOS, Windows and Linux QA; action items not run on Windows and Linux (no text model there) | `QA-0.3.9-features-1-4-{macos,windows,linux}-*`, `QA-0.3.9-pass3-*` |
| Linux x86_64 packaged build, Q-8 (Clear voice, Find speakers) and the aarch64 flag; Windows FFmpeg chapters | passed on the packages | `L1-linux-0.3.9-packaged-q8-q5-*`, `L1-linux-aarch64-0.3.9-q8-flag-*`, `L1-windows-0.3.9-ffmpeg-chapters-*` |
| Windowed audio on 1 h Vietnamese, last-word check | Windows and Linux, macOS | `L1-{windows,linux}-0.3.9-windowed-vi-1h-*`, `L1-macos-0.3.9-last-word-*` |
| Echo removal spike | not shipped (see Known limits) | `L1-0.3.9-echo-spike-aec3-*` |

By eye (maintainer): the Cut bar, the speaker-name ellipsis and tooltip, the Vietnamese Export audio sheet and the English one, Settings and About; Apple Calendar imported the events file shape.

Localisation: the catalogue check is clean, Vietnamese is 3771 of 3771 messages, and the width tests pass.
