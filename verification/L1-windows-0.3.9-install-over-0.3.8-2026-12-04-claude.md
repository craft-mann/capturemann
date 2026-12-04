# L1 Windows 0.3.9: install over 0.3.8 (silent), carried-over state, uninstall

- **Date:** 2026-12-04. **Machine:** ThinkPad T490 (Intel UHD 620), Windows 11 Pro 25H2 build 26200, user session over ssh (no desktop in that session).
- **Verdict: PARTIAL.** Files: the public release assets, hashes equal to `SHA256SUMS.txt` (`capturemann-0.3.8-windows-x64-setup.exe` 6c10d6a2…, `capturemann-0.3.9-windows-x64-setup.exe` ce990ede…).
- **State used:** private config folder, library and pipe (`CAPTUREMANN_CONFIG_DIR`, `CAPTUREMANN_LIBRARY`, `CAPTUREMANN_SOCKET=cm-up-test`) under `C:\lab\up`; never the installed app's library.

| Step | Result |
|---|---|
| Install public 0.3.8 with `/S` | exit 0; registry DisplayVersion 0.3.8; `capturemann --version` 0.3.8 |
| State made with 0.3.8 | `settings set capture.delay_s 3`; one PNG imported (`shot_06H43GY00TFJHM4D`, 320x200); `cm-daemon.exe` hash F89E87E9… |
| Install public 0.3.9 with `/S` over it | exit 0; registry 0.3.9; `capturemann --version` 0.3.9; `cm-daemon.exe` replaced (hash DDFB2B0A…) |
| State read by 0.3.9 | `capture.delay_s = 3`; the capture listed; diagnostics "CaptureMann 0.3.9"; daemon status 105 actions; installed `ffmpeg.exe` lists the `ffmetadata` demuxer |
| Silent uninstall (`uninstall.exe /S _?=<dir>`) | exit 0; program folder, registry entry and Start menu folder gone (the program folder needed a delete after, as the installer script documents); the library (7 files) and config stayed |
| Reinstall 0.3.9, remove test state | `capturemann 0.3.9`; `C:\lab\up` removed |

**Not run:** the installer wizard (GUI, not silent), the app window after the upgrade, Windows 10, the 0.3.8 daemon running during the upgrade (it had already exited after the CLI call), PATH option (`/ADDPATH`). A screenshot capture over ssh fails with "The handle is invalid" (no desktop in that session): an imported PNG was used instead.
**Lab notes:** a long PowerShell script run over ssh stalled at its first step three times (cause not found; the same steps typed one by one over short ssh calls ran without a stall). The ThinkPad was at 192.168.1.215 (home network).
