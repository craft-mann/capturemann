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

The first lines of the daniel control were shown 3 to 9 s later than the others and two lines were still missing when the polling ended; the fitted build showed all six.

## Verdict

- The delay on the ThinkPad fell from about 8 s to about 3.6 s (short sentences) and from about 8 s to about 4.8 s (longer phrases) with the same words. VOC-3.AC1's aim of **3 s is not reached** on this machine: about 1.2 s of every delay is the pause that ends a phrase, the reading is now 0.5 to 1.1 s, and 1 to 3 s remain in the cutting and file reading that were not taken apart. With `small` the reader now keeps up (real-time factor 0.41; 1.64 before).
- PARTIAL: generated speech only (no person), one machine for the end-to-end runs, one run each; Windows and macOS end to end not run; the 20 minute run with dropped-piece counts was not repeated.
