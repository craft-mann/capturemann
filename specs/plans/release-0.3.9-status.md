# Release 0.3.9: status board (Dec 1, 2026)

Plan: `release-0.3.9-plan.md`. QA: `release-0.3.9-qa-plan.md`. Updated as work lands; "done" means committed with tests or a stored report, not "verified" unless a report in `verification/` says so.

| Item | Part | State | Where |
| --- | --- | --- | --- |
| CI: cancel test clock, Chocolatey retry | Others | Done, pushed Dec 1; CI result of the push to read | `3ba64ce3` |
| 1.1 Time of split lines | Carry-over | Built with a test (`split_to_fit_timed`: cuts sit on transcript word ends, share by characters only without word times); speaker-turn count in an export not yet checked with a real transcript (QA pass 3) | `7948601c` |
| 1.2 Cut speaker names (tooltip) | Carry-over | Built: the name is one line with an ellipsis and a tooltip with the full name (`speakers_tab.rs`); layout width tests pass; **not seen by eye yet** (dev bundle, QA pass 3) | next commit |
| 1.3 `lines_touched` | Carry-over | Built: counts changed lines, not pieces; the daemon test failed before the change (2 for 1 line) and passes after; spec rows updated | `7948601c` |
| 1.4 Last-word check on macOS | Carry-over | Open (needs consent for a real recording) | |
| 1.5 Audio-gate speed baseline | Carry-over | Open (last, after part 2) | |
| 1.6 Music beds vs Silero | Carry-over | Open | |
| 1.7 Windowed audio beyond English | Carry-over | Open | |
| 2 Flash attention (check against DTW first) | Faster transcripts | Open | |
| 2 Quantised large-v3-turbo "Faster" | Faster transcripts | Open | |
| 3 Reference sets named (sizes, unseen set) | Speakers | Open (needs two recordings from the maintainer) | |
| 3 Turns aligned to words | Speakers | Open | |
| 3 Spectral and VBx clustering | Speakers | Open | |
| 3 WeSpeaker vs CAM++ | Speakers | Open | |
| 4 Echo spike (build check, then measurement) | Echo removal | Open | |
| QA passes 1 to 3 | Release | Open (first candidate) | |
| QA passes 5 to 9 | Release | Open (release candidate) | |
| Vietnamese drafts for the native reader | Release | Open | |
