# A5 live-mode gate on macOS, MacBook (Apple M4 Pro, 48 GB), Nov 28, 2026: PARTIAL

Machine: Apple M4 Pro, 48 GB, macOS 26.6.2, **on battery the whole time** (the maintainer did not plug in; battery 80 % at start). Model `large-v3-turbo`, English.
Build: `make bundle-dev` of `main` at `dc0fe45e` (`target/bundle/CaptureMann-dev.app`, signed with the local dev identity). Each run used a **second instance** of that bundle (`open -n`) with its own library, config and socket in `/tmp/a5mac`; the maintainer's own app (pid 98544) was not touched and kept running. Script `a5mac.sh` (kept in the scratchpad), procedure `tests/manual/M2H-LIVE.md`.
Input: 20 min of English speech (minutes 3 to 23 of the 39-minute public-speech file) played from the Mac's speaker at output volume 38 % into the built-in microphone; `--preset room --people 2`. Run A: `ai.transcribe_while_recording` off. Run B: on.

## Results

| Criterion (M2H-LIVE) | A (live off) | B (live on) | Result |
| --- | --- | --- | --- |
| Recording length | 1200.18 s | 1199.87 s | ok |
| Gaps in `tracks.mic` | 0 | 0 | pass |
| Resyncs | 0 | 0 | pass |
| Drift | -2.2 ppm | -2.3 ppm | pass |
| Max offset | 2.7 ms | 2.7 ms | pass (budget 50 ms) |
| Frames delivered / written / dropped / late | 112517 / 112517 / 0 / 0 | 112488 / 112488 / 0 / 0 | pass |
| Daemon process CPU (`ps`, every 2 s) | mean 10.4 %, max 17.7 % | mean 4.3 %, max 78 % | live work shows as a burst; no effect on the recording |
| Process memory | max 137 MB | max 2070 MB | live loads the model while recording |
| Underrun events (`recording.health`) | not collected | not collected | not checked |
| Stop to transcript ready (target < 30 s in B) | offline baseline 287 s (see below) | **84 s** (diarize 41 s in parallel) | **FAIL**: live cut the wait by about half but did not reach 30 s |
| Equal words | n/a | B's live result vs a fresh offline transcript of B's own audio: **2060 words, identical** | pass |

Notes on the table:
- Run A's own transcript did not start: the model import ran before the new app instance was ready (`daemon_unavailable`), so no model was installed in that library. The recording is unaffected. The baseline was made afterwards by transcribing A's saved recording with the same model in a fresh instance with nothing else running: 287 s. A fresh offline run on B's audio took 153 s. The two baselines differ because of start-up and model-load state (A's was the first run after the instance started); the honest range for turbo on this Mac is 150 to 290 s for 20 min of speech.
- A and B are two different acoustic recordings (speaker into microphone), so their word lists differ (2012 and 2060 words, 84 % alike); only the same-audio comparison above counts for "equal words".
- No transcript word has `end <= start` in either run.

## What this says

Recording is clean with live mode on: no gap, no resync, no drop, drift 2 ppm, same as with it off. Live transcription is correct (same words as offline). It halves the wait at Stop on an M4 Pro (about 150 to 290 s offline, 84 s with live) but does not meet the 30 s target set for it; the target was not reached on the ThinkPad either (`L1-linux-0.3.8-a5-live-mode-2026-11-27-claude.md`). Per the plan's decision rule the feature is neither failing the recording-safety part nor meeting the speed target: the recording-safety part is met.

## Limits

One Mac, one model; on battery; speaker to microphone; run A's transcript made after the fact; no GPU or `recording.health` samples; CPU from `ps`, not Activity Monitor; Intel Mac not available.
