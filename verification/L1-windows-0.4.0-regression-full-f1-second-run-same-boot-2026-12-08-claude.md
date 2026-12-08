# L1 windows 0.4.0 regression report (full)

- **Date:** 2026-12-08T10:05:43Z to 2026-12-08T10:05:59Z
- **Who:** cm-regress via regress.sh
- **Machine:** Microsoft Windows 11 Pro 10.0.26300 build 26300; GPU: Intel(R) UHD Graphics 620 (driver 31.0.101.2137)
- **Build:** commit bf72adfb, package folder `C:\Users\trung\AppData\Local\Programs\CaptureMann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --out C:\lab\regress-out\20261208T100541Z --who cm-regress via regress.sh --verdict PARTIAL --allow screen --only rec.screen_cursor --commit bf72adfb`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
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
| `rec.screen_cursor` | PASS | screen and cursor, pause and resume: H.264, constant 30 fps, 2 s key frames, right length, no warnings |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| NFR-2 | PASS | `rec.screen_cursor` |
| REC-1 | PASS | `rec.screen_cursor` |
| REC-2 | PASS | `rec.screen_cursor` |
| REC-3 | PASS | `rec.screen_cursor` |
| REC-4 | PASS | `rec.screen_cursor` |
| REC-7 | PASS | `rec.screen_cursor` |
| bug: 54 % late frames on a static screen | PASS | `rec.screen_cursor` |
| bug: recording stop crash 0xC0000409 | PASS | `rec.screen_cursor` |

## Problems found

- None in the cases that ran.
## Not run

- Every selected case ran.

## Evidence of passing cases

- `rec.screen_cursor` (12345 ms): daemon pid 14116 answered after 319 ms; started rec_01a2551dd46e_0001; export job job_f710fddfea2dd18b: done; screen: h264 1920x1080 yuv420p r 30.00 avg 30.00 frames None 6.33 s; manifest duration Some(Number(761926)) ticks; manifest 6.35 s, expected 6.04 s (recorded at the pause plus the time after the resume); 4 key frames, gaps Some((1.9999999999999998, 2.0)); cursor log: 3 lines, header {"clicks":"available","clock":"session host clock (QPC) at hook entry","move_source":"hook","permission_mi...

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
