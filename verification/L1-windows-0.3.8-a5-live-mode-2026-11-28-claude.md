# A5 live-mode gate on Windows, ThinkPad T490 (Nov 28, 2026): PARTIAL

Machine: ThinkPad T490, Windows 11 Pro, Intel Core i7-8665U (4 cores, 8 threads), 32 GB, CPU only, **on AC**. Model `large-v3-turbo`, English.
Build: the lab build of `main` from Nov 27 (`C:\wt\target\release`, whisper.cpp built with the optimisation flags of `packaging/windows/build-windows.ps1`; `cm-daemon.exe` 10:22, `capturemann.exe` 09:11), not the GitHub package. Headless `cm-daemon` with its own library, config and pipe per run, started from a program run in the logged-in user's session (`win-run-in-session.ps1`), `CAPTUREMANN_SECRETS=file`. Script `a5win.ps1` (kept in the scratchpad), procedure `tests/manual/M2H-LIVE.md`.
Input: 20 min of English speech (minutes 3 to 23 of the 39-minute public-speech file) played from the laptop speaker (volume 0.8) into the built-in microphone (level 0.9); mean level about -27 dB with peaks at full scale. Run A: `ai.transcribe_while_recording` off. Run B: on. The wait for the transcript after Stop was **capped at 15 minutes** per run (Turbo on this CPU needs more than an hour); volumes were restored afterwards.

## Results

| Criterion (M2H-LIVE) | A (live off) | B (live on) | Result |
| --- | --- | --- | --- |
| Recording length | 1202.09 s | 1201.86 s | ok |
| Gaps in `tracks.mic` | 0 | 0 | pass |
| Resyncs | 0 | 0 | pass |
| Drift | -2.9 ppm | -2.9 ppm | pass |
| Max offset | 3.6 ms | 8.0 ms | pass (budget 50 ms) |
| Frames delivered / written / dropped / late | 120209 / 120209 / 0 / 0 | 120187 / 120187 / 0 / 0 | pass |
| Daemon CPU while recording (process time, 3 s steps) | mean 2.8 %, max 7.7 % | mean 101 %, max 207 % (minutes 0-7: 7 %, 7-13: 93 %, 13-20: 203 %) | live work uses about two of eight threads |
| Process memory | max 27 MB | max 2099 MB | live loads the model while recording |
| Underrun events (`recording.health`) | not collected | not collected | not checked |
| Stop to transcript ready (target < 30 s in B) | not ready after 902 s: 21.7 % ("about 49 min left") | **not ready after 902 s: 23.8 % ("about 37 min left")** | **FAIL** |
| Equal words A vs B | not compared | not compared | transcripts incomplete when the wait ended |

## What this says

- Recording is clean with live mode on, on Windows as on Linux and macOS: no gap, no resync, no drop, drift under 3 ppm; the offset in B is larger (8.0 ms against 3.6 ms) but far inside the budget.
- Live mode helped little here: 23.8 % against 21.7 % done 15 minutes after Stop; the estimated remaining time was 37 min against 49 min. Turbo on this CPU runs at about 0.25x real time, so nothing short of a faster model or machine meets 30 s. Same result as on the same laptop under Ubuntu (`L1-linux-0.3.8-a5-live-mode-2026-11-27-claude.md`).
- Across the three systems: recording safety passes everywhere; the Stop-to-ready target of 30 s is missed everywhere (macOS M4 Pro 84 s, ThinkPad both systems more than 15 min).

## Limits

One laptop, CPU only, lab build; speaker to microphone with peaks at full scale; no `recording.health` samples; no word comparison; the daemon's processes were stopped after each run so the transcripts were abandoned half done.
