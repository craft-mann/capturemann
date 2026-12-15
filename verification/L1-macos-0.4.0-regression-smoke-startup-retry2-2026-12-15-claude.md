# L1 macos 0.4.0 regression report (smoke)

- **Date:** 2026-12-15T03:16:56Z to 2026-12-15T03:17:00Z
- **Who:** claude
- **Machine:** Darwin 25.6.0 arm64; GPU: n/a
- **Build:** commit unknown, package folder `/Users/trungtran/source/repos/capturemann/target/bundle/CaptureMann-dev.app/Contents/MacOS`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier smoke --package-dir /Users/trungtran/source/repos/capturemann/target/bundle/CaptureMann-dev.app/Contents/MacOS --daemon /Users/trungtran/source/repos/capturemann/target/release/cm-daemon --out /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T//cm-regress-mac-20261215T031656Z --who claude --verdict PARTIAL --only pkg.startup`, tier `smoke`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `a94ee55a3422551d4d9231646783b70b2396dfd5d68fd38d08f612ee5946a7db`
  - `cm-mcp` `572e10c400f0d0ac3983a5a04432c158c82b632b736c4eaa4113c1d287a97ad1`
  - `cm-daemon` `aeb26304afb103c8be91835a02d107733a35584c20cbec8bed5c244c5d586b04`
  - `cm-desktop` `39e34b7ca79c1853bfd491104c5bc6738f0325e50e98dcb32d0b93b19bf0b8d6`
  - `cm-overlay` `5618653ea9c898457e5f1132e10e4ddda8fcd458a418f63ed1e7aaf3725171e4`
  - `ffmpeg` `5fcbcbfb6bec1fc0d08861737cc2327614eab68f54cf0906b55f15cb8d6c5162`
  - `ffprobe` `ea2d6d13d62d2262876c4dac48dcc0f5b8b50c8fead10733d709e9d1a3ee4bdb`
  - `llama-server` `3d4544c8fd2c057ec95e39c41165253739bc3fdc3b2c552a19afe05bb43b7bc3`

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `pkg.startup` | PASS | every program starts without a crash (illegal instruction, fast fail) |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| bug: 0xC0000409 at start | PASS | `pkg.startup` |
| bug: Transcribe illegal instruction (AVX-512 in the build) | PASS | `pkg.startup` |

## Problems found

- None in the cases that ran.
## Not run

- Every selected case ran.

## Evidence of passing cases

- `pkg.startup` (1591 ms): capturemann --version: exit 0 (0x00000000) in 17 ms; cm-mcp --bogus: exit 2 (0x00000002) in 19 ms; cm-daemon --bogus: exit 2 (0x00000002) in 1105 ms; cm-overlay --help: exit 0 (0x00000000) in 18 ms; ffmpeg -hide_banner -version: exit 0 (0x00000000) in 19 ms; ffprobe -hide_banner -version: exit 0 (0x00000000) in 19 ms; llama-server --version: exit 0 (0x00000000) in 19 ms

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
