# Q-8 flag on aarch64 (0.3.9): the old-string-ABI flag is not passed, Clear voice and Find speakers run

- **Date:** 2026-12-03
- **Who:** Claude (agent run for the maintainer)
- **Machine:** the aarch64 VM on the maintainer's Mac (QEMU/HVF, 4 vCPU, 8 GB, Ubuntu 24.04 aarch64, GCC 13.3, rustc 1.95.0). Headless, no desktop session, no sensors.
- **Build:** `6946cddc` (local commits, not pushed), cloned from a `git bundle` into `~/wt/main39`; `cargo build --release -vv -p cm-daemon -p cm-cli --target-dir ~/wt/a64-target` (sherpa-onnx v2.0.1 `linux-aarch64` static libraries and the two speaker models plus `dpdfnet2.onnx` fetched by `packaging/sherpa/fetch-linux.sh` and `fetch-models.sh`, both SHA-256 checked by the scripts). Build time 3 min 01 s. This is a dev-style release build, **not** the package from `release-build.sh` (no bundled FFmpeg: the VM's system FFmpeg 6.1.1 was used).
- **FFmpeg:** system `ffmpeg` 6.1.1 (Ubuntu), not the 0.3.9 bundled build.
- **Fixture:** the public AMI IS1009b clip, first 150 s, imported as audio (`ami150.wav`, 4.8 MB). No personal recordings.

## Steps

| Step | Result | Notes |
| --- | --- | --- |
| 1. `-vv` build log of `vendor/whisper-rs-sys`: the build script runs with `CARGO_CFG_TARGET_ARCH=aarch64` | PASS | `grep -o 'CARGO_CFG_TARGET_ARCH=[^ ]*'` over the whole build log gives only `aarch64` |
| 2. `-D_GLIBCXX_USE_CXX11_ABI=0` is not passed | PASS | `grep -c CXX11_ABI` over the full `-vv` log (13,510 lines) is 0; the CMake cache of the whisper build has `CMAKE_CXX_FLAGS:STRING= -ffunction-sections -fdata-sections -fPIC -w` |
| 3. All `std::regex` copies in the binary have the same (new) ABI | PASS | `nm -C cm-daemon`: 229 defined `std::__cxx11::regex_traits` symbols; `_Compiler<std::__cxx11::regex_traits<char> >::_Compiler` and `_Scanner<char>::_Scanner` are present once each (weak); no `_Compiler<std::regex_traits<char> >` (old ABI) symbol. So aarch64 is consistent on the new ABI, as the Q-8 report predicted from the sherpa aarch64 archive |
| 4. Daemon with private library, config dir and socket (`~/wt/t39`), `CM_SPEAKER_MODELS_DIR` and `CM_ENHANCE_MODEL` set to the fetched models | PASS | log: `daemon 0.3.9 started` |
| 5. `export <id> --audio --clear-voice --loudness off --wait` | PASS | 150.0 s M4A, 2,395,115 bytes (plain export of the same clip: 2,435,806 bytes), 13.2 s, exit 0, daemon alive after (run twice, both fine) |
| 6. `ai speakers <id> --wait` | PASS | 4 speakers found, 10.4 s, model `sherpa-onnx-2.0.1+pyannote-segmentation-3.0+campplus-zh-en-advanced`, daemon alive after |
| 7. Plain M4A export with 3 markers (10 s, 60 s, 100 s; the last label is `Say "hi" & ; = # \` and ends in a backslash), ffprobe chapters | PASS | chapters: 0-10 `clip150`, 10-60 `Intro`, 60-100 `Mid "q" & ; = # x`, 100-150 `Say "hi" & ; = # ` (trailing backslash dropped, no chapter lost, duration 150.0): the Q-9 fix works here too. The system FFmpeg has the `ffmetadata` demuxer; the aarch64 package's own FFmpeg was not built or run |

## Acceptance criteria

None cited (Q-8 is a QA finding of the 0.3.9 board). This run checks only that the x86_64 fix does not leak to aarch64 and that the two ONNX Runtime paths run there.

## Problems found

- None. Not run: whisper transcription on aarch64 (no `small` model in the VM), the aarch64 package build and its own FFmpeg, `cargo test`, any listening to the cleaned audio, the desktop app.

## Verdict

PARTIAL: the flag is shown absent on aarch64 (build log and binary symbols), and Clear voice and Find speakers run without an abort in the VM on a dev-style release build; the packaged aarch64 files were not built.
