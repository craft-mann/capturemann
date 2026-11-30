# L1 linux 0.3.8 regression report (full)

- **Date:** 2026-11-30T10:20:01Z to 2026-11-30T10:20:10Z
- **Who:** cm-regress in the aarch64 VM (headless, no desktop session)
- **Machine:** Linux 6.8.0-151-generic aarch64; GPU: n/a
- **Build:** commit 644fb6f8, package folder `/home/dev/.local/lib/capturemann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --out /home/dev/reg038f/deb --only linux.deb_install --installer /home/dev/wt/release-out/644fb6f8-aarch64/capturemann_0.3.8_arm64.deb --commit 644fb6f8 --who cm-regress in the aarch64 VM (headless, no desktop session) --verdict PARTIAL`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `d66f4bbcb23a61c0c0ae17f0282a2a1b8c82c905d9742082be294825dd2c4e0e`
  - `cm-mcp` `670c8188b9570be31399d132706501e3f1b6c78fe48c8c5324afeae1d3e60144`
  - `cm-daemon` `ec941c901d90fb0db59fb1cee0499ebf63015fd8344e9744a0d01098c11b24fc`
  - `cm-desktop` `8c2266b84bf60a3cd75a38de74a9b861057fd5b281deebeed14061d2909613fa`
  - `cm-overlay` `ce0957cdf0014e5ccef46471272341011102ccdde9121826713c1453432272cb`
  - `ffmpeg` `32645b832fa30438ef447eb1c7351b65de2152d2a89be40c408b17b64dc55e7f`
  - `ffprobe` `19ed556f1617c111acdb902eea384b51103edfad6bb7ef41046fca044ab1b197`
  - `llama-server` `61ef8075a73bc1c9f0802d2203506e543b4e57c62345434c54d437d425fe1a2e`
  - `capturemann_0.3.8_arm64.deb` `98fea8b66583a19a21fb32ab69cc53f8756c4df6c1f3549dde6b6ec8e843520e`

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

- `linux.deb_install` (7977 ms): /home/dev/wt/release-out/644fb6f8-aarch64/capturemann_0.3.8_arm64.deb version 0.3.8; /opt/capturemann/lib/capturemann/capturemann --version: capturemann 0.3.8; documents checked in /usr/share/doc/capturemann

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
