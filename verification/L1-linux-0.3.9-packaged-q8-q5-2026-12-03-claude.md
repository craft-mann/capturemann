# 0.3.9 on the packaged Linux x86_64 build: Q-8 (ONNX Runtime abort), Q-5 (ffmetadata, chapters), Q-9 (backslash label)

- **Date:** 2026-12-03
- **Who:** Claude (agent run for the maintainer)
- **Machine:** ThinkPad T490 (Intel i7-8665U, UHD 620), Ubuntu 24.04, kernel 7.0.0-44, GCC 13.3, X11 session logged in. Daemon runs headless with a private library, config dir and socket under `~/lab/p39/run` (removed afterwards); the maintainer's libraries and apps were not touched. No microphone, camera or screen use; no personal recordings.
- **Build:** `6946cddc` (local commits, shipped to the lab by `git bundle`), built with `packaging/linux/release-build.sh --src ~/wt/main39 --commit 6946cddc --jobs 3` (nice 19; steps sherpa, ffmpeg, llama, tarball, deb, both `check-package.sh` runs, checksums; started 14:44:56, done 15:06:07, warm cargo target but LGPL FFmpeg 9.0.2 and llama.cpp built from source). Files: `capturemann-0.3.9-linux-x86_64.tar.gz` sha256 `62f936a2546d63b156f594311e102087b39e95b3f7861ec70bc6f21a687383ef`, `capturemann_0.3.9_amd64.deb` sha256 `c8d494a156d713e548225d2a932b0e0c52f2379f8644a2f7efa2dfe3fb3aefa7`. These are **candidate** files from a local, unpushed commit, not the release files; they are left unsigned in `~/wt/release-out/6946cddc-x86_64` (the unstripped `debug/` folder was deleted).
- **FFmpeg:** the package's own `lib/capturemann/ffmpeg` 9.0.2 (LGPL build of `packaging/ffmpeg/build-linux.sh`). Evidence that the daemon used it and not the system 6.1.1: the exported M4A carries `encoder=Lavf63.1.102` (FFmpeg 9.0; Ubuntu's 6.1.1 writes Lavf60); the package's own `ffprobe` read the chapters.
- **Fixture:** the public AMI IS1009b clip, first 150 s (`ami150.wav`) imported as an audio capture, first 40 s (`ami40.wav`) for the transcript. The steps ran from a small shell script (import, `record marker --capture --at --label`, the exports, `ai speakers`, `ai transcribe`) kept in the Mac scratchpad, not in the repo.

## Steps

| Step | Result | Notes |
| --- | --- | --- |
| 1. `release-build.sh` all steps incl. `check-package.sh` on tarball and `.deb` | PASS | both `PASS:` lines; `ldd` of capturemann, cm-mcp, cm-daemon, cm-desktop, cm-overlay, ffmpeg, ffprobe, llama-server all resolve; VA-API note: one H.264 frame encoded with `h264_vaapi`; `sha256sum -c` OK |
| 2. Packaged `ffmpeg -hide_banner -demuxers` lists `ffmetadata` | PASS | ` D   ffmetadata      FFmpeg metadata in text` (also `mov,mp4`, `wav`, `mp3` present); the build script's own self-check (`REQUIRED_DEMUXERS`) passed inside step `ffmpeg` (Q-5 for Linux x86_64: closed) |
| 3. Daemon from the package (`lib/capturemann/cm-daemon`, no `CM_*` model variables: the speaker models and `dpdfnet2.onnx` are found through `lib/Resources/Models/speaker`), import of the clip | PASS | one audio capture |
| 4. 3 markers (10 s `Intro`, 60 s `Mid "q" & ; = # x`, 100 s `Say "hi" & ; = # \` (ends in a backslash)), plain M4A export `export <id> --audio --loudness off --wait` | PASS | 150.0 s, 2,381,473 bytes, 1.5 s; ffprobe chapters: 0-10 `clip150` (first chapter named after the recording), 10-60 `Intro`, 60-100 `Mid "q" & ; = # x`, 100-150 `Say "hi" & ; = # ` (the trailing backslash is dropped, nothing lost or merged): the Q-9 fix holds in the package, and the chapters (Q-5) are written |
| 5. `export <id> --audio --clear-voice --loudness off --wait` | PASS | finished, exit 0, 150.0 s, 2,327,905 bytes, 29.0 s; daemon alive afterwards (this aborted with `free(): invalid pointer` on the unfixed build, Q-8) |
| 6. `ai speakers <id> --wait` | PASS | 4 speakers found (model `sherpa-onnx-2.0.1+pyannote-segmentation-3.0+campplus-zh-en-advanced`), 20.5 s, daemon alive afterwards |
| 7. `ai transcribe <40 s clip> --model small --wait` | PASS | 88 words, language en, 27.0 s, daemon alive (the whisper code runs in the build with the new `-D_GLIBCXX_USE_CXX11_ABI=0` flag; a regex path inside whisper was not forced) |
| 8. Symbols of the packaged `cm-daemon` | PASS | one weak copy each of `std::__detail::_Scanner<char>::_Scanner` and `_Compiler<std::regex_traits<char>>::_Compiler` (old ABI), no `std::__cxx11::regex_traits` symbol at all: every `std::regex` in the binary now has one layout, which is the condition the Q-8 report gave |
| 9. `cm-regress --tier standard` on the package (`scripts/testlab/regress.sh linux --tier standard --package-dir <extracted package> --commit 6946cddc --label packaged-q8`) | PASS | **52 passed, 0 failed, 12 skipped of 64** (skips: `shot.*`, `redact.window_text`, `desktop.settings_applied`, `linux.hotkey_overlay` need `--allow screen`; five `desktop.*` cases not implemented for Linux; `regress.ffmpeg_missing_wording` because the machine has an FFmpeg in a standard folder). Report: `verification/L1-linux-0.3.9-regression-standard-x11-packaged-q8-2026-12-03-claude.md` (+ `.json`). The `.deb`/tarball install cases (tier full) were not run |

## Acceptance criteria

None cited (QA findings Q-5, Q-8, Q-9 of the 0.3.9 board).

## Problems found

- None in this run. Caveats: the x86_64 files are a candidate build of a local commit; the exported file names repeat (`<title> - audio.m4a`), so the Clear voice export overwrote the plain export of the same clip in the capture's `exports/` folder (not new, noted only); the cleaned audio was not listened to; Wayland, the desktop app, `cm-mcp` and the `.deb` install on a clean machine were not run.

## Verdict

PARTIAL: Q-8 (Clear voice, Find speakers, whisper in one daemon), Q-5 (ffmetadata demuxer in the Linux x86_64 FFmpeg, chapters written) and Q-9 (backslash label) are shown fixed on the packaged x86_64 candidate; the aarch64 side is in `L1-linux-aarch64-0.3.9-q8-flag-2026-12-03-claude.md`.
