# Release 0.3.9: cleaner speakers and faster transcript options (plan)

Status: **final, Dec 1, 2026; the maintainer kicks off development next.** Written after 0.3.8 was released and checked (tag `v0.3.8`, cask and APT updated). Scope chosen by the maintainer on Dec 1, 2026 ("option 2, we can revise later while implementing"): the carry-overs of 0.3.8, speed options on existing hardware (flash attention, quantised Turbo; the GPU path moved to 0.4.0 because we have no NVIDIA or AMD machine), speaker clean-up, and an echo-removal spike. The roadmap is `specs/plans/audio-roadmap-0.3.8-0.4.0.md` section 4; its items B3 (compact FLAC masters) and B5 (voice clean-up on export) move to 0.4.0. The board is `release-0.3.9-status.md` (to write at kick-off). QA: `release-0.3.9-qa-plan.md`; release text draft: `docs/development/release-0.3.9-github-text.md`.

**Hardware rule.** The lab is an Apple M4 Pro MacBook, one older Intel ThinkPad (UHD 620, Windows 11 and Ubuntu 24.04) and the aarch64 VM. Nothing that needs other hardware is in this release.

**Ship rule (as in 0.3.8).** An item ships when its measured numbers are better than the 0.3.8 baseline on the audio gate (`cm-regress --tier audio`); an item whose numbers are not better is held back and named in the release text. A spike ends in a written go or no-go with numbers, and only a "go" turns into work.

**Wording rule.** Never write "verified" without a stored report in `verification/`.

| Part | Items |
|---|---|
| 1. Carry-overs | split-line timing, speaker-name tooltip, `lines_touched`, last-word check on macOS, audio-gate speed baseline |
| 2. Speed options and feature | flash attention and quantised Turbo (existing hardware), B4 speaker clean-up; B1 GPU moved to 0.4.0 |
| 3. Spike | B2 echo removal from the microphone |
| 4. Release | version, QA passes, regression, packaging, translations, after 0.3.9, not in 0.3.9 |

## 1. Carry-overs from 0.3.8

Known limits written in the 0.3.8 release text that have a defined fix.

- **1.1 Time of split lines.** When Fix all or find and replace splits a line (`split_to_fit`), the time of each piece follows the word times of the transcript where they exist, and the character share only where they do not. A very long replacement on a short line no longer gives pieces shorter than a word can be read, and the number of speaker turns in an export does not change because of a split. A test with a line of known word times shows each piece starting and ending on a word time.
- **1.2 Cut speaker names.** A speaker name cut by the 330 px panel shows the full name in a tooltip, in every language. The layout width tests still pass.
- **1.3 `lines_touched`.** The count in the answer of `fix_transcript_words` and `replace_in_transcript` is the number of lines the user would call changed, not the number of pieces after a split; the spec row in `specs/02-agent-interface.md` says which.
- **1.4 Last-word check on macOS.** The check that ran on Windows and Linux (5314 and 5321 words, 0 defects) runs on a long real recording on the Mac; the report is stored. Needs the maintainer's consent for a real recording on the Mac.
- **1.5 Audio-gate speed baseline.** The speed margins of the audio gate are measured again on a quiet machine (nothing else running) and narrowed; the report says on which machine.
- **1.6 Music beds.** Measure the level-only rule against the Silero model on the audio set and record whether music beds still leak invented Vietnamese text. A fix is in this release only if it wins on the gate for both English and Vietnamese; otherwise the limit stays in the release text with the number.
- **1.7 Windowed audio beyond English.** The repeat check of the windowed path is run on the Vietnamese set, and the windowed run is done once on Windows and once on Linux (the ThinkPad) with the numbers stored.

## 2. B1: GPU transcription (moved to 0.4.0) and speed options that fit our hardware

**Hardware rule (Dec 1, 2026).** The lab is an Apple M4 Pro MacBook and one older Intel ThinkPad (UHD 620), plus the aarch64 VM. Anything that needs other hardware (an NVIDIA or AMD GPU, a 16 GB Mac, an Intel Mac, a second monitor) is not in this release.

- **The Vulkan GPU path moves to 0.4.0.** The only GPU we can measure is the UHD 620, which cannot reach the goal (a transcript within 30 s of Stop) and may be slower than the CPU; a go or no-go from it alone would not mean anything. The 0.4.0 spike needs an NVIDIA or AMD machine. `ai.force_cpu`, the device line in Settings and the failover design (a launch sentinel or a child process, because a driver crash is an `abort()`) go with it.
- **Measured here, on the M4 Pro and the ThinkPad CPU:** flash attention and a quantised large-v3-turbo (q5_0 or q8_0) as a "Faster" model choice, on the audio gate sets. Adopted only where faster with the same word error (within 0.5 points, on sets of the size the gate report states). First check that flash attention works with the DTW word times (whisper.cpp may not allow both); if it does not, flash attention is dropped.
- CUDA is out of scope.

## 3. B4: speaker clean-up

No model change in this part.

