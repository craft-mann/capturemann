# L1 Windows 0.4.0: install over 0.3.9 (silent), carried-over state

- **Date:** 2026-12-14. **Machine:** ThinkPad T490 (Intel UHD 620), Windows 11, run over ssh.
- **Verdict: PARTIAL.** Files: the public 0.3.9 setup (`capturemann-0.3.9-windows-x64-setup.exe`, SHA-256 `ce990ede…` equal to the public `.sha256`) and the setup of the GitHub "Windows package" run 49199946911 on `e987558d` (`capturemann-0.4.0-windows-x64-setup.exe`, SHA-256 `59e451b6…`, equal on the Mac and on the laptop).
- **State used:** private config folder, library and pipe name under `C:\lab\up`; never the installed app's library.

| Step | Result |
| --- | --- |
| Install public 0.3.9 with `/S` (over the installed 0.4.0 CI package) | exit 0; registry DisplayVersion 0.3.9; `capturemann --version` 0.3.9; `cm-daemon.exe` hash DDFB2B0A… |
| State made with 0.3.9 | `settings set capture.delay_s 3`; one PNG (320x200) imported (`shot_06H75EW6Y0YVZ5EE`) |
| Install the 0.4.0 setup with `/S` over it | exit 0; registry 0.4.0; `capturemann --version` 0.4.0; `cm-daemon.exe` replaced (hash DBAEE739…) |
| State read by 0.4.0 | `capture.delay_s = 3`; `library list` shows the capture; diagnostics "CaptureMann 0.4.0"; daemon running with 107 actions |
| Cleanup | private state removed; 0.4.0 stays installed |

**Not run:** the installer wizard (not silent), the app window after the upgrade, a 0.3.9 daemon still running during the upgrade (it had already exited), uninstall, Windows 10, `/ADDPATH`, SmartScreen.
