# GitHub release text for 0.4.0 (complete, Dec 14, 2026)

Written from `specs/plans/release-0.4.0-plan.md` and the board `release-0.4.0-status.md`. Never write "passed" or "verified" without a stored report (CLAUDE.md wording rule). Steps: as `release-day-0.3.9.md`.

Complete on Dec 14, 2026: nothing is left to fill. Read it once more before publishing.

- **Tag:** `v0.4.0` on the docs commit above the code commit. **Title:** `CaptureMann 0.4.0: meetings: live transcript, one app's audio and a notice when a call starts`.
- **Files:** as 0.3.9 (25 assets, `scripts/check-release-assets.sh 0.4.0 <folder>`).
- **Open before publishing:** the pending items below; the numbers of the final files.

---

## Release body

# CaptureMann 0.4.0: meetings: live transcript, one app's audio and a notice when a call starts

0.4.0 is about what happens during and around a call: you can read what is being said while you record, record the sound of one app instead of everything your computer plays, and be asked whether to record when a call starts. Files for **Windows 11, macOS 13+ (Apple Silicon and Intel) and Linux** (Ubuntu 24.04 and newer, x86_64 and aarch64). Every new feature is off by default.

## New

- **Live transcript (Preview).** While you record audio, turn on **Live** in the recording bar to see the last lines as they are understood, on your computer, with a small speech model (`base`, or `small` when `base` is not installed). Click a line to add a marker at that moment (Undo is on the line). After Stop, the normal transcript with the model you chose replaces the live text. It reads your **microphone only**: other people on a headset call are not in it. It is off until you turn on **Live transcript** in Settings → AI models (or in the audio Record sheet). On a laptop on battery the panel says so and offers **Wait until Stop**. The panel never slows the recording: when the computer is behind, phrases are left out and counted. Agents: `get_live_transcript` and `capturemann ai transcript <id> --live [--since <s>]` (**95 MCP tools**).
- **Record one app's sound.** In the Record sheet (audio and screen), System audio is **All sounds** or one app from the list of apps that play sound now. Windows uses process loopback (Windows 10 build 19041 or later), macOS the ScreenCaptureKit app filter, Linux the app's PipeWire stream (it follows the app when its stream restarts). CLI: `--system-audio-app <app>`; MCP: `start_recording { system_audio: { app } }`; `list_devices` lists the apps.
- **A notice when a call starts (Preview).** When a call app starts using your microphone, a quiet notice asks "Meeting detected in Zoom. Record audio?" with **Record** (opens the audio sheet on that app), **Not now** and **Never ask** for that app. It never records by itself. Off until you turn on **Meetings** in Settings → Capture & recording; no telemetry and no network.
- **Linux audio recordings use the floating bar** on X11 and Wayland, as on macOS and Windows.

