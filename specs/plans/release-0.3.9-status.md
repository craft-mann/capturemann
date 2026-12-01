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
| 3 Reference sets named (sizes, unseen set) | Speakers | Named (Dec 1): the gate sets with reference turns (en_primock 4, en_ami 4, vi_mix 3 clips; Vietnamese is synthetic, FLEURS voices mixed) plus a **count-only** set from the maintainer's own library: 5 recordings with the maintainer's speaker counts (4, 5, 6 Vietnamese; 3+ and 5+ English, the last two as lower bounds), kept outside the repository (`~/cm-audio-gate-data/library-counts`, no titles here). Stored results of older engine versions found 6, 5, 6, 3 and 5 speakers (the 4-speaker meeting got two extra speakers of 4 % and 1 % of the talk time). No reference turns exist for these, so they give a count error only, not a DER. The unseen set: the 5 library recordings, never used for tuning | |
| 3 Turns aligned to words | Speakers | **Measured, does not win, held back** (Dec 1): word-level speaker error on the 11 gate clips with references (6479 scored words, turbo, shipped diarizer): plain 11.36 %, with `clean_labels` 11.44 %. English 8 clips: better on 3, worse on 3 (AMI IS1009b 2.8 to 3.8 %, primock day4 10.6 to 11.6 %), Vietnamese mix 3 clips: 26.2 to 25.6 % on one, 0 on two; turns fall a little (24 to 22). The errors come from the diarizer (AMI IS1009d 47 %), not from where turns are cut. `clean_labels` stays in `cm-ai` unused; no wiring, no release text line. Dumps: `~/cm-audio-gate-data/dumps-0.3.9` (`GATE_DUMP`, `word_speakers` example) | `b9f00be1` |
| 3 Spectral and VBx clustering | Speakers | Open | |
| 3 WeSpeaker vs CAM++ | Speakers | Open | |
| 4 Echo spike (build check, then measurement) | Echo removal | Day 1 (Dec 1): builds on macOS arm64 and Linux aarch64 unpatched, on Windows x64 only with four patches (a vendored crate is needed anyway: meson downloads abseil at build time); simulated call: far-end words in the transcript 70 % to 2 %, local words kept 82 % to 74 % (not "no worse" yet); clean mic unchanged. Open: double-talk tuning, more clip pairs, Linux x86_64 build, real call recording | `verification/L1-0.3.9-echo-spike-aec3-2026-12-01-claude.md` |
| QA passes 1 to 3 | Release | Open (first candidate) | |
| QA passes 5 to 9 | Release | Open (release candidate) | |
| Vietnamese drafts for the native reader | Release | Open | |
