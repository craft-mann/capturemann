# L1 linux 0.4.1 regression report (full)

- **Date:** 2026-12-29T05:38:49Z to 2026-12-29T05:39:06Z
- **Who:** cm-regress via regress.sh
- **Machine:** Linux 7.0.0-44-generic x86_64; GPU: Intel Corporation WhiskeyLake-U GT2 [UHD Graphics 620]
- **Build:** commit 6b7f0412, package folder `/home/trung/lab/pkg041/capturemann-0.4.1-linux-x86_64/lib/capturemann`
- **FFmpeg:** ffmpeg version 9.0.2 Copyright (c) 2000-2026 the FFmpeg developers
- **Suite:** `cm-regress --tier full --out /home/trung/lab/regress-out/20261229T053849Z --who cm-regress via regress.sh --verdict PARTIAL --allow screen --only linux.deb_install --package-dir /home/trung/lab/pkg041/capturemann-0.4.1-linux-x86_64/lib/capturemann --installer /home/trung/lab/capturemann_0.4.1_amd64.deb --commit 6b7f0412`, tier `full`
- **Result:** 1 passed, 0 failed, 0 skipped of 1 cases
- **SHA-256 of the files under test:**
  - `capturemann` `5e663211c77e178c44d0177b270070105dd7ecb71c15995c78219d8576d23f1f`
  - `cm-mcp` `cc6e4d0115c193b228d7e72ff65fcf03553bf8f98ed34b7305e0489e23e153bd`
  - `cm-daemon` `16ed85ad92ba4f57211a4adc8e6a995321ab31f1b5adc514f434d7ddd2711e28`
  - `cm-desktop` `90a706ab9bc12c50e07a9110d17033bf115a902a5ff1cf201bdc760c2fc40bf1`
  - `cm-overlay` `ec43120375abf6a45212549825ec4dfd84b9107558423312829bb44073938d40`
  - `ffmpeg` `f65c82fe8d820834f7f3c07129d007400f81a145c7fa4762c10438e83fcb90d0`
  - `ffprobe` `02993686452908d7935a935d78c71afa3b5f6c8163ea3379b04d0b069f52549a`
  - `llama-server` `a05b608bdba482b1733b69ed36a3dcaada6ae322a516105942ff2614bf7ddd8f`
  - `capturemann_0.4.1_amd64.deb` `56988be2934a828bd95e8a777b581f579165b2d2fecc3ab054c2f26867b934f9`

## Steps

| Case | Result | Notes |
| --- | --- | --- |
| `linux.deb_install` | PASS | the .deb installs, its programs find their libraries and run, remove and purge leave nothing |

## Acceptance criteria and bug classes

| Item | Result | Cases |
| --- | --- | --- |
| PKG-deb | PASS | `linux.deb_install` |
| packaging/linux/build-deb.sh | PASS | `linux.deb_install` |

## Problems found

- None in the cases that ran.
## Not run

- Every selected case ran.

## Evidence of passing cases

- `linux.deb_install` (12612 ms): /home/trung/lab/capturemann_0.4.1_amd64.deb version 0.4.1; /opt/capturemann/lib/capturemann/capturemann --version: capturemann 0.4.1; documents checked in /usr/share/doc/capturemann

## Verdict

PARTIAL. An automated run on one machine; it covers what `docs/development/regression.md` lists and does not replace the manual scripts in `tests/manual/`. Nothing here is "verified" until a person has read it and says so.
