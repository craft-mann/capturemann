# GitHub release text for 0.3.9 (draft from the plan, nothing built yet)

Written on Dec 1, 2026 from `specs/plans/release-0.3.9-plan.md`. **Every line is a plan, not a result.** Items marked *(if it wins)* ship only when their numbers beat 0.3.8 on the audio gate; fill the numbers from `verification/` and delete or move any line whose item was held back. Never write "passed" or "verified" without a stored report (CLAUDE.md wording rule). Steps: as `release-day-0.3.8.md`.

- **Tag:** `v0.3.9` on the docs commit above the code commit. **Title:** to choose when the scope is final, for example `CaptureMann 0.3.9: cleaner speakers and faster transcript options`.
- **Files:** as 0.3.8 (25 assets, `scripts/check-release-assets.sh 0.3.9 <folder>`).

---

## Release body

# CaptureMann 0.3.9: cleaner speakers and faster transcript options

0.3.9 makes speaker labels in transcripts cleaner, tries faster transcription models, and fixes the known limits of the 0.3.8 audio editor. Files for **Windows 11, macOS 13+ (Apple Silicon and Intel) and Linux** (Ubuntu 24.04 and newer, x86_64 and aarch64).

## New

- **Cleaner speakers** *(if it wins)*. Each word gets the speaker it overlaps most, turns change at pauses and sentence ends, and very short turns are absorbed by a neighbour, so the transcript has one speaker at a time. Speakers are found by a new grouping method that can pick the number of speakers by itself. Measured on English and Vietnamese separately: speaker error `<x → y %>`, speaker-count error `<x → y>` (0.3.8 found 7 to 8 speakers for 6 on the Vietnamese meeting). Existing recordings keep their speakers until you press **Find speakers** again.
- **A "Faster" transcript model** *(if it wins)*: a quantised large-v3-turbo, `<x>` times faster than the current Turbo with word error within 0.5 points. Flash attention is used where it is faster and keeps word times intact.
- **Echo removal from the microphone** *(only if the spike is a go and it builds on all three systems)*. When a call is played through speakers, the microphone records the other people again. A new file `mic.echo-free.wav` is made after Stop (the originals are never touched) and transcripts and speakers use it. Repeated words fell by `<x %>`. A setting turns it off. Does nothing with headphones.

## Changed

- **Split lines keep word times.** When Fix all or Find and replace splits a long line, each piece starts and ends on a real word time, and the number of speaker turns in an export no longer changes.
- **`lines_touched`** in `fix_transcript_words` and `replace_in_transcript` counts the lines you would call changed, not the pieces after a split.
- **Cut speaker names** in the 330 px panel show the full name in a tooltip, in every language.
- **Music beds** *(if the fix wins for both languages)*: `<invented words per hour, before and after>`.

## Fixed

- To fill from the QA findings (`specs/plans/release-0.3.9-qa-plan.md`, findings `Q-1`...), one line each in the words of what the user saw and what happens now; plus bugs found while building the items above.

## Known limits

- **No GPU transcription yet.** A Vulkan path for Windows and Linux moved to 0.4.0: we have no NVIDIA or AMD machine to measure it, and the Intel graphics of our test laptop cannot reach the goal. A finished transcript within 30 s after Stop is still not met on any system.
- Windowed audio is checked on English and, in this release, on the Vietnamese set `<result>`; no 16 GB Mac run.
- Quick Capture bar on Wayland opens top-left; Preview features: Quick Capture, Long Shot, Click Guide, Boards.
- Windows files are not code-signed (SmartScreen will warn).
- Not run: Intel Mac hardware, NVIDIA or AMD, Windows 10, SmartScreen, a second monitor, mixed DPI, Wayland. *(Update after the regression runs.)*

## What was checked

To fill after the final files exist: one table as in `release-0.3.8-github-text.md` (macOS DMGs incl. the DMG's own app, Windows CI package, Linux x86_64, Linux aarch64), all PARTIAL, with the audio tier.
