# Windows packaging

Status, Nov 1, 2026: the scripts ran on a GitHub `windows-latest` runner (workflow `windows-package.yml`, manual)
and produced the zip and the installer; the runner then unpacked the zip, ran the CLI (it started `cm-daemon`),
started `cm-desktop.exe` (it stayed up and drew its window) and installed and uninstalled silently. Nothing has
run on a physical Windows PC yet (the ThinkPad, planned after the Linux test). Report:
`verification/L1-windows-package-ci-2026-11-01-claude.md`.

## What the scripts do

* `build-windows.ps1`: release build of `cm-cli`, `cm-mcp`, `cm-desktop`, `cm-overlay` (`--no-default-features`,
  static CRT, GUI subsystem for the two window programs through `cargo rustc` link args; the speaker engine is
  built in when `packaging/sherpa/out` holds the matching libraries), `dumpbin /dependents`
  deny-list check, the speaker models bundle (above), optional `llama-server.exe` bundle (`CM_LLAMA_BUNDLE`, `CM_REQUIRE_LLAMA=1`; next to the programs, with `Llama\BUILD-INFO.txt` and `Llama\LICENSES\`), optional LGPL FFmpeg bundle (`CM_FFMPEG_BUNDLE`, `ffmpeg.exe` next to the programs because
  `cm-media` looks beside the executable first), `THIRD_PARTY_LICENSES.md` for `x86_64-pc-windows-msvc` via
  `packaging/macos/gen-third-party.sh` (needs bash and python), `app.ico` from `design/brand/app-icon`, the zip,
  the NSIS installer and `.sha256` files. The .ps1 files parse (PowerShell 7).
* `installer.nsi`: per-user (no admin), `%LOCALAPPDATA%\Programs\CaptureMann`, Start Menu shortcut, HKCU uninstall
  entry, optional PATH entry (`/ADDPATH` when silent) through `path.ps1`. Compiled by `makensis` on the runner (Chocolatey `nsis`).
* `path.ps1`: adds or removes a folder in the per-user PATH, keeping REG_EXPAND_SZ.

## Decision (v0)

NSIS per-user installer plus portable zip (maintainer decision D-W3). MSIX is not chosen: it needs a signing
certificate to install at all and sandbox/identity work. Signing (maintainer decision O4, Nov 5, 2026): no code
signing in 0.x; the files are unsigned and published with SHA-256 sums and a winget manifest, so SmartScreen shows
"Windows protected your PC" on first run (More info, Run anyway).

## Speaker models

The two speaker-label models (pyannote segmentation-3.0, MIT; 3D-Speaker CAM++, Apache-2.0; about 35 MB) ship in the
package like on macOS and Linux (maintainer decision, Nov 6, 2026). `packaging/sherpa/fetch-models.ps1` (the twin of
`fetch-models.sh`, same pins and SHA-256 checks) writes `packaging\sherpa\out\models`; run it after
`fetch-windows.ps1` (that script replaces `packaging\sherpa\out`). `build-windows.ps1` copies the folder, with
`BUILD-INFO.txt` and `LICENSES\`, to `Resources\Models\speaker\` next to the programs (`CM_SPEAKER_MODELS_BUNDLE`
overrides the source, `CM_REQUIRE_SPEAKER_MODELS=1` fails when they are missing, `CM_NO_SPEAKER_MODELS=1` skips them). The app
looks there: `cm_ai::model::bundled_speaker_candidates` tries `<exe dir>\..\Resources\Models\speaker`
(macOS bundle, Linux tarball) and `<exe dir>\Resources\Models\speaker` (flat Windows layout). `capturemann diagnostics`
prints `speaker models at ... (bundled with this build)`. The installer installs the folder and the uninstaller removes it.
`windows-package.yml` fetches (cached by the script hash), requires them, and checks the zip, the diagnostics line and the
silent install. This runs for every Windows release since 0.2.8.

## Text engine (llama-server)

`packaging/llama/build-windows.sh` (MSYS2 MINGW64; static, CPU only, AVX2, no libcurl/OpenSSL, only Windows system
DLLs allowed by its self-check) builds llama.cpp's `llama-server.exe` from the same pin as macOS (`LLAMA_TAG` and
`LLAMA_SHA256` in `packaging/llama/build-macos.sh`). `windows-package.yml` builds and caches it, runs
`--version` and `--help` only (no model), packages it with `CM_REQUIRE_LLAMA=1` and checks `capturemann diagnostics`
reports it as bundled. Whether a model ran with it on Windows: see `verification/` (`L1-windows-0.2.8-win-checks6-*`).

## Not done

* SmartScreen on a real browser download, Windows 10 22H2, mixed-DPI layouts and NVIDIA/AMD encoders were not run (see the `L1-windows-*` reports in `verification/`). The files are not code-signed.
* Executable icon and version resource: needs a `build.rs` (for example `winres`) in `apps/`; not done.

FFmpeg (`packaging/ffmpeg/build-windows.sh`), the speaker engine (`packaging/sherpa/fetch-windows.ps1`) and the installer are no longer in this list: the "Windows package" workflow has built them for every Windows release since 0.2.8.
