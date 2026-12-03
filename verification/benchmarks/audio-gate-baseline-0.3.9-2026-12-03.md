# Audio-gate speed baseline, 0.3.9 (Dec 3, 2026) — PARTIAL

Item 1.5. Three runs of `cm-regress --tier audio` (model `large-v3-turbo`, shipped speaker models) on commit `b30124bd`, one machine class: **MacBook Pro M4 Pro, macOS (Darwin 25.6.0 arm64)**. File: `audio-gate-baseline-0.3.9-2026-12-03.json` (built with `--audio-gate-make-baseline`).

**Load:** the Mac was in use during all three runs (load average 9.5 at the start of each, `nice -n 5`); each run took 670–686 s. The numbers are therefore a busy-machine baseline, not a quiet-machine one.

| Group | rtf (3 runs) | rtf_diar | peak ASR RSS (MB) | WER | DER |
| --- | --- | --- | --- | --- | --- |
| en | 17.2 / 17.9 / 17.7 | 21.9 / 22.4 / 21.6 | 2172 / 2160 / 2171 | 22.49 % (all runs) | 20.16 % |
| vi | 20.4 / 20.6 / 20.4 | 24.0 / 23.7 / 23.6 | 2140 / 2154 / 2127 | 18.93 % | 23.87 % |

- Quality numbers (WER, DER, invented per hour, speaker counts) are identical in all three runs; only speed and memory vary.
- Margin rule `max(3 x spread, floor)`: speed margins stay at the 15 % floor except en_ami (49 %), vi_fleurs (45 %) and the muted probes, whose short sets swing most under load.
- Not measured: a quiet machine (the open item from 0.3.8 remains for the speed margins), Windows and Linux (own machine classes).
- Pinned from the data: baseline is valid for speed only on this machine class.
