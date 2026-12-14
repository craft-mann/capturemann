# L1 Windows 0.4.0: 20-minute audio recording with live reading on, stopped and transcribed

- **Date:** 2026-12-14. **Machine:** ThinkPad T490 (Intel UHD 620, 8 logical cores), Windows 11, Realtek microphone array and speakers.
- **Build:** the installed GitHub "Windows package" of `e987558d` (run 49199946911). Headless `cm-daemon` with a private library, config folder and pipe; `ai.live_text` on, model `base`; `start_recording` allowed in the private config.
- **Run:** audio recording of microphone (default) and system audio for 20 minutes (`record start --audio --mic default --system-audio`), a short speech clip played on a loop through the speakers at 15 % volume (system track), the room otherwise quiet, microphone volume 75 %. Sampled every 30 s: daemon CPU, memory, lines and dropped pieces of `ai transcript --live`. Stopped, then `ai transcribe --model base`.
- **Verdict: PARTIAL** (one machine, a quiet room, the speech was played through speakers, not spoken: the microphone track had room noise at about -62 dBFS rms, so the live panel had little to read).

| Number | Result |
| --- | --- |
| Recording length | 1200.75 s wall (asked 1200 s), no warning in the stop answer or the daemon log |
| Files | `mic.wav` and `system.wav` 461 MB each (48 kHz, 32-bit float, two channels: 1200 s) |
| Memory of the daemon | 169 to 194 MB while recording; short peaks of 358 to 376 MB when a live piece was decoded, back to 170 MB each time; no growth over 20 minutes (first sample 191 MB, last 170 MB) |
| CPU of the daemon | mean about 0.5 core; 0.04 core when idle, 1.2 to 2.0 cores during a decode (peak 2.02 cores) |
| Live lines | 4 lines read from the microphone; **2 pieces dropped** (both at about 630 to 660 s, while the processor was busy: 1.9 and 2.0 cores) |
| Transcribe after Stop (`base`) | 617.7 s (10.3 min for 20 min of audio), job finished, no error; 49 lines in the transcript |
| Recording indicator | mic and system audio on; no `mic_silent` chip (microphone never silent) |

**What this shows:** a 20-minute audio recording with live reading on is not damaged, memory stays flat and the recording is complete. **What it does not show:** the CPU share and dropped pieces with a person talking all the time (the microphone was quiet), the `mic.wav` and `system.wav` byte-for-byte against a run without live reading (not compared), a 1 h file, `kill -9`, two jobs at once.

Test files and the private library are deleted from the laptop.
