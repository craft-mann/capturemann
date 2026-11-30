# L1 macos 0.3.8 regression report (standard)

- **Date:** 2026-11-30T07:32:43Z to 2026-11-30T07:32:48Z
- **Who:** cm-regress via regress.sh
- **Machine:** Darwin 25.6.0 arm64; GPU: n/a
- **Build:** commit 0e0791c7, package folder `/Users/trungtran/source/repos/capturemann/target/bundle/CaptureMann-dev.app/Contents/MacOS`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier standard --package-dir /Users/trungtran/source/repos/capturemann/target/bundle/CaptureMann-dev.app/Contents/MacOS --daemon /Users/trungtran/source/repos/capturemann/target/release/cm-daemon --out /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T//cm-regress-mac-20261130T073242Z --who cm-regress via regress.sh --verdict PARTIAL --only installer.dmg --installer target/bundle-x86_64/CaptureMann-0.3.8-x86_64.dmg --commit 0e0791c7`, tier `standard`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `7b99eda072d7d1c428eba5fe02ea400c206046f2b604452d7834651ce9e61c7c`
  - `cm-mcp` `603f7a42bded917e5229698d268e77632604f40585eafdb2b86c1ff9ba12bea8`
  - `cm-daemon` `90daf2684010ea92c14f533c8aa6cada2004242068ae202571abcba3a240b4ed`
  - `cm-desktop` `a855bb88c4000e55f6dcc766007280de890a9220671df91a913f38687e706998`
  - `cm-overlay` `6d6a8b98972327b6ca11b8c87b24da838dafe8e47e5692236d210153d247ecc1`
  - `ffmpeg` `d9533798aee56d9d2fa536bf50a78e9f009a0c9b3a9008ef322d3b55e27965b6`
  - `ffprobe` `b11b772117ee527f195e2d5304403291098fa8abb74b9ef3a2b6b3a0a44758e7`
  - `llama-server` `c3bfce1c9d10c6e5bce2625fe6656accdaab4fab8b2a10d47cde6b0ed32d66cb`
  - `CaptureMann-0.3.8-x86_64.dmg` `bc2165ad58aa4fa7a5ca6d50c880a6492194ee3b40b4859983aa6ccedb7fe202`

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `installer.dmg` | PASS | the DMG (or .app) installs into a temp folder: signature intact, programs work, removal leaves nothing |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| make verify-release | PASS | `installer.dmg` |
| packaging/macos | PASS | `installer.dmg` |

## Problems found

- None in the cases that ran.
## Not run

- Every selected case ran.

## Evidence of passing cases

- `installer.dmg` (4540 ms): mounted target/bundle-x86_64/CaptureMann-0.3.8-x86_64.dmg (CaptureMann.app); copied the app to /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T/cmr65867/1/dmg/CaptureMann.app; ejected the image; the code signature verifies (deep, strict); bundle id dev.capturemann.app, version 0.3.8; installed: capturemann 0.3.8; removed the copy; nothing left

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
