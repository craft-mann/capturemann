# L1 macos 0.3.7 regression report (audio)

- **Date:** 2026-11-26T09:19:58Z to 2026-11-26T09:41:58Z
- **Who:** cm-regress (automated)
- **Machine:** Darwin 25.6.0 arm64; GPU: n/a
- **Build:** commit unknown, package folder ``
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier audio --audio-gate-sets /Users/trungtran/cm-audio-gate-data/sets --audio-gate-runner target/release/examples/gate_run --whisper-model /Users/trungtran/Library/Application Support/CaptureMann/ai/models/ggml-large-v3-turbo.bin --whisper-model-id large-v3-turbo --speaker-models /Users/trungtran/source/repos/capturemann/packaging/sherpa/out/models --audio-gate-baseline verification/benchmarks/audio-gate-baseline-0.3.7-2026-11-26.json --audio-gate-out a3_out/gate/fresh.json --out a3_out/gate/out`, tier `audio`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `audio.gate` | PASS | audio quality gate: WER, DER, speaker count, invented words, speed and memory on the public sets against the stored baseline |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| AI-1 | PASS | `audio.gate` |
| AI-8 | PASS | `audio.gate` |
| release-0.3.8-plan A2 | PASS | `audio.gate` |

## Problems found

- None in the cases that ran.
## Not run

- Every selected case ran.

## Evidence of passing cases

- `audio.gate` (1320500 ms): en_primock asr: 5 rows in 138 s; en_ami asr: 5 rows in 75 s; vi_fleurs asr: 4 rows in 54 s; vi_farfield asr: 4 rows in 99 s; vi_mix asr: 4 rows in 58 s; probe_room asr: 9 rows in 36 s; probe_muted asr: 9 rows in 21 s; probe_music asr: 9 rows in 61 s; en_primock diar: 5 rows in 291 s; en_ami diar: 5 rows in 307 s; vi_mix diar: 4 rows in 179 s; fresh run written to a3_out/gate/fresh.json; 74 numbers compared: 0 worse, 0 missing or without margin, 14 better, 60 within the margin better en invente...

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
