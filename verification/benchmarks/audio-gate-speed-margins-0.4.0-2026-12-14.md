# Audio gate speed margins on a quiet machine (0.4.0 E6), Dec 14, 2026

- **Machine:** the maintainer's Apple M4 Pro MacBook (macOS 26.6.2), the only work running was this gate: no builds, tests or recordings; one idle Linux VM (QEMU) and ssh polling every few minutes. The Mac was on mains power with the display locked.
- **Code:** `e987558d` (`gate_run` release build, `cm-regress` debug build); `large-v3-turbo`; the speaker models of `make sherpa`; the sets in `~/cm-audio-gate-data/sets`. Each run took 13 minutes (12:42 to 12:55, 12:55 to 13:08, 13:08 to 13:21, UTC+7).
- **What was done:** three full `cm-regress --tier audio` runs in a row, compared with the stored 0.3.9 baseline (`audio-gate-baseline-0.3.9-2026-12-03.json`, which came from three runs on a machine shared with other work) and made into a new three-run baseline (`audio-gate-quiet-3runs-0.4.0-2026-12-14.json`, **not** installed as the gate's baseline).
- **Verdict: PARTIAL** (one machine, one day).

## Result

| Question | Answer |
| --- | --- |
| Accuracy numbers (WER, DER, speaker count, invented words) against the 0.3.9 baseline | all within their margins in all three runs (72, 73 and 68 of 74 numbers within the margin; the others are speed, see below). Nothing was better than the margin and no accuracy number was worse |
| Speed (`rtf_diar`) against the 0.3.9 baseline | **slower** than the baseline by more than the 15 % floor in every run: 2, 1 and 6 of 74 numbers flagged (for example `en/en_primock` 21.67 in the baseline, 18.26 now: 16 % lower) |
| Run-to-run spread of speed on this quiet machine | up to **11 %** of the median for one number (`vi/vi_fleurs` `rtf`: 22.08, 19.80, 20.53), 9 to 10 % for three more; 18 speed numbers in all |
| Can the speed margin be narrowed? | **No.** The rule `max(3 x spread, 15 % floor)` already gives 33 % for the noisiest number, and a quiet machine still varies by about 10 % between identical runs, so a floor below 15 % would fail on noise. The 15 % floor is kept |

Why the machine is 16 % slower than in the 0.3.9 baseline is **not established** (a later macOS build, thermal state and the baseline's own machine state are all possible; no control run was made). The speed flags above are therefore not read as a product regression. Because of them the gate would fail on this machine against the 0.3.9 baseline; a new baseline for this machine (the stored three-run file) should replace it only through the normal process in `docs/development/audio-gate.md` ("When the baseline changes"), by a decision, not to make a run pass.

Nothing in the product changed for this measurement.

## Addendum, Dec 15, 2026 (0.4.1 F3): is the code the cause?

No control run was made (a gate run takes 13 minutes of full CPU). A code comparison was made instead: `git diff v0.3.9 v0.4.0` shows no change in `cm-ai/src/whisper.rs`, `pieces`, `pipeline.rs`, `audio`, `speaker_engine`, `speakers`, `transcribe.rs`, the vendored whisper.cpp and sherpa crates, or in the dependency versions (`Cargo.lock` differs only in the workspace version number 0.3.9 -> 0.4.0). The only new code in `cm-ai` is `live_text.rs`, which the gate does not call. The 16 % is therefore not from a change in the transcription or speaker code between the two releases; it comes from the machine (macOS build, thermal state, what else ran when the baseline was made). Still not measured: a 0.3.9 build and a 0.4.0 build run back to back on this Mac.

