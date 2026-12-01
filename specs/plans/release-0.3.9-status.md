# Release 0.3.9: status board (Dec 1, 2026)

Plan: `release-0.3.9-plan.md`. QA: `release-0.3.9-qa-plan.md`. Updated as work lands; "done" means committed with tests or a stored report, not "verified" unless a report in `verification/` says so.

| Item | Part | State | Where |
| --- | --- | --- | --- |
| CI: cancel test clock, Chocolatey retry | Others | Done, pushed Dec 1; CI result of the push to read | `3ba64ce3` |
| 1.1 Time of split lines | Carry-over | Built with a test (`split_to_fit_timed`: cuts sit on transcript word ends, share by characters only without word times); speaker-turn count in an export not yet checked with a real transcript (QA pass 3) | `7948601c` |
| 1.2 Cut speaker names (tooltip) | Carry-over | Built (`b32616e0`): the name is one line with an ellipsis and a tooltip with the full name (`speakers_tab.rs`); layout width tests pass; **not seen by eye yet** (dev bundle, QA pass 3) | |
| 1.3 `lines_touched` | Carry-over | Built: counts changed lines, not pieces; the daemon test failed before the change (2 for 1 line) and passes after; spec rows updated | `7948601c` |
| 1.4 Last-word check on macOS | Carry-over | Open (needs consent for a real recording) | |
| 1.5 Audio-gate speed baseline | Carry-over | Open (last, after part 2) | |
| 1.6 Music beds vs Silero | Carry-over | Open | |
| 1.7 Windowed audio beyond English | Carry-over | Open | |
| 2 Flash attention (check against DTW first) | Faster transcripts | **Dropped by the plan's own rule** (checked in the source, Dec 1): the vendored whisper.cpp switches DTW token times off when flash attention is on (`whisper.cpp` line 3708: "dtw_token_timestamps is not supported with flash_attn - disabling"), and the product's word times come from DTW (`cm-ai/src/whisper.rs`, `load_with` already has the option, off by default). No measurement needed; the release text does not mention it | `vendor/whisper-rs-sys/whisper.cpp/src/whisper.cpp:3708` |
| 2 Quantised large-v3-turbo "Faster" | Faster transcripts | Waiting for the maintainer: the q5_0 and q8_0 files must be downloaded once for the measurement (none on this Mac; Medium, Large v3 and Turbo are) | |
| 3 Reference sets named (sizes, unseen set) | Speakers | Open (needs two recordings from the maintainer) | |
| 3 Turns aligned to words | Speakers | `speakers::clean_labels` written with 6 tests (snap a mid-phrase turn change to the nearest pause or sentence end within 3 words; absorb runs under 0.8 s into the closer neighbour); **not wired into any flow**: the ship rule needs a word-level speaker-error number on the gate sets (plain labels vs cleaned), which does not exist yet | |
| 3 Spectral and VBx clustering | Speakers | Open | |
| 3 WeSpeaker vs CAM++ | Speakers | Open | |
| 4 Echo spike (build check, then measurement) | Echo removal | Day 1 (Dec 1): builds on macOS arm64 and Linux aarch64 unpatched, on Windows x64 only with four patches (a vendored crate is needed anyway: meson downloads abseil at build time); simulated call: far-end words in the transcript 70 % to 2 %, local words kept 82 % to 74 % (not "no worse" yet); clean mic unchanged. Open: double-talk tuning, more clip pairs, Linux x86_64 build, real call recording | `verification/L1-0.3.9-echo-spike-aec3-2026-12-01-claude.md` |
| QA passes 1 to 3 | Release | Open (first candidate) | |
| QA passes 5 to 9 | Release | Open (release candidate) | |
| Vietnamese drafts for the native reader | Release | Open | |