![The audio Record sheet on Ubuntu: What are you recording (In the room, Online meeting, Lecture or talk, Product demo, Voice note), Microphone with a level meter, System audio set to All sounds, Show the live transcript with a Preview tag, and How many people](https://raw.githubusercontent.com/craft-mann/capturemann/main/docs/images/linux/linux-audio-record-sheet-0.4.0.webp)

![The recording bar with the live transcript panel above it: Live, Preview, Microphone only, three lines with their times, and the note that the transcript made after you stop replaces the draft](https://raw.githubusercontent.com/craft-mann/capturemann/main/docs/images/linux/linux-live-transcript-0.4.0.webp)

*Both screenshots are from Ubuntu 24.04 (X11); a computer voice read the sentences.*

## Changed

- **Clear voice keeps your plain export.** An export with Clear voice is saved as `<title> - audio-clear.<ext>` beside the plain one and listed as its own export.
- **Chapters that cannot be written are said.** When the FFmpeg in use cannot write chapters, the Export audio sheet and the CLI/MCP answer say so (`chapters_dropped`, `note`) instead of exporting without them.
- **Linux upgrade and the running background service.** A background `cm-daemon` of the old version now leaves by itself within about 30 s once it is idle; the `.deb` and `install.sh` name a still-running old program and never stop it (it may be recording).
- **Windows packaging notes** say what runs where.
- Vietnamese: the 52 new or changed texts were read by a native reader.

## Fixed

- **The "microphone has delivered only silence" notice now goes away by itself** when sound returns on the microphone; before, it stayed on the recording bar until the recording ended (`recording.warning_cleared` event, `specs/02-agent-interface.md`).
- **One app's sound on Windows follows the app when it quits and starts again** (a program that restarted during the recording was silent from then on, with no warning; found and fixed on the ThinkPad before release).

## Known limits

- **Live transcript is a Preview and it can be slow.** On a ThinkPad T490 (Intel UHD 620, no usable GPU) a line appeared **7 to 8 s** after the pause that ends a phrase with `base` on clean audio, not the 3 s aimed for; `small` took 24 s or more and left phrases out. The work is done by the processor and the delay is mostly the machine; tuning moves to the next version. The same laptop under Windows showed lines **7 to 12 s** after the pause for a person reading into its microphone, and left one of six sentences out. On an Apple M4 Pro they appeared **1 to 4 s** after the pause; one of six sentences was also left out there, and several words were wrong. Report: `L1-linux-0.4.0-live-transcript-2026-12-09-claude.md`.
- **Live transcript and a noisy microphone.** When the room is very loud for the microphone's gain (noise above about -35 dBFS) no pauses are found: lines are cut every 10 s and lines can be invented over silence (8 in one minute on a laptop microphone at high gain; the normal transcript had 2). On a Windows laptop whose microphone was nearly silent (about -65 dBFS) the live panel and the normal transcript also wrote invented lines (the same known weakness over silence); with a real voice at a normal level (room floor about -46 dBFS) none were seen in the runs above.
- **Live transcript reads the microphone only.** Other people on a call are not in it (system audio is a later release). On Wayland the bar opens top-left and the panel opens below it.
- **A browser is one app.** Choosing Chrome or Edge records every tab of it, not only the call; a meeting in a browser is noticed as the browser using the microphone ("Microphone in use in Chrome"), never as "Meet".
- **The meeting notice needs macOS 14 or later** and was seen with a real call on one system only: a Google Meet call in Chrome on an Apple M4 Pro (the notice, the 60 s rule, Never ask also after a restart, Record opening the audio sheet on Chrome). On Windows it was run with stand-in programs named like call apps (detection, one notice per call, the 60 s rule, off by default); the notice's text and buttons were not seen there and Zoom, Teams, Slack, Webex, Firefox and a voice memo app were not run. On Linux the recording of one app needs the app to be playing sound.
- **Music beds** can still leak invented text: the Silero check combined with the recogniser's confidence was measured and removed none of the invented Vietnamese words (the recogniser is surer of them than of real speech), so it is not in this release (`verification/benchmarks/music-beds-confidence-0.4.0-2026-12-07.md`).
- **Echo from speakers.** On a call played through speakers the microphone records the other people again, so a transcript of the microphone has their words twice. Echo removal (WebRTC AEC3) was measured twice on simulated calls and is **not in this release**: it removed 99 % of the repeated words but cost the local speaker's own words in small and large rooms (down to 10 to 14 points), and the settings that kept those words removed too little of the echo (`verification/benchmarks/echo-aec3-round2-0.4.0-2026-12-14.md`). Headphones avoid it.
- **No GPU transcription yet.** Transcription runs on the processor on Windows and Linux (a GPU path is planned for a later release, not measured). A finished transcript within 30 s after Stop is still not met on any system.
- Speaker finding can merge two voices or split one; no "Faster" transcript model (a quantised Turbo is worse on Vietnamese); Clear voice is for listening, not for transcribing; a very quiet recording is lifted by 30 dB at most; due dates in action items are exported only as `YYYY-MM-DD`.
- Quick Capture bar on Wayland opens top-left; Preview features: Quick Capture, Long Shot, Click Guide, Boards, the live transcript and the meeting notice.
- Windows files are not code-signed (SmartScreen will warn). winget has no accepted package yet.
- Not run: Intel Mac hardware (the Intel DMG was not run), NVIDIA or AMD, Windows 10, SmartScreen, a 16 GB Mac for long recordings, Wayland, a second monitor, mixed DPI, a real call on Windows and Linux, Zoom, Teams, Slack and Webex, `kill -9` during live reading, a 1 hour import, whole-app checks by hand on Windows and Linux (no mouse or keyboard input was injected), the live transcript on a quiet real microphone with a person talking for 20 minutes.

## What was checked

Code frozen at `e987558d` (the commits after it change only documents, reports and one test example). The Windows files are the GitHub "Windows package" run 49199946911 on `e987558d` (unsigned); the Linux x86_64 and aarch64 tarballs and `.deb` files are the GitHub "Linux package" run 49207025129 on the same commit (signed with minisign by the maintainer); the macOS DMGs are built, signed, notarized and stapled by the maintainer from the same code. The full gate ran once on that code: `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` (5,797 passed, 0 failed, 67 ignored hardware tests), `cargo deny check` (advisories, bans, licenses, sources ok) and a Trivy scan (no HIGH or CRITICAL finding, no secret); CI and the Security scan were green on `e987558d`.

Reports in `verification/`, all **PARTIAL** and all with 0 failed cases:

| System | Report (`L1-*-0.4.0-*`) | Passed |
| --- | --- | --- |
| Windows 11 x64, installed CI package | `windows-0.4.0-regression-full-final-e987558d`, `...-hardware-final-e987558d` | 65 (full, 15 skipped), 68 (hardware, 20 skipped) |
| Windows, install over 0.3.9 | `windows-0.4.0-install-over-0.3.9` | silent install, settings and library carried over |
| Windows, 20-minute recording with live reading | `windows-0.4.0-soak-live-20min` | complete recording, flat memory, 2 pieces dropped |
| Windows, meeting notice | `windows-0.4.0-meeting-notice` | stand-in programs only |
| macOS arm64, the notarized DMG's own app | `macos-0.4.0-regression-full-dmg-e987558d` | 57 (23 skipped) |
| macOS arm64, development bundle | `macos-0.4.0-regression-full-final-e987558d-screen` | 56 (24 skipped) |
| Linux x86_64 X11, `.deb` installed | `linux-0.4.0-regression-full-x11-final-e987558d`, `...-hardware-x11-final-e987558d` | 64, 66 |
| Linux aarch64, headless VM | `linux-aarch64-0.4.0-final-e987558d-regression-full`, `...-deb` | 44, 1 |
| Live transcript (a real voice on Windows and macOS; synthetic speech on Linux) | `windows-0.4.0-live-transcript`, `macos-0.4.0-live-transcript`, `linux-0.4.0-live-transcript` | Windows 7 to 12 s, M4 Pro 1 to 4 s, ThinkPad Linux 7 to 8 s |
| One app's sound, meeting notice (real Meet call) | `linux-0.4.0-one-app-audio`, `windows-0.4.0-one-app-audio`, `macos-0.4.0-meeting-notice-one-app-audio` | two programs playing, only the chosen one recorded |

Both macOS DMGs were built by the maintainer from the same code, signed with Developer ID, notarized and stapled; `stapler validate` and Gatekeeper accept both, the apps report 0.4.0 and carry the right architecture (arm64 and x86_64). The regression ran on the arm64 DMG's own app; the Intel DMG was checked for signature, notarization, stapling, version and architecture only (no Intel Mac). The first recording after a Windows boot at 30 fps (the earlier 15.4 fps was not reproduced and its cause is not established).

By eye (maintainer, as reported): the UI changes on the macOS development bundle; no item-by-item record. Not covering Windows or Linux screens.

Localisation: the catalogue check is clean on the final tree; 3,823 messages, Vietnamese 100 % (3,823 of 3,823 translated, 0 draft).
