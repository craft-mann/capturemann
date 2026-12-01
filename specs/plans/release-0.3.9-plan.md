# Release 0.3.9: faster transcripts and cleaner speakers (plan)

Status: **draft, Dec 1, 2026.** Written after 0.3.8 was released and checked (tag `v0.3.8`, cask and APT updated). Scope chosen by the maintainer on Dec 1, 2026 ("option 2, we can revise later while implementing"): the carry-overs of 0.3.8, a GPU transcription spike, speaker clean-up, and an echo-removal spike. The roadmap is `specs/plans/audio-roadmap-0.3.8-0.4.0.md` section 4; its items B3 (compact FLAC masters) and B5 (voice clean-up on export) move to 0.4.0. The board is `release-0.3.9-status.md` (to write when work starts).

**Ship rule (as in 0.3.8).** An item ships when its measured numbers are better than the 0.3.8 baseline on the audio gate (`cm-regress --tier audio`); an item whose numbers are not better is held back and named in the release text. A spike ends in a written go or no-go with numbers, and only a "go" turns into work.

**Wording rule.** Never write "verified" without a stored report in `verification/`.

| Part | Items |
|---|---|
| 1. Carry-overs | split-line timing, speaker-name tooltip, `lines_touched`, last-word check on macOS, audio-gate speed baseline |
| 2. Spike and feature | B1 GPU transcription (spike first), B4 speaker clean-up |
| 3. Spike | B2 echo removal from the microphone |
| 4. Release | version, regression, packaging, translations, after 0.3.9, not in 0.3.9 |

## 1. Carry-overs from 0.3.8

Known limits written in the 0.3.8 release text that have a defined fix.

- **1.1 Time of split lines.** When Fix all or find and replace splits a line (`split_to_fit`), the time of each piece follows the word times of the transcript where they exist, and the character share only where they do not. A very long replacement on a short line no longer gives pieces shorter than a word can be read, and the number of speaker turns in an export does not change because of a split. A test with a line of known word times shows each piece starting and ending on a word time.
- **1.2 Cut speaker names.** A speaker name cut by the 330 px panel shows the full name in a tooltip, in every language. The layout width tests still pass.
- **1.3 `lines_touched`.** The count in the answer of `fix_transcript_words` and `replace_in_transcript` is the number of lines the user would call changed, not the number of pieces after a split; the spec row in `specs/02-agent-interface.md` says which.
- **1.4 Last-word check on macOS.** The check that ran on Windows and Linux (5314 and 5321 words, 0 defects) runs on a long real recording on the Mac; the report is stored. Needs the maintainer's consent for a real recording on the Mac.
- **1.5 Audio-gate speed baseline.** The speed margins of the audio gate are measured again on a quiet machine (nothing else running) and narrowed; the report says on which machine.
- **1.6 Music beds.** Measure the level-only rule against the Silero model on the audio set and record whether music beds still leak invented Vietnamese text. A fix is in this release only if it wins on the gate for both English and Vietnamese; otherwise the limit stays in the release text with the number.
- **1.7 Windowed audio beyond English.** The repeat check of the windowed path is run on the Vietnamese set, and the windowed run is done once on Windows and once on Linux (the ThinkPad) with the numbers stored. A 16 GB Mac run only if a machine is available.

## 2. B1: GPU transcription on Windows and Linux (spike first)

**The goal.** A finished transcript within 30 s after Stop is not met anywhere in 0.3.8 (macOS 84 s; the ThinkPad over an hour for 20 minutes with Turbo). macOS already uses Metal. This item gives Windows and Linux a GPU path.

**Spike (go or no-go before any settings screen).**
- Build `whisper-rs` with Vulkan (whisper.cpp, MIT) on Windows and Linux, with the existing vendored copy and its patch kept.
- Measure on the ThinkPad (Intel UHD 620): speed and word error against the CPU build on the audio gate sets, for Medium and for large-v3-turbo. Measure on a second machine with an NVIDIA or AMD GPU if the maintainer can provide one; otherwise the report says that only an Intel iGPU was measured.
- Check that the Vulkan loader exists on a clean Windows 11 and on Ubuntu 24.04 (package `libvulkan1`), and what the installer and the `.deb` must add.
- **Go** when the GPU is at least 2 times faster than the CPU with the same word error (within 0.5 points) on at least one machine and no worse on the others. **No-go** otherwise: the report is stored, the item moves to 0.4.0 with the numbers.

