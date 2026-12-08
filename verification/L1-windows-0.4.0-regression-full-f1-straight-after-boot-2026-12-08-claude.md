# L1 windows 0.4.0 regression report (full)

- **Date:** 2026-12-08T10:04:52Z to 2026-12-08T10:05:12Z
- **Who:** cm-regress via regress.sh
- **Machine:** Microsoft Windows 11 Pro 10.0.26300 build 26300; GPU: Intel(R) UHD Graphics 620 (driver 31.0.101.2137)
- **Build:** commit bf72adfb, package folder `C:\Users\trung\AppData\Local\Programs\CaptureMann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --out C:\lab\regress-out\20261208T100448Z --who cm-regress via regress.sh --verdict PARTIAL --allow screen --only rec.screen_cursor --commit bf72adfb`, tier `full`
- **Result:** 0 passed, 1 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann.exe` `a5621145946b3fdcb0f051f47e947b88d24413999b544eb38eb359fba8dae009`
  - `cm-mcp.exe` `f87f48a944443352b39ad9773a9273b85a21b93cf443f3c23a5ed625c6d503e7`
  - `cm-daemon.exe` `0ad0170844ab5c8c4e31dff23043591362c528af0ff8236f50e74fffb26e09ff`
  - `cm-desktop.exe` `3d369570adb6cb9a03f3f1cc02515655efa2b0a065115737e97eaa4c1cac52b2`
  - `cm-overlay.exe` `4d803d879a675084235b43a30c306060e3337448ec27bf0643f02ec730fb23e8`
  - `ffmpeg.exe` `0ea699ddc18913ce79958668ab30fdd3c0b8e5b6ac1975ef6619c64f5ebc44b0`
  - `ffprobe.exe` `ad85a0d32c0118c55952af5a61bb721201c4734af478fb868d01e3821629ff71`
  - `llama-server.exe` `9f343eaf79e7c026829b50158df58d95a47e1ba8f7574599771ef57f6cbbb129`

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `rec.screen_cursor` | FAIL | screen and cursor, pause and resume: H.264, constant 30 fps, 2 s key frames, right length, no warnings: console windows appeared while recording and stopping: hwnd 0x20344 pid 7520 class 'CASCADIA_HOSTING_WINDOW_CLASS' title 'Windows Terminal' rect [65, 76, 18... |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| NFR-2 | FAIL | `rec.screen_cursor` |
| REC-1 | FAIL | `rec.screen_cursor` |
| REC-2 | FAIL | `rec.screen_cursor` |
| REC-3 | FAIL | `rec.screen_cursor` |
| REC-4 | FAIL | `rec.screen_cursor` |
| REC-7 | FAIL | `rec.screen_cursor` |
| bug: 54 % late frames on a static screen | FAIL | `rec.screen_cursor` |
| bug: recording stop crash 0xC0000409 | FAIL | `rec.screen_cursor` |

## Problems found

### `rec.screen_cursor`: screen and cursor, pause and resume: H.264, constant 30 fps, 2 s key frames, right length, no warnings

- console windows appeared while recording and stopping: hwnd 0x20344 pid 7520 class 'CASCADIA_HOSTING_WINDOW_CLASS' title 'Windows Terminal' rect [65, 76, 1817, 1012] ex 0x200100 hidden by WindowsTerminal.exe

Evidence:

```text
daemon pid 12912 answered after 924 ms
started rec_01a2551d18ea_0001
export job job_76f0da22de5a6d32: done
```

## Not run

- Every selected case ran.

## Evidence of passing cases


## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
