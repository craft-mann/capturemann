# Release 0.4.0: status board (Dec 5, 2026)

Plan: `release-0.4.0-plan.md` (scope confirmed Dec 5). QA: `release-0.4.0-qa-plan.md`. Updated as work lands; "done" means committed with tests or a stored report, not "verified" unless a report in `verification/` says so.

| Item | Part | State | Where |
| --- | --- | --- | --- |
| CI: Windows flake in `cg_a_stalled_text_reader_does_not_stop_the_steps` | Others | Fixed Dec 5: the wait for 12 steps was 2 s; a loaded runner had 8; now a 20 s bound | `8e027b46` |
| CI: macOS `cm-media` export tests hung | Others | Open. Run 47718016316 on `c098cb49` (Dec 7): three `aud4_*` tests in `quick_export.rs` and their FFmpeg processes ran until the 90 min job limit; the export code was unchanged from the green run on `8166ceda`; the rerun of the job passed. Cause not established. The same file records an earlier stall with an idle encoder; the GPU readback in `cm-render/src/compose/gpu.rs` waits with no time limit (a candidate, not shown to be it) | |
| E1 Clear voice keeps a plain export | Changed | Built with tests (VOC-2.AC30): the cleaned file is `<title> - audio-clear.<ext>` and its manifest entry has its own preset (`audio-<tracks>-clear`); FFmpeg test keeps both files | |
| E2 Chapters dropped are said | Changed | Built with tests (VOC-2.AC31): `chapters`, `chapters_dropped` and `note` in the answer, the CLI prints the note, the app's toast is a warning; FFmpeg test with a wrapper that hides `ffmetadata`; vi draft in `release-0.4.0-vi-review.md` | |
| E3 Linux upgrade and the running daemon | Changed | Built with tests (AGT-1.AC7): a headless `cm-daemon` leaves by itself within ~30 s once idle when its program file was replaced or removed (`cm-daemon/src/replaced.rs`); the `.deb` scripts and `install.sh` name a still-running old program and never stop it (it may be recording). Not yet run on the ThinkPad (`.deb` upgrade over 0.3.9 with a running daemon: QA pass 6) | |
| E4 Avatar tooltip | Changed | Not started | |
| E5 Windows packaging status lines | Changed | Done: the "not run on Windows yet" lines in `packaging/ffmpeg/build-windows.sh` (the file the plan meant; not `packaging/windows/`), its README, `packaging/sherpa/{README.md,fetch-windows.ps1}`, `packaging/windows/{installer.nsi,build-windows.ps1,README.md}` now say what runs where | |
| E6 Audio-gate speed margins on a quiet machine | Changed | Not started (needs a free machine) | |
| E7 Music beds: Silero with word confidence | Changed | Not started | |
| E8 Echo from speakers (not-worse rule) | Changed | Not started | |
| F1 Windows `rec.screen_cursor` after boot | Fixed | Not started (needs the ThinkPad in Windows) | |
| N1 Live transcript (VOC-3, Preview) | New | Not started | |
| N2 One app's audio | New | Built with tests on fakes (AUD-2.AC4 to AC8): `cm-audio/src/app_audio.rs` (app list, scope), macOS ScreenCaptureKit app filter, Windows process loopback include mode on the program's top process (cross-checked with `cargo xwin check`), Linux PipeWire output stream of the app (followed when it changes); `start_recording { system_audio: { app } }`, `--system-audio-app`, `list_devices` `system_audio.apps`; the audio Record sheet's All sounds / app picker; the dialog names the app; vi drafts rows 2 to 7. Linux: clippy clean and `linux_recording` 9/9 on the ThinkPad (Ubuntu 24.04, without the speaker engine). The macOS app list was read on this Mac (12 apps, no recording). Not yet run: a real one-app recording on any system (QA pass 2); the screen Record sheet still offers All sounds only (agents and CLI can pick an app there) | |
| N3 Meeting notice (Preview) | New | Built with tests on scripted lists (VOC-5.AC1 to AC9): `cm-audio/src/meeting.rs` (known apps, one question per call), Core Audio process list, Windows capture sessions (cross-checked with `cargo xwin check`), PipeWire input streams; notice in the toast stack with Record (opens the audio sheet on that app), Not now, Never ask; Settings → Capture & recording → Meetings, off by default, Preview; `meetings.*` is app-only; vi drafts rows 8 to 22. On this Mac (macOS 26) the process list reads with no permission prompt; no call was made, the notice was not seen on screen. On the ThinkPad (Ubuntu 24.04): clippy and `cm-audio` tests clean; with live PipeWire streams a microphone capture is listed and a speaker-monitor capture is not. Not yet run: `tests/manual/VOC-5.md` with real calls (QA pass 3), a Windows run, the lowest macOS version with the list | |
| N4 Remembered voices (Preview) | New | Not started | |
| N5 Ask your recordings | New | Not started | |
| N6 Vietnamese meeting model | New | **Moved out of 0.4.0** (maintainer, Dec 5) | |
| N7 GPU transcription spike | New | Not started | |
