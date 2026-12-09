# AUD-2 report: recording one app's audio on Windows, and an invalid live transcript run

- **Date:** 2026-12-09
- **Who:** Claude (scripted: `cm-daemon.exe` and `capturemann.exe` of the installed package, run in the signed-in session; private library, config folder and pipe name; no window)
- **Machine:** ThinkPad T490, Windows 11 Pro build 26300, Microphone Array (Realtek), Speakers (Realtek)
- **Build:** the installed 0.4.0 CI package of `bf72adfb`; the follow-restart test is a cross-built `cm-audio` test program from the tree after this change

## One app's audio (AUD-2)

Two copies of PowerShell (`toneapp-a.exe` 440 Hz, `toneapp-b.exe` 1500 Hz) played tones through the default output; microphone off.

| Case | Result |
| --- | --- |
| `devices` lists the apps | PASS: both, marked playing, `backend: wasapi_loopback`, `app_filter: true` |
| All sounds, 5 s | PASS: both tones (-3 and -12 dBFS) |
| `--system-audio-app toneapp-a.exe`, 5 s | PASS: A at about -0.1 dBFS, B at -111 dBFS (absent) |
| An app that is not running | PASS: `not_found`, "is not playing sound or not running now. Start it (and its sound), or record All sounds" |
| App A ended at 5 s and started again about 3 s later (installed package) | **FAIL**: silent from the restart to the end of the 14 s file, and no warning (Linux follows the new stream and warns) |
| The same, with the change of this day (`windows_one_app_is_followed_when_it_restarts`, 18 s) | PASS: levels per second 0.69, 0.70, 0.70, 0.69, then 0.00 for the 3 s the program was closed, then 0.49 and 0.70 to the end. Before the change, the same test program on the same laptop: 0.00 from the restart to the end |

The change (in `crates/cm-audio/src/sys/win_process_loopback.rs`): the capture thread watches the target process and tells the recorder when it ends; the recorder looks the program up again, as it does for a lost device. It is not in the installed package: the final build has it.

## Live transcript on Windows: no valid result yet

A run with speech played through the laptop's speakers into its microphone is not a valid test: the microphone array recorded only room noise (about -43 dBFS rms at the first level, -63 dBFS at the second), as if the driver removes the speakers' sound. The app wrote made-up lines over that noise (Chinese, Korean and English words), and the normal transcript after Stop did the same (Thai and Russian words), the known weakness over noise. CPU while reading: about 1.0 to 1.2 cores of 8. Needs a real voice at the microphone; not run.

## Not run

The meeting notice on Windows, a recording with the app window, the `cm-regress` run on the final files, the live transcript with a real voice.

PARTIAL: one machine, synthetic apps. The speaker and microphone volumes were raised for one run and restored (40 % and 75 %); test files are deleted.
