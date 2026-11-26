# Audio quality gate: baseline of the 0.3.7 audio code (Nov 26, 2026)

## 1. Question and short answer

What do the current transcript and speaker engines (the 0.3.7 behaviour) score on a fixed set of public English and Vietnamese clips, and what margins may a later change move them by before the gate fails? (Plan item A2 of `specs/plans/release-0.3.8-plan.md`.)

- **Measured, three runs, `large-v3-turbo`:** English WER 22.5 % (PriMock57 18.3 %, AMI 26.1 %), DER 20.2 %; Vietnamese WER 20.6 % (clean FLEURS 13.4 %, far-field 29.3 %), DER 23.9 % on the synthetic two-to-three-speaker mix.
- **The accuracy numbers did not move between the three runs** (spread 0), so their margins sit at the floors: WER 0.5 point, DER 1 point, speaker-count error 0.25, invented words 5 per hour. Speed and memory did move with the machine's load, so their margins are wide and the speed part of the gate is weak (section 4).
- **D4 is measured:** on synthetic non-speech probes the Vietnamese path writes 900 to 2940 invented words per hour (the "Hãy subscribe cho kênh ..." sign-off), the English path 120 to 233; the shape check dropped none of it. This is the number A3 has to beat.

## 2. Setup

- Code: commit `85400c97` (the A2 runner on top of the 0.3.7 audio code; the audio paths are those of the 0.3.7 release). Machine: Apple M4 Pro, macOS 26 (Darwin 25.6.0 arm64), 48 GB, **busy: load average 26 to 70 during the runs** (two other agents and a build ran at the same time), so every speed number is rough.
- Model: `ggml-large-v3-turbo` from the app's model folder, the quiet-input lift on, the Vietnamese shape check where `guard::applies_to` allows it; speaker engine: the shipped `SherpaDiarizer` with the models in `packaging/sherpa/out/models`. Wrapped with `/tmp/cm-gpu nice -n 10`, one heavy process at a time.
- Wall time per run: 1964 s, 1450 s and about 1400 s.
- Repeat: `docs/development/audio-gate.md` (build the sets, run `gate_run`, `cm-regress --audio-gate-make-baseline run1.json,run2.json,run3.json --audio-gate-out <file> --commit <sha>`). Baseline file: `audio-gate-baseline-0.3.7-2026-11-26.json` (every run's value is kept under `run_values`).
- Margin rule: `margin = max(3 x (largest - smallest of the runs), floor)`; WER, DER, invented words per hour and speaker-count error are absolute (0.01 = 1 point), speed and memory are fractions of the baseline.

## 3. Data

All audio stays in `~/cm-audio-gate-data/` (outside the repository); `sets/manifest.json` there holds a SHA-256 per file. Total about 138 minutes.

| Set | Clips | Minutes | Source and licence (checked at the source) |
|---|---|---|---|
| `en_primock` | 4 | 19.6 | PriMock57, CC BY 4.0 (its `LICENSE.md`) |
| `en_ami` | 4 | 19.6 | AMI headset mix, CC BY 4.0 (AMI licence page; the Hugging Face mirror card states none) |
| `vi_fleurs` | 3 | 12.9 | FLEURS `vi_vn`, CC BY 4.0 |
| `vi_farfield` | 3 | 12.9 | the same clips convolved with OpenSLR SLR26 simulated room impulse responses (Apache-2.0) and synthetic room noise |
| `vi_mix` | 3 | 12.0 | FLEURS voices overlapped (two clips of 2 speakers, one of 3), made the same way |
| `probe_room`, `probe_muted`, `probe_music` | 4 per language | 8 per set and language | synthesised room noise, muted dither and tone/chord music beds; expected result: no words |

Not used: OpenSLR SLR28 (contains third-party RWCP, REVERB and AIR impulse responses), MUSAN (per-file licences not checked), VIVOS (non-commercial). Tuning and held-out clips alternate within each set. The maintainer's private meetings are not part of this baseline (`CM_GATE_PRIVATE_DIR` is not read yet).

## 4. Results (mean of three runs)

| Group | WER | DER | Speaker-count error | Invented words per hour | Real-time factor | Peak memory, transcript (MB) | Peak memory, speakers (MB) |
|---|---|---|---|---|---|---|---|
| `en` | 22.5 % | 20.2 % | 0.25 | 178 | 13.6 | 2128 | 408 |
| `en/en_ami` | 26.1 % | 23.1 % | 0.50 | - | 15.4 | 2039 | 399 |
| `en/en_primock` | 18.3 % | 17.5 % | 0.00 | - | 9.1 | 2128 | 383 |
| `en/probe_music` | - | - | - | 233 | 11.6 | 2035 | - |
| `en/probe_muted` | - | - | - | 120 | 38.3 | 1977 | - |
| `en/probe_room` | - | - | - | 180 | 20.0 | 1998 | - |
| `vi` | 20.6 % | 23.9 % | 0.67 | 1823 | 14.2 | 2084 | 389 |
| `vi/vi_fleurs` | 13.4 % | - | - | 111 | 15.1 | 2054 | - |
| `vi/vi_farfield` | 29.3 % | - | - | 1881 | 7.6 | 2023 | - |
| `vi/vi_mix` | 19.2 % | 23.9 % | 0.67 | 10436 | 11.6 | 2063 | 389 |
| `vi/probe_music` | - | - | - | 2940 | 17.3 | 2035 | - |
| `vi/probe_muted` | - | - | - | 900 | 58.9 | 1977 | - |
| `vi/probe_room` | - | - | - | 1710 | 29.7 | 1998 | - |

Real-time factor is audio seconds per processing second (higher is faster). Peak memory is the process peak (`/usr/bin/time -l`) over the whole set.

**Margins** (English / Vietnamese): WER 0.5 point / 0.5 point; DER 1 point / 1 point; speaker-count error 0.25 / 0.25; invented words per hour 5 / 4.6; peak memory of the transcript 10 % / 10 %, of the speakers 16 % / 10 %; real-time factor 82 % / 63 %. Spread of the three runs: 0 for WER, DER, speaker count and invented words (the engine is deterministic on the same input); real-time factor 0.27 and 0.21, memory 1 % to 5 %.

## 5. What this does not show

- The speed margins are wide (the runs shared a busy machine), so the gate cannot catch a speed regression of less than about 60 to 80 %; speed should be re-baselined on a quiet machine before the release.
- The Vietnamese speaker labels of `vi_mix` are inferred (FLEURS publishes no speaker id and the vi_vn test split has few voices; a different voice model grouped them), so its DER and speaker-count error are relative to those labels and only two clips have 2 speakers and one has 3. A 4-speaker Vietnamese mix was not made.
- The `vi_mix` invented-words rate (10 436 per hour) rests on very few seconds of non-speech and is not comparable to the probes.
- The English clips overlap meetings used in earlier tuning (AMI IS1009a, b, d): the sets are a regression gate, not a clean held-out set for new English tuning.
- The probes are synthetic. Only `large-v3-turbo` is gated; `medium` and `large-v3` are not.
- WER is computed with the project's `measure` code (case, marks and punctuation folded).

## 6. Decision and follow-up

- Adopt this file as the 0.3.7 baseline for the gate (`cm-regress --tier audio`, never in the default tiers).
- A3 (the hallucination rule) is measured against the probe rows above: the target is fewer invented words per hour on `vi/probe_*` and `en/probe_*` with no WER loss on the clean sets beyond the margins.
- A1 (windowed audio) is judged against the memory columns (about 2.1 GB for the transcript of 63 minutes, about 0.4 GB for the speakers) and the WER and DER rows (margin 0.5 point and 1 point).
- Open: re-measure speed on a quiet machine; add a real-meeting private check; add more Vietnamese speakers.
