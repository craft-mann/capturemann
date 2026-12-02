# Release 0.3.9: cleaner speakers and faster transcript options (plan)

Status: **final, Dec 1, 2026.** Written after 0.3.8 was released and checked (tag `v0.3.8`, cask and APT updated). Scope chosen by the maintainer on Dec 1, 2026. Roadmap: `specs/plans/audio-roadmap-0.3.8-0.4.0.md` section 4. Board: `release-0.3.9-status.md` (written at kick-off). QA: `release-0.3.9-qa-plan.md`. Release text draft: `docs/development/release-0.3.9-github-text.md`.

**Test machines.** An Apple M4 Pro MacBook, one Intel ThinkPad (UHD 620; Windows 11 and Ubuntu 24.04) and the aarch64 VM.

**Ship rule (as in 0.3.8).** An item ships when its measured numbers are better than the 0.3.8 baseline on the audio gate (`cm-regress --tier audio`); an item whose numbers are not better is held back and named in the release text. A spike ends in a written go or no-go with numbers, and only a "go" turns into work.

**Wording rule.** Never write "verified" without a stored report in `verification/`.

| Part | Items |
|---|---|
| 1. Carry-overs | split-line timing, speaker-name tooltip, `lines_touched`, last-word check on macOS, audio-gate speed baseline, music beds, windowed audio beyond English |
| 2. Faster transcripts | flash attention, a quantised large-v3-turbo as a "Faster" model |
| 3. Speaker clean-up | turns aligned to words, new clustering, speaker-model comparison |
| 4. Echo removal | spike on the microphone track, feature if go |
| 5. Exports and reports (added Dec 1) | Clear voice on export (B5), chapters in M4A exports, action items out |
| 5b. Edit by transcript (added Dec 2) | cut words from the transcript of an audio recording |
| 6. Release | version, QA passes, regression, packaging, translations |

## 1. Carry-overs from 0.3.8

Known limits written in the 0.3.8 release text that have a defined fix.

- **1.1 Time of split lines.** When Fix all or find and replace splits a line (`split_to_fit`), the time of each piece follows the word times of the transcript where they exist, and the character share only where they do not. A very long replacement on a short line no longer gives pieces shorter than a word can be read, and the number of speaker turns in an export does not change because of a split. A test with a line of known word times shows each piece starting and ending on a word time.
- **1.2 Cut speaker names.** A speaker name cut by the 330 px panel shows the full name in a tooltip, in every language. The layout width tests still pass.
- **1.3 `lines_touched`.** The count in the answer of `fix_transcript_words` and `replace_in_transcript` is the number of lines the user would call changed, not the number of pieces after a split; the spec row in `specs/02-agent-interface.md` says which.
- **1.4 Last-word check on macOS.** The check that ran on Windows and Linux (5314 and 5321 words, 0 defects) runs on a long real recording on the Mac; the report is stored.
- **1.5 Audio-gate speed baseline.** The speed margins of the audio gate are measured again on a quiet machine (nothing else running) and narrowed; the report says on which machine. Done after part 2, because the speed options change the margins.
- **1.6 Music beds.** Measure the level-only rule against the Silero model on the audio set and record whether music beds still leak invented Vietnamese text. A fix is in this release only if it wins on the gate for both English and Vietnamese; otherwise the limit stays in the release text with the number.
- **1.7 Windowed audio beyond English.** The repeat check of the windowed path is run on the Vietnamese set, and the windowed run is done once on Windows and once on Linux (the ThinkPad) with the numbers stored.

## 2. Faster transcripts

Measured on the audio gate sets on the M4 Pro and the ThinkPad CPU.

- **Flash attention.** First check that it works with the DTW word times (whisper.cpp may not allow both). If it does not, it is dropped. If it does, it is used where it is faster and the word times stay within the gate margin.
- **Quantised large-v3-turbo** (q5_0 or q8_0) as a "Faster" model choice in Settings → AI, with its size, download and removal like the other models.
- Adopted only where faster with the same word error (within 0.5 points, on sets of the size the gate report states).

## 3. Speaker clean-up

No model change is assumed; the model comparison below is part of the measurement.

- **Turns aligned to words.** Each word gets the speaker it overlaps most; turn changes snap to pauses and sentence ends; a turn under about 0.8 s is absorbed by a neighbour. The transcript then has one speaker at a time.
- **Clustering in Rust on sherpa's voice prints.** Spectral clustering with an eigengap for the speaker count when no hint is given, and VBx as a second candidate. The threshold method stays as the fallback.
- **WeSpeaker ResNet34-LM** (CC-BY-4.0) is tried against CAM++ in the same slot. VoxBlink2 multilingual models are not used (non-commercial licence).
- **Reference data first.** Before any change, name the diarization sets and their sizes in the board. The Vietnamese meeting (6 speakers) is one recording, so thresholds are not tuned on it alone: add at least one more recording per language and keep one set unseen until the final measurement. An interjection check ("yes", "right", under 0.8 s) is part of the gate, because absorbing short turns can erase real speakers.
- **Ship only what wins** on the audio gate for English and for Vietnamese separately, on speaker error and on speaker-count error (the 0.3.8 first run found 7 to 8 speakers for 6 on the Vietnamese meeting). A change that helps one language and hurts the other is held back.
- Existing recordings keep their stored speakers; a new run replaces them only when the user presses Find speakers again.

## 4. Echo removal from the microphone

**The problem.** On a call played through speakers, the microphone records the remote voices again, so a mixed transcript has them twice and the speaker job labels them as the local person.

