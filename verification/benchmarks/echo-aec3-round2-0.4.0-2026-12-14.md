# Echo removal (WebRTC AEC3), 0.4.0 item E8, round 2: double-talk guard measured offline

Status: **PARTIAL. Result: NO-GO by the plan's rule** (removes at least 80 % of the far-end words AND the local speaker's words kept not worse than without it, in double talk too, no margin). Simulated calls only (clips and simulated room impulse responses from `~/cm-audio-gate-data`), offline, macOS arm64, no microphone, screen or camera recording, no real call. Not a statement about real rooms, speakers or tracks with clock drift.

## Method

- Code: `spikes/spike-aec` (AEC3 via `webrtc-audio-processing` 2.1.0, bundled; now reads 16 kHz or 48 kHz mono 16-bit WAV) plus Python scripts in the session scratchpad (data generation, the guards, scoring); transcription by `asr_bench` (the app's own `transcribe_pieces`, `ggml-large-v3-turbo`, English, one job at a time).
- Far end: first 150 s of a PriMock57 consultation, scaled to 0.0965 RMS. Local speaker: first 150 s of another consultation, silent except 0 to 30 s and 90 to 120 s (double-talk windows, 60 s), scaled to 0.054 RMS over the windows. Microphone = local + echo; echo = far end convolved with a simulated room impulse response (RIR), delayed, scaled to 0.7 or 0.4 of the far-end RMS (the 0.3.9 setup used 0.7).
- Four clip pairs: A (far day1_c03, local day2_c02), B (day3_c02, day4_c03), C (day5_c02, day1_c04), D (day2_c03, day3_c03). RIRs: medium room Room120-00026 (as in 0.3.9), small room Room120-00026, large room Room106-00043. Delays 60 and 120 ms. 48 kHz: the same signals up-sampled to 48 kHz, processed at 48 kHz, down-sampled.
- Scores: **far-end words found** = words of the far-end-only transcript covered by runs of 3 or more matching words in the transcript of the processed microphone (of about 340 to 400); **local words kept** = words of the local-only transcript, inside the double-talk windows (+- 0.5 s), matched in order against the words of the transcript inside those windows (of 126 to 142). "Far removed" = 1 - found(processed) / found(raw microphone), pooled over the conditions of a row.
- Guards (applied offline to the AEC3 output; the double-talk detector is the ratio of the output energy to the microphone energy over 100 ms, ground-truth AUC 0.86 to 0.92 on the four pairs; a Geigel detector scored 0.74 to 0.80 and was not used):
  - **aec**: plain AEC3 output (as in 0.3.9, default settings).
  - **guard0.3 / guard0.5**: where the far-end track is audible and the ratio is below 0.3 (0.5), use the AEC3 output, otherwise the raw microphone; 300 ms hangover, 30 ms cross-fade.
  - **soft**: per 10 ms, mix = w x microphone + (1 - w) x AEC3 output, w rising linearly from 0 at ratio 0.2 to 1 at 0.6; raw microphone where the far end is silent.
  - (An earlier variant "gate", AEC only where the far end is audible, behaved like plain AEC; 8 conditions only.)
- Thresholds were first looked at on pair A and then run on all pairs, so the four pairs are not independent test data for them.

## Results (difference in local words kept vs the raw microphone, in percentage points of the local words; "worse in n/N" counts conditions with a lower count)

| Setting (conditions) | raw: local kept | aec: far removed / kept change | guard0.3 | guard0.5 | soft |
|---|---|---|---|---|---|
| medium room, 60 ms, echo 0.7 (4) | 55 % | 99 % / +3.5 (worse 1/4) | 75 % / +3.8 (1/4) | 81 % / +2.5 (2/4) | 99 % / +2.7 (2/4) |
| medium room, 60 ms, echo 0.4 (4) | 68 % | 98 % / +2.5 (1/4) | 78 % / +1.6 (2/4) | 80 % / -1.5 (3/4) | 98 % / +3.4 (0/4) |
| **small room**, 60 ms, 0.7 (4) | 64 % | 99 % / **-14.4 (4/4)** | 84 % / -3.4 (2/4) | 85 % / -5.2 (3/4) | 99 % / **-11.4 (3/4)** |
| **large room**, 60 ms, 0.7 (4) | 62 % | 100 % / **-9.9 (4/4)** | 77 % / -2.8 (2/4) | 77 % / -4.7 (3/4) | 99 % / -1.5 (3/4) |
| medium room, 120 ms, 0.7 (4) | 54 % | 99 % / +3.8 (1/4) | 76 % / +1.7 (3/4) | 82 % / +3.1 (2/4) | 100 % / +3.7 (1/4) |
| 48 kHz, medium room (3) | 59 % | 99 % / +9.2 (0/3) | 74 % / +7.4 (0/3) | 79 % / +6.4 (0/3) | 99 % / +0.9 (1/3) |
| repeat runs with other noise seeds (10) | 60 % | 99 % / +3.8 (2/10) | 77 % / +5.4 (1/10) | 78 % / +3.0 (2/10) | 99 % / +5.9 (2/10) |
| **all 33 conditions** | 60 % | **99 % / +0.2** (sd 9.4, se 1.6; worse in 13/33) | 77 % / +2.4 (sd 6.6, se 1.1; worse 11/33) | **80 % / +0.8** (sd 7.4, se 1.3; worse 15/33) | 99 % / +1.5 (sd 9.3, se 1.6; worse 12/33) |

The "repeat runs" row and the 48 kHz row repeat the same pair/RIR conditions, so they are not independent of the rows above; "all 33" counts every run as one condition. Conditions where far-end removal alone reached 80 %: aec 33 of 33, soft 33 of 33, guard0.5 14 of 33, guard0.3 11 of 33.

Raw per-condition counts (far words found, local words kept) are in `/private/tmp/claude-502/-Users-trungtran-source-repos-capturemann/295814b8-d20e-43b7-9322-c2aa416615b6/scratchpad/results.jsonl` (session scratchpad, not stored in the repository).

## Spread between repeated runs

AEC3 itself was bit-identical over three runs of the same input (max sample difference 0). The spread comes from the transcriber: the same condition re-run with sub-audible noise (about -90 dBFS, seeds 0, 1, 2; five conditions) moves local words kept by a standard deviation of **1.4 points (raw), 3.3 (aec), 3.6 (guard0.5), 2.1 (guard0.3), 3.0 (soft)**, a range up to 4.9 / 8.7 / 11.3 / 7.9 / 9.5 points. Far-end removal of guard0.5 in those groups ranged 71 to 89 %, of guard0.3 67 to 86 %. Between conditions the difference to raw has sd 6.6 to 9.4 points. So a difference below about 3 points in one condition is noise; the pooled means (33 conditions, se 1.1 to 1.6) are good to about +-3 points. The 0.3.9 note ("nominally identical runs differ by 8 points") is consistent with this transcriber spread.

## Verdict: NO-GO

Against the rule (at least 80 % far-end words removed AND local words kept not worse, in double talk too, no margin):

- **Plain AEC3 and the soft mix remove 99 % of the far-end words but cost local words in small and large rooms** (aec -14.4 and -9.9 points, worse than the raw microphone in all 8 of those conditions; soft -11.4 and -1.5). They looked fine in the medium room (+3.5 points), which is why one clip pair and one RIR (as in 0.3.9) is not enough.
- **The hard guards (guard0.3, guard0.5) keep local words better but give back the echo removal**: 77 % and 80 % pooled (guard0.5 only 14 of 33 conditions at 80 % or more; 71 to 89 % between repeats of one condition), still worse than raw in 11 and 15 of 33 conditions, and -3 to -5 points in small and large rooms. Raising the near-end threshold trades one number for the other along one line; no setting reached 80 % removal and no loss in every room.
- Pooled over everything, aec +0.2 and guard0.5 +0.8 points are inside the noise (se 1.3 to 1.6), i.e. "not worse on average", but the rule says in double talk too and the small and large room cases are clearly worse and outside the spread.
- A caveat that cuts the other way: in these simulations the echo is as loud as or louder than the local speaker, so the raw microphone already loses 30 to 45 % of the local words to the far-end speech (kept 54 to 68 %), which is why AEC3 looks better than raw in the medium room. If the local speaker is much louder than the echo (the 0.3.9 setup kept 82 %), Whisper ignores the echo (the weaker-echo test in 0.3.9 gave 0 % far-end words before any processing) and there is little to remove.

**E8 stays a Known limit for 0.4.0.** Nothing was implemented in product crates.

## What was tried (this round)

1. Double-talk guard as the first test: far-end-audible gate (aec only where the system track is audible), hard switch by a near-end-dominance detector with hangover (two thresholds), soft per-frame mix by the same detector. Detector choice: output/microphone energy ratio against a Geigel detector (ratio better).
2. More clips and rooms than 0.3.9: 4 clip pairs, 3 RIRs (small, medium, large), delays 60 and 120 ms, echo levels 0.7 and 0.4, 48 kHz (3 conditions), 2 extra noise seeds for the spread. 33 conditions, 4 to 6 transcriptions each (about 170 transcriptions).
3. Not tried: tuning AEC3's internal suppressor per room (0.3.9 tried it: no setting beat the default), AEC3 with a measured delay hint from the real tracks, a second pass that mixes the AEC3 output with a Whisper-side check, any real recording of a call with clock drift between system and microphone tracks (needs consent), real speakers and rooms, other languages (English only).

## Decision for the maintainer

Keep the plan's rule: no-go, document as a Known limit. If the maintainer wants a reduced version (for example "use AEC3 only when the user turns it on and says speakers are in use"), that is a product decision against the rule: it would need the small/large room loss (-10 to -14 points for plain AEC3) to be acceptable to the user, plus the build cost in the plan (four Windows patches, a vendored crate). No numbers here support shipping it as a default.

Code changed for the spike: `spikes/spike-aec/src/main.rs` (reads 16 kHz or 48 kHz). No commit made.
