# L1 Linux 0.3.9: install over 0.3.8 (.deb and tarball), carried-over state, remove and purge

- **Date:** 2026-12-05. **Machine:** ThinkPad T490 (Intel UHD 620), Ubuntu 24.04.5, kernel 7.0.0-44, user session over ssh (no desktop used).
- **Verdict: PARTIAL.** Files: the public release assets, hashes equal to `SHA256SUMS.txt` (`capturemann_0.3.8_amd64.deb` ee9e4a91…, `capturemann_0.3.9_amd64.deb` 09c9c6b5…; the two x86_64 tarballs downloaded the same way).
- **State used:** private library, config folder and socket under `~/cm-inst` (`CAPTUREMANN_LIBRARY`, `CAPTUREMANN_CONFIG_DIR`, `CAPTUREMANN_SOCKET`, `CAPTUREMANN_SECRETS=file`); never the laptop's own library.

## .deb (`apt-get install` of the file)

| Step | Result |
|---|---|
| Install public 0.3.8 | exit 0; `dpkg -s` 0.3.8; `capturemann --version` 0.3.8 |
| State made with 0.3.8 | `settings set capture.delay_s 3`; one PNG imported (`shot_06H46PSKBF8Q17MQ`, 320x200); daemon "104 actions" |
| Install public 0.3.9 over it | exit 0; `dpkg -s` 0.3.9; `capturemann --version` 0.3.9 |
| **Running daemon during the upgrade** | the 0.3.8 `cm-daemon` kept running after the upgrade and still answered as 0.3.8 (104 actions, diagnostics "CaptureMann 0.3.8"), also 20 s later: a started daemon does not exit when idle here and the package does not stop it. After stopping it and `capturemann daemon start`: 0.3.9, 105 actions, diagnostics "CaptureMann 0.3.9" |
| State read by 0.3.9 | `capture.delay_s = 3`; the capture listed; installed `ffmpeg` lists the `ffmetadata` demuxer; `dpkg -L` has the DPDFNet 2 notice |
| `apt-get remove` | exit 0; `/opt/capturemann` and the `capturemann` command gone; status `deinstall ok config-files`; the library and the config folder stayed |
| Reinstall 0.3.9, then `apt-get purge` | exit 0 both; `dpkg -l` no package; `/opt/capturemann` gone; the library stayed |

## Tarball (`install.sh`, prefix `~/.local`)

| Step | Result |
|---|---|
| Install public 0.3.8 tarball | `capturemann` 0.3.8; daemon started; `settings set capture.delay_s 4`; capture listed |
| `check-runtime.sh` of 0.3.9 | all libraries present (8 programs) |
| `install.sh` of 0.3.9 over it | `capturemann` 0.3.9; symlinks in `~/.local/bin` point to the new files; daemon (stopped first) started as 0.3.9, 105 actions |
| State read by 0.3.9 | `capture.delay_s = 4`; the capture listed; diagnostics "CaptureMann 0.3.9"; bundled `ffmpeg` has `ffmetadata`; Llama and speaker files present |
| `install.sh --uninstall` | "your library and settings are untouched"; `~/.local/lib/capturemann` and the links gone; library stayed |

Cleanup: `~/cm-inst` and the test `.deb` removed; no daemon left; no `capturemann` package installed on the laptop (it had none before the test; an older tarball install in `~/.local` was replaced and then removed by the uninstall step).

**Not run:** the app window after the upgrade (no desktop session used), upgrade from the APT repository (`apt upgrade` from the `apt` release URL), Wayland, other Ubuntu versions, aarch64 (headless VM, not exercised for installs here), a running GUI app during the upgrade.
**Finding (not fixed):** the package does not stop a running `cm-daemon` on upgrade, so a daemon started before the upgrade keeps serving the old version until it is stopped or the session ends; the Windows installer replaces it. Candidate for 0.4.0 (stop the daemon in the `.deb` pre/post-install script, or say so in the notes).
