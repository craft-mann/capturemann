# Windowed audio on Windows with Vietnamese, 1 h tile (Dec 1, 2026)

Status: **PARTIAL** (0.3.9 carry-over 1.7, Windows part). One machine: ThinkPad T490 (same as the Linux run), Windows 11, CPU only.

- Build: lab build of `54405d4c` (`--no-default-features`, so **no speaker engine: transcription only**), MSVC `/O2`, `a1_long_audio` and `measure` examples. `54405d4c` only makes the memory reading work on Windows. Model `small`, SHA-256 `1be3a9b2…` checked. FFmpeg: the lab copy `C:\wt\bundles\ffmpeg`.
- Input: the same `vitile1h` tile as the Linux run (3602.3 s, repeated `vi_mix`; shows memory and stitching, not a real meeting). Run: `--tasks transcribe --model small --language vi`.

| | Windows | Linux (same tile) |
|---|---|---|
| Peak memory (getrusage) | 1.06 GB (samples 0.99 GB); 5 MB after | 1.14 GB |
| Transcription | 2396.5 s (0.67 x real time), 8268 words | 2039.5 s, 8257 words |
| Word error | 35.36 % (2535 substitutions, 192 insertions, 199 deletions, 8275 words) | 35.27 % |
| Insertions | 2.3 % of reference words | 2.3 % |

Reading: memory is flat and the word error matches Linux within 0.1 point, so the windowed path gives the same text on Windows. Insertions show no sign of looping pieces (absence of a symptom, not a measured effect of the check). Windows is 17 % slower than Linux here (lab build, other background load not controlled).

Not done: speakers on Windows (no engine in this build; the CI package has it), a 16 GB Mac, a comparison with the 0.3.7 code.
