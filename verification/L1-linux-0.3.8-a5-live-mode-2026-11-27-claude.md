# A5 live-mode gate on Linux, ThinkPad T490 (Nov 27, 2026): PARTIAL

Machine: ThinkPad T490, Ubuntu 24.04, kernel 7.0.0-43, 8 CPUs, 31 GB, no GPU path for Whisper (CPU). Model `large-v3-turbo`.
Build run: the **0.3.7 Linux x86_64 package** (`capturemann-0.3.7-linux-x86_64`), not a 0.3.8 candidate. Live mode itself is unchanged since 0.3.7; A1 (windowed audio) is not in this build. Script `~/lab/a5.sh` (kept on the lab laptop), procedure `tests/manual/M2H-LIVE.md`.
Input: about 20 min of English speech played from the laptop speaker into the microphone (Capture 40 %, Mic Boost 0). Run A: `ai.transcribe_while_recording=false`. Run B: `true`. Run A started on battery, then AC from 15:13 (the maintainer plugged it in); run B was on AC.

## Results

| Criterion (M2H-LIVE) | A (live off) | B (live on) | Result |
| --- | --- | --- | --- |
| Recording length | 1200.85 s | 1200.15 s | ok |
| Gaps in `tracks.mic` | 0 | 0 | pass |
| Resyncs | 0 | 0 | pass |
| Drift | 7.77 ppm | 7.94 ppm | pass (budget 50 ms over the run: under 10 ms) |
| Max offset | 11.5 ms | 8.9 ms | pass (budget 50 ms) |
| Frames dropped / late | 0 / 0 | 0 / 0 | pass |
| Daemon CPU while recording | mean 4.5 %, max 13.1 % | mean 34 %, max 100 % | live cost is visible only after minute 10 |
| Daemon memory while recording | max 53 MB | max 2219 MB | live loads the model at about minute 10 (2.1 GB) |
| Stop to transcript ready (< 30 s in B) | not ready after 3640 s (72 %) | **not ready after 3637 s (73 %)** | **FAIL on this laptop** |
| Equal words A vs B | not comparable | not comparable | transcripts were partial (600 s of 1200 s) when the script gave up |

Underruns (`recording.health`) were not stored by the script: not checked.

## What this says

- Recording itself is clean with and without live mode: no gap, no resync, no drop, drift under 8 ppm.
- Live mode did not bring Stop-to-ready under 30 s. In B, live started only after about 10 minutes (CPU rises from t=655 s) and used about two threads (load 2 of 8); at Stop the full job still needed about 83 min, the same as A. Turbo on this CPU runs at about 0.25x real time (20 min of audio needs about 83 min), so no live scheme can catch up here.
- The gate is therefore **not met on a ThinkPad T490 with large-v3-turbo**. It says nothing about Apple silicon or about the default model (small), which are where the gate was written for.
- The script stopped waiting at 720 polls (3640 s) and killed the daemons; the word comparison used partial transcripts and is void.

## Limits

0.3.7 package; one machine; CPU only; speech through a speaker; run A partly on battery; no `recording.health` samples; no Windows or macOS run.
