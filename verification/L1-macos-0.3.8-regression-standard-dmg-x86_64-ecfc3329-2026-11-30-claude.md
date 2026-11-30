# L1 macos 0.3.8 regression report (standard)

- **Date:** 2026-11-30T06:44:28Z to 2026-11-30T06:44:31Z
- **Who:** cm-regress via regress.sh
- **Machine:** Darwin 25.6.0 arm64; GPU: n/a
- **Build:** commit ecfc3329, package folder `/Users/trungtran/source/repos/capturemann/target/bundle/CaptureMann-dev.app/Contents/MacOS`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier standard --package-dir /Users/trungtran/source/repos/capturemann/target/bundle/CaptureMann-dev.app/Contents/MacOS --daemon /Users/trungtran/source/repos/capturemann/target/release/cm-daemon --out /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T//cm-regress-mac-20261130T064427Z --who cm-regress via regress.sh --verdict PARTIAL --only installer.dmg --installer target/bundle-x86_64/CaptureMann-0.3.8-x86_64.dmg --commit ecfc3329`, tier `standard`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `aac9b1e951b364de452ca5017fe0b8b75b554d3bc0eea33360ce5c01bcbb5823`
  - `cm-mcp` `82ebaa3ea86e5699b39bfe3e90b8b54985bbeb0988857199989aa22819988546`
  - `cm-daemon` `3da2fc3f5b7d96e512d5981e8ecad03e1c3a2608435c20def9617a84701610d7`
  - `cm-desktop` `83a00fc4d224aa34c5a6cd287e5492d8ed32c2cfc24ab0faeda321c052dd32e9`
  - `cm-overlay` `afaea7dc31e87eeb12c9d37d8d99ebd5074ea6e2e7bbb18111c3c2aded125f89`
  - `ffmpeg` `d07f6e71b750bec4015e22f9f748d3c163343df0779963d94db125675859f514`
  - `ffprobe` `7843278627e957e7eeaf9d97600e4bfa9688c04b702369c257953c9f73a087f0`
  - `llama-server` `250ed8f405c29d4be2ae62992438d2cc6c80d0414dd2845f57a7e6436089f2c4`
  - `CaptureMann-0.3.8-x86_64.dmg` `b50f3e7d7954bc50d82a6d16e5524c557456d4e4e90bb9c078b910930af396ac`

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

- `installer.dmg` (1948 ms): mounted target/bundle-x86_64/CaptureMann-0.3.8-x86_64.dmg (CaptureMann.app); copied the app to /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T/cmr49265/1/dmg/CaptureMann.app; ejected the image; the code signature verifies (deep, strict); bundle id dev.capturemann.app, version 0.3.8; installed: capturemann 0.3.8; removed the copy; nothing left

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
