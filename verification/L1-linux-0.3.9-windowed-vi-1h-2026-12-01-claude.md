# Windowed audio on Linux with Vietnamese, 1 h tile (Dec 1, 2026)

Status: **PARTIAL** (0.3.9 carry-over 1.7, Linux part). One machine: ThinkPad T490 (Intel i5-8265U class, 8 threads, 30 GB, Ubuntu 24.04 X11, CPU only).

- Build: `main` at `8cf07cf3` (0.3.9 work, windowed code of 0.3.8), `cargo build --release -p cm-ai --examples`, sherpa libraries by `make sherpa`.
- Input: `vitile1h` from `tests/tools/a1_tile.py`: the three `vi_mix` clips (FLEURS voices mixed, 3 speakers) repeated to 3602.3 s (15 tiles). A tile repeats the same few minutes: it shows memory and stitching over a long file, not how a real meeting reads (see the tool's note).
- Run: `a1_long_audio --tasks transcribe,speakers --model ggml-small.bin --model-id small --language vi --people 3`, one job at a time.

| | Result |
|---|---|
| Peak memory (getrusage) | 1.14 GB (ps samples 1.08 GB); 0.29 GB after the tasks |
| Transcription | 2039.5 s for 3602 s of audio (0.57 x real time), 8257 words |
| Speakers | 502.6 s, 3 found, 3 true |
| Word error against the tile's reference | 35.27 % (2519 substitutions, 191 insertions, 209 deletions, 8275 words) |
| Diarization error | 17.49 % (missed speech 549.2 s of 3264.7 s scored, false alarm 4.2 s, confusion 17.7 s) |
| Wall time | 42 min 26 s |

Reading: memory is flat (the 4 h figure on the Mac was 2.4 GB with Medium; here `small` and 1 h). Insertions are 2.3 % of the reference words, which gives no sign of looping pieces being kept (a repeated piece would show as many insertions), but no run without the repeat check was made, so this is absence of a symptom, not a measured effect of the check. The word error is that of the `small` model on Vietnamese and is not compared with the unwindowed code. Missed speech (17 % of scored time) is the diarizer's, as on the other sets.

Not done: Windows (needs the lab build tree), a Mac with 16 GB, a comparison against the 0.3.7 code, Medium or Large v3 on this machine.
