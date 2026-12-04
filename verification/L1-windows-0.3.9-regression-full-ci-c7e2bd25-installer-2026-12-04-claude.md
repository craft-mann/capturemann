# L1 windows 0.3.9 regression report (full)

- **Date:** 2026-12-04T08:04:24Z to 2026-12-04T08:04:41Z
- **Who:** claude
- **Machine:** Microsoft Windows 11 Pro 10.0.26200 build 26200; GPU: Intel(R) UHD Graphics 620 (driver 31.0.101.2137)
- **Build:** commit c7e2bd25, package folder `C:\Users\trung\AppData\Local\Programs\CaptureMann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --out C:\lab\regress-out\20261204T080422Z --who claude --verdict PARTIAL --only installer.silent --installer C:\lab\capturemann-0.3.9-windows-x64-setup.exe --commit c7e2bd25`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann.exe` `e60f45e13916fc5626c8104ac97f6af167917a6d522cf3b68dd843e07f486941`
  - `cm-mcp.exe` `7a0bff98b421ad98dc818aaf3276891e55a779b54eb71fa5b04cb0fc9d83e0d9`
  - `cm-daemon.exe` `ddfb2b0aab771f2aad47d5c8f046d373b1179677568c98b868c30ae46ee24ea1`
  - `cm-desktop.exe` `a1ef7169a122c90aeb143a3a6605db2b125297dd7278bea8714acec7c4adb486`
  - `cm-overlay.exe` `d45bc1731a502cf1b6ee78511b35f78343100abafaa1191fbc18be003182d8ca`
  - `ffmpeg.exe` `20ca1912881c3ab1fa7104f65b383dab917a321992c024fda5b045771370ce04`
  - `ffprobe.exe` `832150ea135a7cce8b7ce01bfa195bade91a56a02e75814a4009d55de31ebd15`
  - `llama-server.exe` `0c74130008165710c5d2e654a205f78d45d9552873cbee872a0147975079b7c1`
  - `capturemann-0.3.9-windows-x64-setup.exe` `ce990ede2864f8398f700f0d5175eab03e5ddf64a4565e4ed166591556152ef0`

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `installer.silent` | PASS | silent install into a temp folder, the programs run, silent uninstall leaves nothing |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| O7 installer | PASS | `installer.silent` |
| windows-package.yml silent install | PASS | `installer.silent` |

## Problems found

- None in the cases that ran.
## Not run

- Every selected case ran.

## Evidence of passing cases

- `installer.silent` (14528 ms): 1 uninstall key(s) of CaptureMann before: ["HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\CaptureMann"]; saved before: 12 shared key(s), Start menu folder yes, user PATH yes; installer: exit 0 (0x00000000) in 10287 ms; installed: capturemann 0.3.9; daemon pid 11352 answered after 334 ms; uninstaller: exit 0 (0x00000000) in 249 ms; log hygiene: 1 WARN line(s) in the case's logs

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
