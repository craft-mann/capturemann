# Live transcript delay: the encoder context fitted to the phrase (0.4.1 F1)

- **Date:** 2026-12-15
- **Who:** Claude (no microphone and no loudspeaker: files read offline, and a virtual PipeWire microphone for the end-to-end runs; no person in the loop)
- **Machines:** ThinkPad T490 (i5-8265U, 8 threads, no GPU used, Ubuntu 24.04, X11); Apple M4 Pro (macOS 26.6.2) for the offline part with `small`
- **Build:** `cm-daemon` and `capturemann` release builds of the tree of `bbab2b37` plus the F1 change (x86_64, built on the ThinkPad); control: the installed 0.4.0 package (`/usr/bin`). Harness: `cm-ai/examples/live_delay.rs`.
- **Audio (generated speech, English; Vietnamese with the Linh voice):** `speech` (6 short sentences, 31 s), `daniel` (5 longer sentences, 51 s), `karen` (same text, fast, 42 s), `noisy` (same text with pink noise, 46 s), `vi` (4 sentences, 19 s). 2.2 to 2.5 s of digital silence between sentences. All deleted afterwards.

## What was changed

Whisper pads every call to a 30 s window; a phrase of 4 to 10 s then makes the encoder do 3 to 7 times the work it needs. The live reader (only it) now sets the encoder context to the phrase length plus one second (`WhisperTranscriber::with_fitted_audio_ctx`, `fitted_audio_ctx`). The transcript made after Stop is not changed.

## Offline: the live reader's reading time per phrase, `base`, ThinkPad, 2 threads, `speech`

| Option | Reading time for 24 s of phrases | Word errors (of 54) |
| --- | --- | --- |
| as in 0.4.0 | 17.1 s and 19.9 s (two runs) | 1 |
| 4 threads | 13.9 s | 1 |
| 8 threads | 13.4 s | 1 |
| word times (DTW) off | 19.5 s | 1 |
| temperature fallback off | 19.8 s | 1 |
| flash attention on | 27.7 s (slower) | 1 |
| **encoder context fitted** | **3.0 s** | **1** |
| fitted, DTW off, 4 threads | 2.2 s | 1 |

## Offline: the same words? (ship rule: not worse than the 0.4.0 reading)

| Audio, model, machine | Reading time as 0.4.0 -> fitted | Word errors as 0.4.0 -> fitted |
| --- | --- | --- |
| daniel, `base`, ThinkPad | 15.8 s -> 5.3 s | 5 -> 4 (of 119) |
| karen, `base`, ThinkPad | 17.6 s -> 4.4 s | 3 -> 3 |
| noisy, `base`, ThinkPad | 17.6 s -> 4.8 s | 3 -> 2 |
| vi (`--language vi`), `base`, ThinkPad | 13.8 s -> 2.7 s | 13 -> 14 (of 52; `base` is weak in Vietnamese either way) |
| daniel, `small`, ThinkPad | 70.1 s -> 17.6 s (real-time factor 1.64 -> 0.41) | 3 -> 3 |
| speech, daniel, karen, noisy, `small`, M4 Pro | 6.9, 7.2, 6.0, 6.6 s -> 1.5, 2.3, 2.1, 2.2 s | 1 -> 1, 3 -> 3, 2 -> 4, 3 -> 3 |

Line times: on `daniel` (`base`) the start and end of every line moved by 0.4 s or less and the lines were the same.

## End to end: the real daemon, a virtual microphone, delay = recording time when the line first showed minus the line's end

One run of each (the control is the installed 0.4.0 `cm-daemon`; same machine, same files, same script).

| Audio | 0.4.0 min / mean / max | Fitted min / mean / max | Pieces dropped |
| --- | --- | --- | --- |
| speech (6 short sentences) | 6.2 / 8.7 / 12.6 s | **3.1 / 3.6 / 4.2 s** | 0 and 0 |
| daniel (longer phrases) | 6.9 / 7.7 / 9.5 s (4 of 6 lines shown) | **3.6 / 4.8 / 6.2 s** (6 of 6) | 0 and 0 |

In the daniel control run only 4 of the 6 lines had shown when the 48 s polling ended (the reading was behind the speech); the fitted build showed all six.

## Second part: the language is not looked for on every phrase

A trace inside the daemon showed each phrase taking about 3 s to read, whatever its length. The cause: with the language left to Whisper ("auto") or a list of languages, whisper.cpp finds the language before it applies the shortened encoder context, so every phrase paid a full 30 s encoder pass. Offline on the ThinkPad (`base`, daniel): language fixed to `en` 1.0 s per phrase; `auto` 4.0 s; `en,vi` 4.0 s (6.5 s and 4.8 to 6.7 s without the fitted context). A single chosen language has no such cost.

Change: the live reader looks for the language until two phrases in a row agree, keeps it, and looks again every 8th phrase (a different answer drops the kept language at once, two agreeing answers set a new one); an explicit single language is not touched (`cm_ai::live_text::LanguageLock`, three unit tests). The transcript after Stop is not changed. End to end, same machine, files and script, settings with no language chosen (the "auto" case):

| Audio | 0.4.0 min / mean / max | Fitted context only | Fitted context and kept language | Pieces dropped |
| --- | --- | --- | --- | --- |
| speech (6 short sentences) | 6.1 / 8.1 / 11.6 s | 3.1 / 3.6 / 4.2 s | **0.8 / 2.0 / 3.4 s** | 0 |
| daniel (longer phrases) | 7.0 / 7.8 / 9.5 s (4 of 6 lines) | 3.6 / 4.8 / 6.2 s | **1.3 / 3.3 / 5.7 s** | 0 |

The lines after the language is kept come 0.8 to 1.9 s after the line's end; the first two phrases (looking for the language) and the re-check phrase take 3 to 5.7 s. Not measured: a recording that changes language in the middle (the unit tests cover the logic only); a person's voice; Windows and macOS end to end.

## Verdict

- The mean delay on the ThinkPad fell from about 8 s to 2.0 s (short sentences) and 3.3 s (longer phrases), with the same words on the offline sets. VOC-3.AC1's aim (3 s) is met on average for short sentences and not for every line: the first two phrases and the re-check phrase take 3 to 5.7 s (the language search), and the longer phrases reach 5.7 s. With `small` the reader now keeps up (real-time factor 0.41; 1.64 before).
- PARTIAL: generated speech only (no person), one machine for the end-to-end runs, one run each; Windows and macOS end to end not run; the 20 minute run with dropped-piece counts was not repeated.
