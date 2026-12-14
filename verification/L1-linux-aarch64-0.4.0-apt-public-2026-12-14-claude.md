# L1 Linux aarch64 0.4.0: the public APT repository after the 0.4.0 upload

- **Date:** 2026-12-14. **Machine:** the aarch64 VM (Ubuntu 24.04, headless), clean of the CaptureMann source line before the run.
- **Repository:** release `apt` of `craft-mann/capturemann` (flat layout), 31 files: 20 `.deb` files (0.3.0 to 0.4.0, `amd64` and `arm64`), `InRelease`, `Release`, `Release.gpg`, `Packages`, `.gz`, `.xz`, the keyring (`.asc`, `.gpg`) and `capturemann.sources`. Signed by the maintainer in the VM with the archive key.
- **Verdict: PARTIAL** (one architecture, one VM; `amd64` was not installed from the repository).

| Step | Result |
| --- | --- |
| Keyring and `capturemann.sources` fetched from the public URL | key fingerprint `516C CD4F C7B3 5167 8803 F71B DEB1 BB54 FAEF 557D` (as published) |
| `apt-get update` | `InRelease` and `Packages` fetched, signature accepted |
| `apt-cache policy` / `madison` | candidate 0.4.0; 0.3.9 and 0.3.8 listed below it |
| `apt-get install capturemann` | installed; `capturemann --version` prints 0.4.0 |
| `apt-get download capturemann` | SHA-256 `9353bf56…a1ca6`, equal to the release file `capturemann_0.4.0_arm64.deb` |
| `apt-get purge`, source line and key removed | clean |

Not run: `amd64` from the repository, an upgrade from 0.3.9 through `apt upgrade`.
