# VOC-5: notice when a meeting starts (0.4.0 N3, Preview)

Needs a real call (consent: maintainer, Dec 5, 2026). Keep recordings short and delete them; put no meeting names, people or sound in the report. Run on macOS 14 or later, Windows and Linux (PipeWire). Store the result in `verification/`.

Setup: the app running, **Settings → Capture & recording → Meetings** (switch off at first). `cargo run -p cm-audio --example mic_users` prints who uses the microphone (names only, no sound) and helps when a notice is missing.

| # | Step | Pass when | AC |
| --- | --- | --- | --- |
| 1 | Switch off, join a test call | no notice | AC1 |
| 2 | Switch on, leave, wait 60 s, join in Zoom, Teams, Slack, Webex (those installed) | one notice each, naming the app | AC2, AC8 |
| 3 | Join a call in each browser installed | "Microphone in use in <browser>", no service named | AC2, AC8 |
| 4 | Use a voice memo or dictation app | no notice | AC3 |
| 5 | Mute and unmute in the call for a few seconds | no second notice | AC5 |
| 6 | Record audio in CaptureMann, then join a call, then stop | no notice during or after | AC4 |
| 7 | **Record** on the notice | the audio sheet opens, system audio set to that app, nothing recording, consent line as usual | AC7 |
| 8 | Start, speak and let the others speak, stop | the system track has the call's sound only | AUD-2 |
| 9 | **Never ask for <app>**, restart the app, call again; then Remove in Settings and call again | silent, then asked again | AC6 |
| 10 | macOS 13 (if a machine is found) | switch unavailable, "Needs macOS 14 or later." | AC9 |
| 11 | Network monitor while the switch is on | no connection made by it | VOC-5 |

Also note: which program names `mic_users` printed for each call app (a name missing from `cm-audio/src/meeting.rs` is a defect), and the first macOS version where the list exists.
