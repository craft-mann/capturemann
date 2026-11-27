# Last-word check, Windows lab laptop (Nov 27, 2026)

Result: **PASS** for the question asked (no word ends at or before its own start); 38 small overlaps between neighbouring words noted below. Only one system (Windows) and one model (`small`, English).

- Build: lab build of `main` at `991cc043`+ (daemon 0.3.7 version string; includes A1 windowed audio and A3), `capturemann` and `cm-daemon` built on the ThinkPad with the whisper.cpp optimisation flags of `packaging/windows/build-windows.ps1` (`CMAKE_*_FLAGS_RELEASE=/O2 /Ob2 /DNDEBUG /MT`, AVX2 baseline), `--no-default-features` (no speaker engine; not needed here). Own library, config and socket (`lwcheck2`).
- Input: 39.2 min of real public speech (PriMock57 and AMI), imported as a recording; `ai transcribe --model small --language en` through the real daemon, then `ai transcript --words`.
- Time: 35 min wall for 39.2 min of audio (1.1x real time).
- Words: 5314, covering 2354.6 s (the whole file). Last word "Yeah." 282,477,600 to 282,551,400 ticks.
- Words with end <= start: **0**. Non-monotone starts: 0. Shortest word 1 ms (7 words under 20 ms), longest 1300 ms.
- Neighbouring words where one ends after the next starts: 38 (median 20 ms, max 610 ms). Not a last-word defect; not compared with 0.3.7.
- Not run: Linux and macOS, `large-v3`, other languages, the speaker step.

## What went wrong on the way (kept so the numbers are not misread)

- A first launch over ssh died when the session ended. The relaunch then reached a stale daemon of an earlier run (same socket name) and a first report of 15 of 39 min was written from it; that report is withdrawn (replaced by this one).
- A first build on the lab laptop compiled whisper.cpp with no optimisation (plain `cargo build --release` on Windows drops /O2): the same 108 s clip took 591.5 s there, 64.5 s with the shipped 0.3.7 package, 73.5 s with the rebuilt lab build. The shipped packages were never affected. Lab builds on Windows must set the flags in `packaging/windows/build-windows.ps1` (or use that script).
- Lab laptop: `tphkload` (ThinkPad hotkey loader) had used about 20 h of CPU; stopping it changed nothing measurable.
