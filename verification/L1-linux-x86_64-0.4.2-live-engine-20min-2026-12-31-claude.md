# L1 Linux x86_64 0.4.2: 20-minute audio recording with the fast live engine (tinyasr), English and Vietnamese

- **Date:** 2026-12-31. **Machine:** ThinkPad T490 (i5-8265U class, 8 threads), Ubuntu 24.04, PipeWire.
- **Build:** release profile from a `git archive` of commit `8ed06e0a` built on the laptop (`cm-daemon`, `capturemann`, and the `live_tiny_run` example). Headless `cm-daemon` with a private config folder, library and socket; `ai.live_text` on, `ai.languages` `["vi","en"]`. The pinned tinyasr files in `ai/live`; Whisper `small` installed for the fall-back (never used).
- **Run:** `record start --audio --mic cm-n1-vmic`, 1201.2 s, from a **virtual microphone** (a PipeWire loopback; the generated playlist of the macOS report, 161 sentences in alternating English and Vietnamese blocks of four, was played into it with `pw-play`). The laptop's own microphone was not used for the result (see below). Polled with `ai transcript <recording id> --live` every 3 s; CPU from `/proc` of the daemon.
- **Verdict: PARTIAL** (one laptop, a clean virtual microphone, generated voices).

| Number | Result |
| --- | --- |
| Recording | 1201.2 s, 461.2 MB, stop answer clean |
| Engine | `tinyasr` for the whole run; `fell_back` never true; no piece dropped |
| Memory of the daemon | 195 to 239 MB, rising slowly (195 to 239 MB over 20 minutes, mostly in the first minutes) |
| CPU of the daemon | 1878 CPU-seconds in 1174 s: 1.6 cores on average of 8 |
| English, 81 sentences, 982 words | word error rate 7.4 %; none missed |
| Vietnamese, 80 sentences, 1235 words | word error rate 2.8 %; none missed |
| Delay of a finished line | median 3.0 s (English), 4.8 s (Vietnamese); 90th percentile 4.8 s and 18.1 s; includes up to 3 s from the polling |
| Same language as the sentence before | median 3.4 s, 90th percentile 11.1 s |
| First sentence after a language change | median 4.7 s, worst 29.0 s (40 changes) |
| Speed check, same playlist read offline with `live_tiny_run` (`--languages vi,en`) | 1192.9 s of sound read in 709.7 s: load 0.59 (1.7 times real time), nothing else running |

**What this shows:** on this laptop the fast engine keeps up with 20 minutes of English and Vietnamese with the CPU at 1.6 cores and no fall-back; the Vietnamese margin is 1.7 times real time with the recognizers of both languages loaded and 40 language changes in the file. **What it does not show:** the laptop's built-in microphone (below), a person talking, a quiet or noisy room, a run on battery, Wayland (the run needed no session), `ai.live_engine` off, the delay with only one language.

## The built-in microphone

A first run through the speakers and the built-in microphone was stopped after 4 minutes and discarded: the recorded signal was at full scale (peak 0 dBFS, RMS -1.2 dBFS; also at 15 % speaker volume), the capture gain and boost of this laptop's microphone were as found in the 0.4.0 report (+30 dB each), and the fast engine kept one open line of 75 s that never finished. This is the gain problem of `L1-linux-0.4.0-live-transcript-2026-12-09-claude.md`, not a new one, but the engine's behaviour on such a signal is worth a look: the open line grew without a pause and no line was ever finished. Not investigated further.

The laptop's volume was restored to its value before the run (0.40); the virtual microphone and its loopback were removed; the private library and recording were deleted from the laptop.
