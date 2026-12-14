# L1 linux 0.4.0 regression report (full)

- **Date:** 2026-12-14T04:57:17Z to 2026-12-14T04:57:30Z
- **Who:** cm-regress in the aarch64 VM (headless, no desktop session)
- **Machine:** Linux 6.8.0-151-generic aarch64; GPU: n/a
- **Build:** commit e987558d, package folder `/home/dev/reg040/pkg/capturemann-0.4.0-linux-aarch64/lib/capturemann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --only linux.deb_install --out /home/dev/reg040/deb --package-dir /home/dev/reg040/pkg/capturemann-0.4.0-linux-aarch64/lib/capturemann --installer /home/dev/capturemann_0.4.0_arm64.deb --commit e987558d --who cm-regress in the aarch64 VM (headless, no desktop session) --verdict PARTIAL`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `7cee587c254b5e9b525fa45019b9e04ca748831fddb5d0521ac9ca9aeda1f9af`
  - `cm-mcp` `7f0fd90c545821d22ed5d6bffd17d76f34f0636867ad5293b4d8e24a2c83fded`
  - `cm-daemon` `6d05d494a7450713381040909f6711c10703418358a38286c41ad015374c08e6`
  - `cm-desktop` `7e4a045d7df2d16d1a8e8604bd6dbecfc0a2fd3ccf1cc4220322b330b3bdfac1`
  - `cm-overlay` `cfed79579cf39549f1bc80a06659e0346734f7baad5fd77edf124fcd7aa2beae`
  - `ffmpeg` `74d97cc9ec3f4863dc96957b77c544eba5abd50c5cc6444d01ce0e0f8a3aebdf`
  - `ffprobe` `58709731a011e7e71f8dcaea843819c7c65275d5e6d717123a7d5a60c952e604`
  - `llama-server` `ca27434552776f901b0a8920f50f84d699c44ecd1541969df00b5ddc8a6c8a8c`
  - `capturemann_0.4.0_arm64.deb` `9353bf5636fc505f31d5cd38787109f59bd0e754bf96f8f19fcbc393f68a1ca6`

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `linux.deb_install` | PASS | the .deb installs, its programs find their libraries and run, remove and purge leave nothing |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| PKG-deb | PASS | `linux.deb_install` |
| packaging/linux/build-deb.sh | PASS | `linux.deb_install` |

## Problems found

- None in the cases that ran.
## Not run

- Every selected case ran.

## Evidence of passing cases

- `linux.deb_install` (11214 ms): /home/dev/capturemann_0.4.0_arm64.deb version 0.4.0; /opt/capturemann/lib/capturemann/capturemann --version: capturemann 0.4.0; documents checked in /usr/share/doc/capturemann

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
