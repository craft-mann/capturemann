# L1 macOS 0.4.2: 20-minute audio recording with the fast live engine (tinyasr), English and Vietnamese

- **Date:** 2026-12-31. **Machine:** MacBook with an Apple M4 Pro (14 cores, 51 GB), macOS 26.6.2, built-in microphone and speakers.
- **Build:** `cm-daemon` and `capturemann` release profile built from the tree of commit `3eab8c36` (the next commit, `8ed06e0a`, changes the diagnostics text only). Headless `cm-daemon` with a private config folder, library and socket; `ai.live_text` on, `ai.languages` `["vi","en"]`, `start_recording` allowed. Files in `ai/live`: `vi.tzf`, `en-es-it-pt.tzf`, `silero_vad.onnx`, `tinylid.bin` (the pinned tinyasr files). A Whisper `small` model was installed for the fall-back; it was never used.
- **Run:** `record start --audio --mic default`, no system audio, 1202.3 s. A generated playlist (macOS `say`, voices Samantha and Linh) of 161 sentences, 81 English and 80 Vietnamese, in blocks of four sentences that alternate between the two languages (about 40 language changes), 3.5 s of silence between sentences, was played through the Mac's speakers at 45 % output volume (restored to 69 % afterwards) into the built-in microphone. The room was otherwise quiet. Polled with `ai transcript <recording id> --live` every 3 s. After Stop the batch transcript was not made (`ai.auto_transcribe` off).
- **Verdict: PARTIAL** (one Mac, generated voices through a speaker, not people talking; no Intel Mac).

| Number | Result |
| --- | --- |
| Recording | 1202.3 s, 461.6 MB, stop answer clean (no warning), Stop took 21 ms |
| Engine | `tinyasr` for the whole run; `fell_back` never true; no piece dropped |
| Memory of the daemon | 242 to 288 MB, one peak of 497 MB at a language change (both recognizers loaded together), back to about 260 MB; no growth |
| CPU | not measured exactly (only the decayed `ps` percentage, 6 to 119 %); no fall-back to Whisper happened |
| English, 81 sentences, 982 words | word error rate 9.7 % against the played text; 1 sentence missed |
| Vietnamese, 80 sentences, 1235 words | word error rate 5.2 %; none missed |
| Delay of a finished line | median 3.0 s (English), 3.9 s (Vietnamese); 90th percentile 4.4 s and 5.8 s; includes up to 3 s from the 3 s polling |
| First sentence after a language change | median 4.0 s, worst 9.0 s (35 changes); the Vietnamese maximum of 19.3 s is a change that took two checks |

**What this shows:** a 20-minute recording with the fast engine on is complete, memory is flat, English and Vietnamese are read with the right language each time and the lines follow the speech within a few seconds. **What it does not show:** a person talking (generated voices are cleaner than a room), a noisy or distant microphone, the fall-back to Whisper on a slow Mac, system audio, a meeting with real overlapping speech, an Intel Mac.

The private library and its recording were deleted; the generated playlist and the evaluation scripts are not stored.
