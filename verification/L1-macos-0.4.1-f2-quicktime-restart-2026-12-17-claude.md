# F2 follow-up: one app's sound on macOS with an app other than Chrome (QuickTime Player, quit and started again)

- **Date:** 2026-12-17
- **Who:** Claude (no person in the loop; system audio only, microphone off, no screen; a 440 Hz tone at low volume played on the maintainer's Mac for about 15 s)
- **Machine:** MacBook Pro, Apple M4 Pro, macOS 26.6.2
- **Build:** `cm-daemon` and `capturemann` release builds of Dec 15, 13:39 and 13:35 (the F2 fix, `mac_sck.rs` unchanged since)
- **Method:** a private daemon (own library, settings folder and socket). QuickTime Player (one instance per user, not a browser) played a 90 s AAC tone; the recording of only that app (`--system-audio-app com.apple.QuickTimePlayerX`) was started while it played, QuickTime was quit 5 s later, started again 3 s after that and played again. Level per 2 s read with `ffmpeg volumedetect` on `system.wav`. Everything was deleted afterwards.

| Seconds | 0-6 | 6-10 | 10-16 |
| --- | --- | --- | --- |
| What happened | playing | quit, then started again | playing again |
| max level | -34.3 dB | -91 dB (nothing playing) | -34.3 dB |

Log: `system audio: followed com.apple.QuickTimePlayerX to a new process`. Sound was recorded again about 2 s after the restart. A first attempt where QuickTime opened the file but did not play recorded silence all the way (-91 dB), as it should (nothing was playing).

## Verdict

PARTIAL: one machine, one app, a tone. The follow-after-restart works for a single-instance app other than Chrome. Not run: Safari, Zoom, Teams; the `app_silent` notice with this app was not read from the status (the first attempt played nothing, the daemon log does not record warnings).
