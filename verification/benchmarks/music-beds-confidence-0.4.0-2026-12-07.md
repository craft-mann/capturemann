# Music beds and room noise: Silero silence AND low word confidence (0.4.0 E7, Dec 7, 2026)

Status: **PARTIAL. No-go: not shipped.** One machine (M4 Pro), `large-v3-turbo`, the gate sets of
`docs/development/audio-gate.md` (probes are generated, not recordings), words as the app's own path
leaves them (`gate_run --system asr`, now with each word's confidence in the dump), then
`crates/cm-ai/examples/silero_check.rs` with the Silero VAD v5.1.2 model. Code: `0bfcb119`.

Rule tried: a line is removed when its Silero speech share is below T **and** the mean confidence of
its words is below C. T = 0.05, 0.1, 0.2, 0.3, 0.5; C = 0.3 to 0.8.

## Result

| | Words | Silero alone, T = 0.05 | Combined, T = 0.05, C = 0.6 | Combined, T = 0.5, C = 0.8 |
|---|---|---|---|---|
| Invented, Vietnamese music | 227 | 227 removed | **0** | **0** |
| Invented, Vietnamese room | 45 | 45 | **0** | **0** |
| Invented, English music | 20 | 20 | 7 | 7 |
| Invented, English room | 6 | 6 | 2 | 3 |
| Real, English speech | 5567 | 32 lost (0.6 %) | 1 lost | 35 lost |
| Real, Vietnamese speech | 4665 | 51 lost (1.1 %) | 6 lost | 107 lost |

The Silero-alone numbers equal those of the 0.3.9 run
(`music-beds-silero-0.3.9-2026-12-01.md`).

## Why

| Word confidence | median | 10th percentile |
|---|---|---|
| Invented, Vietnamese (272 words) | 0.999 | 0.879 |
| Real, Vietnamese (4665) | 0.975 | 0.631 |
| Invented, English (26) | 0.867 | 0.361 |
| Real, English (5567) | 0.989 | 0.712 |

The recogniser is surer of its invented Vietnamese than of real Vietnamese speech, so no confidence
threshold separates them.

## Verdict

The ship rule asks for a win in English and Vietnamese. The combined rule removes nothing where the
problem is (Vietnamese). The limit stays in the 0.4.0 release text with the 0.3.9 numbers. Not tried:
the segment's no-speech probability and log-probability (not in the plan for 0.4.0).
