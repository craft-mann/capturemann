# L1 linux 0.3.8 regression report (full)

- **Date:** 2026-11-29T04:51:21Z to 2026-11-29T04:51:33Z
- **Who:** cm-regress in the aarch64 VM (headless, no desktop session)
- **Machine:** Linux 6.8.0-147-generic aarch64; GPU: n/a
- **Build:** commit dc33dfb6, package folder `/home/dev/.local/lib/capturemann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --out /home/dev/reg038/deb --only linux.deb_install --installer /home/dev/wt/release-out/dc33dfb6-aarch64/capturemann_0.3.8_arm64.deb --commit dc33dfb6 --who cm-regress in the aarch64 VM (headless, no desktop session) --verdict PARTIAL`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `8e870cb604e2a8e3ceef251845c9734a6dd2f492f0ab24320e6a499b113c57c2`
  - `cm-mcp` `a6ec2ad8c8fd20c48bfab1b330696605aeb5687da3dad7a336cea5b434603587`
  - `cm-daemon` `cdfd67ddc9679af0b7cc70c0bacc439e6a0e199d4cf27a212ab9eacd87f651d7`
  - `cm-desktop` `5099e8ba7bf227972c963dea7f74f0db663382c39f79588982481ebe2299031e`
  - `cm-overlay` `1a8a8377d32ed21b33000bc806cf162812c0856964cdda371978aa79ce510b8f`
  - `ffmpeg` `ddc7d27b90f87960a1731d4fe227ffc6f19d87cd645020c572d010407407fa56`
  - `ffprobe` `dfeac63958a8416ff8e6009f602f14c1e5ed25081e1710e0f3d069edebdccb91`
  - `llama-server` `269ed152f238e41a815514431952aa94cbb1011edb48410f642131923a637a90`
  - `capturemann_0.3.8_arm64.deb` `9dfd56e1c988296ed983dbfee3a71655698adf0c5384da572c23bf526cef47d7`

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

- `linux.deb_install` (10195 ms): /home/dev/wt/release-out/dc33dfb6-aarch64/capturemann_0.3.8_arm64.deb version 0.3.8; /opt/capturemann/lib/capturemann/capturemann --version: capturemann 0.3.8; documents checked in /usr/share/doc/capturemann

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