**Spike (time-boxed to three working days, written go or no-go).**
- Build check first: WebRTC AEC3 (BSD-3-Clause) through a Rust binding builds C++ (meson, abseil); try macOS arm64, Windows x64 and Linux x86_64 and aarch64 (VM) before any measurement, and confirm there is no GPL dependency. A system where it does not build within the box is a no-go for that system.
- Run it offline on a scripted call recording (system track as the far-end reference; the tracks share the session clock and the drift is measured): do the words of the system track still appear in the transcript of the mixed microphone? Report the number before and after.
- **Go** when the repeated words fall by at least 80 % and the words of the local speaker do not get worse on the audio gate.

**If go,** it ships in 0.3.9 only when the ship rule is met and the build works on all three systems. Design: a third microphone file `mic.echo-free.wav` made after Stop, the originals untouched; transcription and speakers use it when the recording has both tracks and the correlation between them passes a threshold (so with headphones the feature does nothing); a setting turns it off.

## 5. Exports and reports (added Dec 1, 2026, by the maintainer)

Taken from the 0.4.0 roadmap (`audio-roadmap-0.3.8-0.4.0.md` B5 and "also worth a line"); no new hardware, no change of the bundle format.

- **5.1 Clear voice on export (B5).** An option in Export audio and in the audio editor: a stronger local speech enhancer than the built-in noise reduction, applied to the export copy only; the master, the transcript and the speaker job never see it. The model is chosen after a check of its licence (must allow shipping in an Apache-2.0 app, no GPL), size and speed on all three systems; a model that fails the check is not used and the item is held back. Loudness target choice for the export: off, -16 LUFS (podcast) or -23 LUFS (broadcast), using the existing loudness measurement. Agents and the CLI get the same options on `export_audio` (identical behaviour). A word error check on the enhanced audio per language is stored as a report (it is not used for transcripts).
- **5.2 Chapters in M4A exports.** Markers and the section titles of a report become chapters of an M4A export (title and start time); an export with none has no chapter track. The same chapter list is written as text for other formats where the container cannot hold it.
- **5.3 Action items out.** The tasks of a report export as Markdown checkboxes or an `.ics` file (one to-do per task, with its time in the recording when it has one); also through `export_report` for agents and `capturemann report export`.
- **5.4 Edit by transcript for audio (AI-6b, added Dec 2 by the maintainer).** In the Transcript tab of the audio editor the user selects words (click a word to set the start, Shift+click another to extend; or a key range with the arrow keys), sees "Cut N words, 3.4 s" and cuts them (button or Delete). The cut is one `cut_segments` (one undo step); the cut words stay in the transcript, shown struck through, and a click on "Restore" brings them back. The cut spans a word start to a word end, never into a neighbour (40 ms lead, 120 ms tail at most, half the gap otherwise); the existing 12 ms crossfade joins the sides. Agents and the CLI get `cut_transcript_words { capture_id, from, to }` (identical behaviour, `capturemann ai captions cut`). Transcript, captions and speakers are never rewritten: the master and `transcript.json` stay as they are. Acceptance criteria AC23 to AC26 in `specs/features/15-voice.md`; tests with fakes and a golden export (the exported length shortens by the cut and the words of the kept part still follow the audio); a manual script `tests/manual/VOC-3.md`.
- Each item gets its spec rows (`specs/features/15-voice.md`, `specs/features/07-ai.md`), acceptance criteria with ids, tests with fakes, a manual script where automation cannot decide (listening to Clear voice), and strings in `locales/vi.po`.
- Ship rule for 5.1: it ships only if the licence check passes, it does not damage speech on the audio gate sets (word error of the exported audio within one point of the original) and the maintainer has listened and accepted it.

## 6. Release items

- Version 0.3.9 in `Cargo.toml`, the README, the plugin file and the compare pages, as in earlier releases; CHANGELOG date at the end.
- **QA passes** (`release-0.3.9-qa-plan.md`): passes 1 to 3 on the first candidate (4 after the echo decision), passes 5 to 9 on the release candidate.
- **Regression:** `cm-regress` on the final files of each system (Windows CI package, Linux x86_64 and aarch64, macOS DMGs), with the audio tier. The macOS standard, full and hardware tiers also run on the installed DMG's own app (screen, recording and desktop cases), which was not done in 0.3.8.
- **Gate once** (fmt, clippy, tests, `cargo deny`, Trivy) on the final tree.
- **Translations:** every new string goes into `locales/vi.po` as a draft and is listed for the native reader; the width tests pass.
- Files and process as 0.3.8 (`docs/development/release-day-0.3.8.md`): 25 assets, `scripts/check-release-assets.sh`, minisign for Linux, DMGs built and notarized by the maintainer, Windows from the GitHub "Windows package" workflow.

## Needs from the maintainer

- Consent for the real recordings in the QA passes, for the long recording on the Mac (1.4) and for the call recording played through speakers (section 4).
- Listening to Clear voice samples and accepting or rejecting them (5.1).
- The Vietnamese native review of the new drafts before the build.

## Order of work

1. Carry-overs 1.1 to 1.3 (small, code and tests only).
2. Faster transcripts (part 2) and the echo spike (part 4); each ends in a stored result or go or no-go.
3. Speaker clean-up against the audio gate (part 3).
4. Carry-overs that need measurements (1.4, 1.6, 1.7) when the machines are free; 1.5 last.
5. First candidate: QA passes 1 to 3 (and 4 after the echo decision); findings triaged and fixed.
6. The maintainer tries the build by hand; every comment is fixed or answered.
7. Final tree: gate once, build the release candidate, QA passes 5 to 9, then `cm-regress` on the final files, release text (Fixed section from the QA findings), tag, draft for the maintainer's review.
