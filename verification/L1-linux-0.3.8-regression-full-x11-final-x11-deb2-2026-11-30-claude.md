# L1 linux 0.3.8 regression report (full)

- **Date:** 2026-11-30T10:15:25Z to 2026-11-30T10:15:40Z
- **Who:** cm-regress via regress.sh
- **Machine:** Linux 7.0.0-44-generic x86_64; GPU: Intel Corporation WhiskeyLake-U GT2 [UHD Graphics 620]
- **Build:** commit 644fb6f8, package folder `/home/trung/.local/lib/capturemann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --out /home/trung/lab/regress-out/20261130T101525Z --who cm-regress via regress.sh --verdict PARTIAL --allow screen --only linux.deb_install --installer /home/trung/lab/capturemann_0.3.8_amd64.deb --commit 644fb6f8`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `220bb35cb5560b4e1b9be16d22794ac7a9db0e2033954bc2c067216c63c9796f`
  - `cm-mcp` `f51dbb024a083e441c17e60ef385e8773284d9e549b5084f8cde7ec38bebda22`
  - `cm-daemon` `1b9b4174382ee17c32acdca1ed50c144e054d2e82e9f323015d362178a547eb8`
  - `cm-desktop` `4fcf95d26bca8e2bf67e5dba13f508c11075890eda4bbdfa32a4338cd04045ad`
  - `cm-overlay` `ca6f8ba18b48e7c417c4a0b7ae2195ec7027305d55c7b0f7d2260760f4bbf3e6`
  - `ffmpeg` `c52a51600729a698a4649b733113b6a7ce109d615b14f1e9388b1c63349e7692`
  - `ffprobe` `adc480f4fcddd837a3ef74dba12204fe18990c7c8f01f7e23d98a892295c7383`
  - `llama-server` `1dd5c6233d08e97354ef61314cd95b338ab98a8f76776adedaafeb5b8a7e9e50`
  - `capturemann_0.3.8_amd64.deb` `ee9e4a915abfafe398884c36b73b0d38ceabbbbbf22fdd4d25cd84beb7538019`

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

- `linux.deb_install` (10992 ms): /home/trung/lab/capturemann_0.3.8_amd64.deb version 0.3.8; /opt/capturemann/lib/capturemann/capturemann --version: capturemann 0.3.8; documents checked in /usr/share/doc/capturemann

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