**If go.**
- The GPU is used when a usable device exists, when it has enough memory for the chosen model, and the first piece succeeds; otherwise the CPU is used and the log says why.
- **Settings → AI** shows the device in use ("GPU: <name> (Vulkan)" or "CPU") and a switch to force the CPU. The switch is a setting (`ai.force_cpu`), reachable by `set_settings`, the CLI and MCP like every other AI setting; the device name is read-only in `get_diagnostics`.
- A crash or hang in the GPU path never loses a recording or a transcript: the job fails over to the CPU once and reports it.
- Packaging: the Windows installer and the `.deb` carry what the spike found necessary; THIRD_PARTY_LICENSES is regenerated if `Cargo.lock` changes.
- Also measured on all systems on the audio gate set, adopted only where faster with the same word error: flash attention, and a quantised large-v3-turbo (q5_0 or q8_0) as a "Faster" model choice.
- CUDA is out of scope.

## 3. B4: speaker clean-up

No model change in this part.

- **Turns aligned to words.** Each word gets the speaker it overlaps most; turn changes snap to pauses and sentence ends; a turn under about 0.8 s is absorbed by a neighbour. The transcript then has one speaker at a time.
- **Clustering in Rust on sherpa's voice prints.** Spectral clustering with an eigengap for the speaker count when no hint is given, and VBx as a second candidate. The threshold method stays as the fallback.
- **WeSpeaker ResNet34-LM** (CC-BY-4.0) is tried against CAM++ in the same slot. VoxBlink2 multilingual models are not used (non-commercial licence).
- **Ship only what wins** on the audio gate for English and for Vietnamese separately, on speaker error and on speaker-count error (the 0.3.8 first run found 7 to 8 speakers for 6 on the Vietnamese meeting). A change that helps one language and hurts the other is held back.
- Existing recordings keep their stored speakers; a new run replaces them only when the user presses Find speakers again.

## 4. B2: echo removal from the microphone (spike)

**The problem.** On a call played through speakers, the microphone records the remote voices again, so a mixed transcript has them twice and the speaker job labels them as the local person.

**Spike (one day, written go or no-go).**
- Check the licence (WebRTC AEC3, BSD-3-Clause, through a Rust binding) and that it builds on macOS, Windows and Linux (both CPUs) without a GPL dependency.
- Run it offline on a scripted call recording (system track as the far-end reference; the tracks share the session clock and the drift is measured): do the words of the system track still appear in the transcript of the mixed microphone? Report the number before and after.
- **Go** when the repeated words fall by at least 80 % and the words of the local speaker do not get worse on the audio gate. **No-go**: stored report, item moves to 0.4.0.

**If go, in this release or the next as the maintainer decides:** a third microphone file `mic.echo-free.wav` made after Stop, the originals untouched; transcription and speakers use it when the recording has both tracks and the correlation between them passes a threshold; a setting to turn it off.

## 5. Release items

- Version 0.3.9 in `Cargo.toml`, the README, the plugin file and the compare pages, as in earlier releases; CHANGELOG date at the end.
- **Regression:** `cm-regress` on the final files of each system (Windows CI package, Linux x86_64 and aarch64, macOS DMGs), with the audio tier. This time the macOS standard, full and hardware tiers also run on the installed DMG's own app (screen, recording and desktop cases), which was not done in 0.3.8.
- **Gate once** (fmt, clippy, tests, `cargo deny`, Trivy) on the final tree, as before.
- **Translations:** every new string goes into `locales/vi.po` as a draft and is listed for the native reader; the width tests pass.
- Files and process as 0.3.8 (`docs/development/release-day-0.3.8.md`): 25 assets, `scripts/check-release-assets.sh`, minisign for Linux, DMGs built and notarized by the maintainer, Windows from the GitHub "Windows package" workflow.

## After 0.3.9 and not in 0.3.9

- **0.4.0:** B3 compact FLAC masters (bundle version bump), B5 voice clean-up on export, live transcript as Preview, one app's audio, meeting start detection, remembered voices, asking the library, a slot for the CraftMann Vietnamese model.
- **Not in 0.3.9:** new screenshot or recording features, CUDA, Intel Mac hardware, Windows 10, SmartScreen, a second monitor, mixed DPI, KDE, Wayland placement of the Quick Capture bar (a program cannot place itself there).
- **Handled outside the release:** the winget pull requests, issue 41, the plugin line, the big disk cleanup.

## Needs from the maintainer

- Consent for a real recording on the Mac (1.4) and for the call recording played through speakers (section 4), as in 0.3.8.
- A machine with an NVIDIA or AMD GPU for the B1 spike, if one is available.
- The Vietnamese native review of the new drafts before the build.

## Order of work

1. Carry-overs 1.1 to 1.3 (small, code and tests only).
2. The B1 spike on the ThinkPad and the B2 spike, in parallel; both end in a stored go or no-go.
3. B4 against the audio gate; B1 settings and packaging if go.
4. Carry-overs that need measurements (1.4 to 1.7) when the machines are free.
5. Final tree: gate once, build, regression on the final files, release text, tag, draft for the maintainer's review.
