# L1 linux 0.4.1 regression report (full)

- **Date:** 2026-12-29T09:36:24Z to 2026-12-29T09:36:40Z
- **Who:** cm-regress via regress.sh
- **Machine:** Linux 7.0.0-44-generic x86_64; GPU: Intel Corporation WhiskeyLake-U GT2 [UHD Graphics 620]
- **Build:** commit fa574c3d, package folder `/home/trung/lab/pkg041/capturemann-0.4.1-linux-x86_64/lib/capturemann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --out /home/trung/lab/regress-out/20261229T093623Z --who cm-regress via regress.sh --verdict PARTIAL --allow screen --only linux.deb_install --package-dir /home/trung/lab/pkg041/capturemann-0.4.1-linux-x86_64/lib/capturemann --installer /home/trung/lab/capturemann_0.4.1_amd64.deb --commit fa574c3d`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `bea010c2fd5838bc3ca038d3638d723981e623d60c35d3776a3ca1eab7ddd4f7`
  - `cm-mcp` `f06701e1ce17ac1739daa13b9f010836ec0460e686a91a0bb617d92c0deeb04d`
  - `cm-daemon` `4c37a72333d88902c1cdd0bca44cbfd1c1db5ab53c8abb98e8684529aeb403e3`
  - `cm-desktop` `c235ed282b3bf7790cf83f05b0ffea5c10d371ba09232d40c777a183de632d6a`
  - `cm-overlay` `1fbd3a2d80657d75775d29f37ec5d903cee8509730f6f61a6963ea68af449a10`
  - `ffmpeg` `bb62099085136754b034f950580bb01029d7ed9aadc8d329208a307b2d8b7a57`
  - `ffprobe` `4b568f85cdbadd16df59ab7cddafdd0963908e55e1a48370e80f36a366ceec97`
  - `llama-server` `dcbee18be4d4cd130d80c159ffc15fd221ea263619271b8b7b87c8ee819e29e1`
  - `capturemann_0.4.1_amd64.deb` `2e61c12956bbdeec718ba3a1d4c4e3c7291429c2cb6f60effe11872c32249db6`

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

- `linux.deb_install` (12271 ms): /home/trung/lab/capturemann_0.4.1_amd64.deb version 0.4.1; /opt/capturemann/lib/capturemann/capturemann --version: capturemann 0.4.1; documents checked in /usr/share/doc/capturemann

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
