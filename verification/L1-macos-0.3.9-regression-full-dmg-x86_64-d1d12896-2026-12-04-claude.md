# L1 macos 0.3.9 regression report (full)

- **Date:** 2026-12-04T06:27:30Z to 2026-12-04T06:27:37Z
- **Who:** claude
- **Machine:** Darwin 25.6.0 arm64; GPU: n/a
- **Build:** commit d1d12896, package folder `/Users/trungtran/cm-dmgtest039/app/CaptureMann.app/Contents/MacOS`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --package-dir /Users/trungtran/cm-dmgtest039/app/CaptureMann.app/Contents/MacOS --daemon /Users/trungtran/cm-dmgtest039/bin/cm-daemon --out /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T//cm-regress-mac-20261204T062730Z --who claude --verdict PARTIAL --only installer.dmg --installer target/bundle-x86_64/CaptureMann-0.3.9-x86_64.dmg --commit d1d12896`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `95bba1b3d9563e13bfcd937c3f749ef0e0e0fed7ba98403f715cc49ea8e4c8cc`
  - `cm-mcp` `9d0772d12b6ad1ffd44f59ba58360761e937a7c75ed7735f0202acc6359a2e9b`
  - `cm-daemon` `85c4c7cc380abc0978616b4f59b69b8412e5b50480eeea555914fc3eb366d567`
  - `cm-desktop` `e4b218357e911554250bbc317993323f82bd22ed6150f6f9a4cbfba5c87889f7`
  - `cm-overlay` `f5aa4b3b6fff34239e42f1682ad5bcfbeb3491888963e9120a03f4941eec1222`
  - `ffmpeg` `e84a4815fc454fe868d3bef522e00df3e071c59d23e0f59380db1c1239175f98`
  - `ffprobe` `2107f3a1bf30874d17b9175d1886d5cbf27076d217447ee4a74d1fa28c39b730`
  - `llama-server` `e2eac29e38744e35aeb7fa4c8ae789d5f458dc0c74d643c7b1de17aceabadd50`
  - `CaptureMann-0.3.9-x86_64.dmg` `912cf76aca52bc80a460a67599dad5cff16d887062df7ef516043d998144b1ff`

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

- `installer.dmg` (5149 ms): mounted target/bundle-x86_64/CaptureMann-0.3.9-x86_64.dmg (CaptureMann.app); copied the app to /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T/cmr73075/1/dmg/CaptureMann.app; ejected the image; the code signature verifies (deep, strict); bundle id dev.capturemann.app, version 0.3.9; installed: capturemann 0.3.9; removed the copy; nothing left

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
