# VOC-5 report: the meeting notice on Windows (0.4.0 N3, Preview)

- **Date:** 2026-12-14
- **Who:** Claude (scripted, in the signed-in session; private library, config folder and pipe name; the installed app started by hand)
- **Machine:** ThinkPad T490, Windows 11, built-in Realtek microphone
- **Build:** the installed GitHub "Windows package" of `e987558d` (run 49199946911), smoke tier 12 passed, 0 failed (`L1-windows-0.4.0-regression-smoke-install-e987558d-2026-12-14-claude.md`)

## Method

No real call app is installed on this laptop. A small test program (`cm-audio` example `mic_hold`: opens the microphone for N seconds, stores no sound) was copied under three program names: `zoom.exe`, `chrome.exe` and `toolapp.exe`. Each held the real microphone for 12 to 45 s. This is **not** a real call: it tests who is listed as a microphone user and what the app does with it; it does not test the real Zoom or Chrome programs, their helper processes or call audio.

## Results

| Case (VOC-5) | Result |
| --- | --- |
| `mic_users` lists the program and names it (AC8) | PASS: `zoom.exe` -> Zoom, `chrome.exe` -> Chrome (browser), `toolapp.exe` -> none; Windows capture sessions, no permission prompt |
| Switch off (the default, AC1): `zoom.exe` for 20 s | PASS: no notice (0 log lines) |
| Switch on, `zoom.exe` (AC2) | PASS: `meeting notice: Zoom uses the microphone`, toast window opened (log) and found by a window list as a visible top-level window of the app at the lower right of the screen |
| `zoom.exe` again within 60 s of the last use (AC5) | PASS: no second notice |
| `zoom.exe` again after more than 60 s | PASS: a new notice (the second one queued behind the first, which was not answered) |
| `chrome.exe` (browser, AC2) | PASS: notice for Chrome (the wording "Microphone in use in" is a unit test; not read on screen) |
| `toolapp.exe`, a program that is not a call app (AC3) | PASS: no notice |
| Network traffic of the switch (AC11) | not run |

## What this run could not show

- The toast window is excluded from screen capture by design (display affinity 17), so a screenshot cannot show it; the text of the notice and the three buttons were **not seen** on this laptop. They were seen on the Mac with a real Meet call (`L1-macos-0.4.0-meeting-notice-one-app-audio-2026-12-09-claude.md`).
- Record, Not now and Never ask were not pressed (no injected mouse input without a question first), so AC6, AC7 and the system track of a Windows call (step 8) were not run here; they share the code that passed on the Mac.
- Zoom, Teams, Slack, Webex, Edge and Firefox on Windows, a voice-memo app, a recording started before a call (AC4), the real helper processes of Teams and Chrome (only a unit test).

PARTIAL: one machine, a stand-in program instead of real call apps. Test programs and data on the laptop are deleted (the programs stay in `C:\lab\n3`).