- **Turns aligned to words.** Each word gets the speaker it overlaps most; turn changes snap to pauses and sentence ends; a turn under about 0.8 s is absorbed by a neighbour. The transcript then has one speaker at a time.
- **Clustering in Rust on sherpa's voice prints.** Spectral clustering with an eigengap for the speaker count when no hint is given, and VBx as a second candidate. The threshold method stays as the fallback.
- **WeSpeaker ResNet34-LM** (CC-BY-4.0) is tried against CAM++ in the same slot. VoxBlink2 multilingual models are not used (non-commercial licence).
- **Reference data first.** Before any change, name the diarization sets and their sizes in the board: the Vietnamese meeting (6 speakers) is one recording and thresholds are not tuned on it alone. Add at least one more recording per language (a public set with a licence that allows it, or a recording of the maintainer with consent) and keep one set unseen until the final measurement. An interjection check ("yes", "right", under 0.8 s) is part of the gate, because absorbing short turns can erase real speakers.
- **Ship only what wins** on the audio gate for English and for Vietnamese separately, on speaker error and on speaker-count error (the 0.3.8 first run found 7 to 8 speakers for 6 on the Vietnamese meeting). A change that helps one language and hurts the other is held back.
- Existing recordings keep their stored speakers; a new run replaces them only when the user presses Find speakers again.

## 4. B2: echo removal from the microphone (spike)

**The problem.** On a call played through speakers, the microphone records the remote voices again, so a mixed transcript has them twice and the speaker job labels them as the local person.

**Spike (time-boxed to three working days, written go or no-go).** If AEC3 does not build on Windows or Linux aarch64 within the box, the result is no-go for that system and the spike is recorded as such.
- Build check first: the Rust binding builds C++ (meson, abseil); try macOS arm64, Windows x64 and Linux x86_64 and aarch64 (VM) before any measurement.
- Check the licence (WebRTC AEC3, BSD-3-Clause, through a Rust binding) and that it builds on macOS, Windows and Linux (both CPUs) without a GPL dependency.
- Run it offline on a scripted call recording (system track as the far-end reference; the tracks share the session clock and the drift is measured): do the words of the system track still appear in the transcript of the mixed microphone? Report the number before and after.
- **Go** when the repeated words fall by at least 80 % and the words of the local speaker do not get worse on the audio gate. **No-go**: stored report, item moves to 0.4.0.

**If go, it ships in 0.3.9 only if the ship rule is met on all systems where it builds and the build works on all three systems; otherwise it moves to 0.4.0 with the report.** Echo only exists when a call is played through speakers, so the correlation threshold also decides when the feature does nothing (headphones). The design: a third microphone file `mic.echo-free.wav` made after Stop, the originals untouched; transcription and speakers use it when the recording has both tracks and the correlation between them passes a threshold; a setting to turn it off.

## 5. Release items

- Version 0.3.9 in `Cargo.toml`, the README, the plugin file and the compare pages, as in earlier releases; CHANGELOG date at the end.
- **Regression:** `cm-regress` on the final files of each system (Windows CI package, Linux x86_64 and aarch64, macOS DMGs), with the audio tier. This time the macOS standard, full and hardware tiers also run on the installed DMG's own app (screen, recording and desktop cases), which was not done in 0.3.8.
- **Gate once** (fmt, clippy, tests, `cargo deny`, Trivy) on the final tree, as before.
- **Translations:** every new string goes into `locales/vi.po` as a draft and is listed for the native reader; the width tests pass.
- Files and process as 0.3.8 (`docs/development/release-day-0.3.8.md`): 25 assets, `scripts/check-release-assets.sh`, minisign for Linux, DMGs built and notarized by the maintainer, Windows from the GitHub "Windows package" workflow.

## After 0.3.9 and not in 0.3.9

- **0.4.0:** B1 GPU transcription (Vulkan; needs an NVIDIA or AMD machine), B3 compact FLAC masters (bundle version bump), B5 voice clean-up on export, live transcript as Preview, one app's audio, meeting start detection, remembered voices, asking the library, a slot for the CraftMann Vietnamese model.
- **Not in 0.3.9:** new screenshot or recording features, CUDA, hardware we do not have (Intel Mac, NVIDIA or AMD GPU, 16 GB Mac), Windows 10, SmartScreen, a second monitor, mixed DPI, KDE, Wayland placement of the Quick Capture bar (a program cannot place itself there).
- **Handled outside the release:** the winget pull requests, issue 41, the plugin line, the big disk cleanup.

## Needs from the maintainer

- Two more recordings for the speaker gate (B4: one English, one Vietnamese, with consent from the speakers or a public set with a licence that allows it), one kept unseen until the final measurement.
- Consent for the real recordings in the QA passes (`release-0.3.9-qa-plan.md`), for a real recording on the Mac (1.4) and for the call recording played through speakers (section 4), as in 0.3.8.
- The Vietnamese native review of the new drafts before the build.

## Order of work

1. Carry-overs 1.1 to 1.3 (small, code and tests only).
2. The speed options (flash attention, quantised Turbo) and the B2 spike; each ends in a stored result or go or no-go.
3. B4 against the audio gate.
4. Carry-overs that need measurements (1.4, 1.6, 1.7) when the machines are free; 1.5 (speed baseline) last, after the speed options, because they change the margins.
5. First candidate: QA passes 1 to 3 (and 4 after the B2 decision); findings triaged and fixed.
6. The maintainer tries the build by hand; every comment is fixed or answered.
7. Final tree: gate once, build the release candidate, QA passes 5 to 9, then `cm-regress` on the final files, release text (Fixed section from the QA findings), tag, draft for the maintainer's review.
