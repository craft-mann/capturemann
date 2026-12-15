# F2 report: one app's sound on macOS (silent recording, restarted app, notice)

- **Date:** 2026-12-15
- **Who:** Claude (no person in the loop; recordings were system audio only, the microphone was off, no call, no screen)
- **Machine:** MacBook Pro, Apple M4 Pro, macOS 26.6.2
- **Build:** `cm-daemon` and `capturemann` release builds of the working tree on top of `f0eeb2a5` (before the fix: the 0.4.0 build of Dec 14, same code as the released files)
- **Method:** a private daemon (own library, settings folder and socket), the program under test a second Chrome (own profile folder, started with autoplay allowed) playing a 60 s MP4 with a 1 kHz tone; the maintainer's own Chrome was running and silent. Levels read with `ffmpeg volumedetect` on `system.wav`. Everything was deleted afterwards.
- **Not recorded or kept:** no call content, no screen, no microphone; the test recordings, the private library, the Chrome profile and the socket folder were deleted.

## The silent recording of Dec 9 (not reproduced)

| Case (0.4.0 build) | Result |
| --- | --- |
| Chrome playing before the recording starts, normal window | mean -21.1 dB (heard) |
| the same, Chrome in kiosk (full screen) | -21.1 dB (heard) |
| the same, Chrome started minimised | -21.1 dB (heard) |
| the same, Chrome window placed off screen | -21.1 dB (heard) |

The Dec 9 silence is not reproduced with a video that plays before the recording starts. Its microphone track showed only room noise, so the video was probably not audible in Chrome then; still unexplained, not shown to be a defect.

## What was found instead (defect, fixed)

| Case | 0.4.0 build | With the fix |
| --- | --- | --- |
| Recording of Chrome only starts while Chrome is silent; a second Chrome process starts playing 6 s later | **silent for the whole recording** (max -91 dB), no notice | followed within 2 s, sound recorded (max -17.8 dB); log: `followed com.google.Chrome to a new process` |
| Chrome silent for 4 s from the start of a one-app recording | no notice (the silence watch was microphone only) | notice `app_silent` ("The chosen app has played no sound yet ..."), once |
| The app starts playing after that notice | the notice would have stayed | `recording.warning_cleared` with `app_silent` (status shows no warning) |
| Chrome playing before and during | no notice | no notice |
| All sounds, nothing playing | no notice | no notice (the watch is off for all sounds) |

Cause: a ScreenCaptureKit filter names the processes of the app found at the start; a process that starts later (an app that quit and started again, or a second instance) is not in it. This is the macOS twin of the Windows restart fix of 0.4.0. Fix: while a one-app recording runs, the app is looked up every 2 s and the stream's filter is updated when its processes changed (`cm-audio/src/sys/mac_sck.rs`).

Unit tests (scripted source): the chosen app silent from the start raises one `DigitalSilence`, sound ends it once, a pause after sound is not reported (`f2_a_chosen_app_that_plays_nothing_is_reported_once`); the daemon maps the system track's events to `app_silent` and keeps `mic_silent` for the microphone.

## Verdict

PARTIAL: one machine, Chrome only (a second instance of the same app), a tone video; not run: Safari, Zoom, Teams, an app that quits and starts again as a single instance, Windows and Linux for the notice (the restart follow exists there). The Dec 9 case itself stays unexplained.
