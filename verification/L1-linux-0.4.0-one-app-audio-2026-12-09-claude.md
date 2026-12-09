# AUD-2 report: recording one app's audio on Linux

- **Date:** 2026-12-09
- **Who:** Claude (scripted: `cm-daemon` and CLI of the package, private library, no window)
- **Machine:** ThinkPad T490, Ubuntu 24.04, PipeWire
- **Build:** release package `157eca1d` x86_64 (0.4.0)
- **Audio:** two copies of `pw-cat` as two apps, `toneapp-a` (440 Hz) and `toneapp-b` (1500 Hz), playing into a temporary silent output; microphone off. Levels read from `system.wav`, one 0.2 s window per second.

| Case | 440 Hz (app A) | 1500 Hz (app B) | Result |
| --- | --- | --- | --- |
| `devices` lists the apps | | | PASS: both, marked playing |
| `--system-audio` (all sounds), 5 s | -14.7 dBFS | -14.7 dBFS | PASS (control) |
| `--system-audio-app toneapp-a`, 5 s | -14.7 dBFS | -90.3 dBFS (nothing) | PASS |
| App A quit at 5 s and started again about 3 s later | -14.7 dBFS before and after, silent between | nothing | PASS: the new stream was followed, file 14.04 s, warnings `audio_device_lost` then `audio_device_changed` |
| An app that is not playing | | | PASS: `not_found`, "start it, or record All sounds" |

Seen: with the confirmation turned off for `start_recording`, the CLI still prints "Waiting for confirmation in the CaptureMann window".

PARTIAL: synthetic apps, no real call app or browser, no Record sheet on screen. macOS and Windows not run. Test files were deleted.
