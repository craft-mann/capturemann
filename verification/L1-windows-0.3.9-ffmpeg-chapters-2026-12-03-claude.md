# 0.3.9 Windows FFmpeg: the `ffmetadata` demuxer and M4A chapters (finding Q-5)

- **Date:** 2026-12-03
- **Who:** Claude (agent run for the maintainer)
- **Machine:** ThinkPad T490 (Intel i7-8665U, UHD 620), Windows 11 (build 26200), booted from Ubuntu with `scripts/testlab/lab.sh switch windows`, driven over ssh (no desktop session needed). Defender real-time scanning slowed everything (MSYS2 package install about 25 minutes). Returned to Ubuntu at the end (`lab.sh switch ubuntu`, "linux is up"); `C:\wt\ffm39` deleted.
- **Build:** `6946cddc` (local commits, `git bundle` to `C:\wt\ffm39\src`). The FFmpeg was built with **`packaging/ffmpeg/build-windows.sh` as in the repo at that commit** (copied unchanged to `C:\wt\ffm39\repo\packaging\ffmpeg`), in a **private MSYS2** (the official `msys2-base-x86_64-latest.sfx.exe`, 42.8 MB, extracted to `C:\wt\ffm39\msys64`; the laptop had none) with the packages the script names (`make diffutils perl curl xz tar mingw-w64-x86_64-gcc pkgconf nasm zlib`, gcc 16.2.0 Rev7). MSYS2's `curl` hung on the xiph.org download of libopus; the tarball was fetched with PowerShell instead into the script's `.downloads` cache (the script's SHA-256 check then passed: `6ffcb593...`) and the script run again; FFmpeg 9.0.2 and libvpx 1.17.0 checked by the script as well. Build time of the script on the second run: 12 min 40 s.
- **FFmpeg:** `ffmpeg version 9.0.2`, `built with gcc 16.2.0 (Rev7, Built by MSYS2 project)`, LGPL (`-buildconf` has no `enable-gpl`); `ffmpeg.exe` sha256 `15E8311D3ED5D0D6150B4A202FBFAF5F79D789A809A2F06C5F574BD02387C7B8` (a lab build, **not** the file that the GitHub "Windows package" workflow will ship).
- **Fixture:** the public AMI IS1009b clip, first 150 s (`ami150.wav`), no personal recordings.

## Steps

| Step | Result | Notes |
| --- | --- | --- |
| 1. Read `packaging/ffmpeg/build-windows.sh` and `.github/workflows/windows-package.yml` | PASS | the script has `ffmetadata` in `DEMUXERS` (`--enable-demuxer=...,mp3,ffmetadata`, `check_components demuxer` rejects unknown names) and `ffmetadata` in `REQUIRED_DEMUXERS`, so the script's own self-check stops the build when the finished `ffmpeg.exe` does not list it. The workflow runs this script (`& $bash -lc 'packaging/ffmpeg/build-windows.sh'`, `if ($LASTEXITCODE -ne 0) { throw ... }`) and bundles `packaging\ffmpeg\out-windows-x64`. The cache key is `ffmpeg-windows-${{ hashFiles('packaging/ffmpeg/build-windows.sh') }}`; the script changed in `8e52b1bd` (the commit that added `ffmetadata`), so a run on this code cannot hit an older cache entry: the Windows files of the next release will be rebuilt with the demuxer. Not run: the workflow itself (needs the push) |
| 2. Run the script in MSYS2 MINGW64 | PASS | script ended "built ...out-windows-x64", self-check lines printed `LGPL configuration, required components present, Windows DLLs only, x86_64` |
| 3. `ffmpeg.exe -hide_banner -demuxers` | PASS | lists ` D   ffmetadata      FFmpeg metadata in text` (and `mov,mp4,m4a,3gp,3g2,mj2`, `mp3`, `wav`); BUILD-INFO configure line has `--enable-demuxer=mov,matroska,wav,image2,rawvideo,gif,pcm_f32le,pcm_s16le,mp3,ffmetadata` |
| 4. The product's M4A arguments by hand on the clip: `ffmpeg -i ami150.wav -f ffmetadata -i chap.txt -map 0:a -map_metadata:g -1 -map_chapters 1 -metadata title=clip150 -c:a aac -b:a 64k -ar 48000 -ac 1 -movflags +faststart -f mp4 out.m4a`, with the chapter text as `chapters_ffmetadata` writes it (four chapters, escaped `; = #`, last title `Say "hi" & \; \= \# ` with the trailing backslash already dropped by the Q-9 fix) | PASS | exit 0; `ffprobe.exe` of the file: chapters 0-10 `clip150`, 10-60 `Intro`, 60-100 `Mid "q" & ; = # x`, 100-150 `Say "hi" & ; = # `; duration 150.0 s. (A bare `.m4a` file name with no `-f mp4` is refused by this build: `Unable to choose an output format`; the product always passes `-f mp4`) |
| 5. Product code against this FFmpeg: `CM_FFMPEG=<built ffmpeg.exe> cargo test -p cm-media --test audio_export --locked -- --nocapture --test-threads=1` on `6946cddc` (debug build on the laptop) | PASS | 8 passed, 0 failed, none SKIPPED (31 s), including `m4a_gets_the_markers_as_chapters` (chapter times and titles through `export_audio`, the temporary chapters file removed, no chapters without markers or in WAV), `voc2_ac2_m4a_mix_after_a_cut` and `quiet_speech_with_peaks_reaches_the_target` (Q-4 path) |

## Acceptance criteria

None cited (QA finding Q-5 of the 0.3.9 board; the M4A chapters feature is 5.2 / AC22).

## Problems found

- None in the build or the chapters. Notes for the maintainer: (1) the header of `build-windows.sh` still says "NOT RUN ON WINDOWS YET"; (2) the workflow does not print the demuxer list itself, only the script's self-check guarantees it (an extra `ffmpeg.exe -demuxers` line in the "Show the FFmpeg build record" step would put it in the CI log); (3) MSYS2 `curl` can hang on `downloads.xiph.org` from this laptop (not seen on the GitHub runner as far as known).
- Not run: the `cm-daemon.exe` / `capturemann.exe` of Windows end to end (an M4A export through the Windows daemon with markers), Clear voice or Find speakers on Windows, the GitHub "Windows package" workflow, the installed package.

## Verdict

PARTIAL: `build-windows.sh` at `6946cddc` builds an LGPL FFmpeg 9.0.2 on Windows that has the `ffmetadata` demuxer, and with that FFmpeg the product's M4A export code writes the chapters (shown by the real-FFmpeg integration test and by the same arguments on the AMI clip). The shipped file will come from the workflow after the push; the Windows daemon was not exercised end to end.
