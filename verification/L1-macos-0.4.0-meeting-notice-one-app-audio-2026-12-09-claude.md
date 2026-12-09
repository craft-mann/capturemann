# VOC-5 and AUD-2 report: meeting notice and one app's audio on macOS

- **Date:** 2026-12-09
- **Who:** Claude, with the maintainer joining a real Google Meet call in Chrome (alone in the call, no other person) and reporting what appeared on screen
- **Machine:** MacBook Pro, Apple M4 Pro, macOS 26.6.2
- **Build:** development bundle `CaptureMann-dev.app`, version 0.4.0, built from `a2ffc3b0` (later commits changed tests, the Vietnamese catalogue and documents only), started with a private library and settings folder
- **Not recorded or kept:** no call content; the test recordings, the private library and the temporary socket folder were deleted after their levels were read

## Meeting notice (VOC-5)

| Step | Result |
| --- | --- |
| Join a Meet call with **Meetings** on | PASS: one popup at the bottom right, "microphone in use" with a Record option (the maintainer read it; the app log names Chrome). The system speech service (`com.apple.CoreSpeech`) also held the microphone and gave no notice (AC3) |
| Mute and unmute in the call | PASS: no second popup (AC5) |
| Stop the call and join again at once | PASS: no popup while Chrome still held the microphone (it was listed as a microphone user for minutes after leaving, the Meet tab kept it) |
| Close the tab, wait over 60 s, join | PASS: the popup came back (AC5) |
| **Never ask for Chrome**, close the tab, wait 60 s, join | PASS: no popup, and none after the app was restarted (AC6) |
| Remove Chrome in Settings, join | PASS: the popup came back (AC6) |
| **Record** on the popup | PASS: the audio sheet opened; the recording made from it has `system_audio_app: com.google.Chrome` and nothing recorded before Start (AC7) |
| Browser named as the browser | PASS: "Chrome", the service is not named (AC2, AC8) |
| Not run | a voice memo app (AC3 beyond the speech service), a recording running before a call (AC4), the network monitor (step 11), Zoom, Teams, Slack, Webex, Safari and other browsers, macOS 13, the exact text and buttons of the popup were not read out |

## One app's audio (AUD-2)

| Case | Result |
| --- | --- |
| All sounds, only a 2.5 kHz tone from `afplay` | PASS: the tone is in the system track at about -24 dBFS |
| Chrome only, Chrome playing a 1 kHz tone (its media player) and `afplay` a 2.5 kHz tone | PASS: Chrome's tone at about -21 dBFS, the other program's tone at -133 dBFS (absent) |
| Chrome only, with the maintainer's own video said to be playing | silent system track in two recordings (8 s and 21 s). The microphone track showed only room noise (about -46 dBFS) while the video should have been playing through the speakers, so the video was probably not audible in Chrome at the time; not explained. The controlled Chrome tone above does work. The maintainer chose not to repeat it (Dec 9: too noisy), so it stays open |

## Verdict

PARTIAL: one machine, one call app (Google Meet in Chrome, alone in the call), no second person speaking, one open question above (not repeated). Windows and Linux notice runs not done.
