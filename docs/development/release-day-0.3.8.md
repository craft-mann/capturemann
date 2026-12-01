# Release day, 0.3.8 (Windows, macOS, Linux): steps

Written on Nov 28, 2026 from `release-day-0.3.7.md` (the pattern; its steps apply with 0.3.8). "[M]" = only the maintainer does this (push, tag, sign, notarize, publish, accounts). "[A]" = an agent can do it from this file. Text: `release-0.3.8-github-text.md`.

## State on Nov 28, 2026 (nothing is pushed)

- Everything is on local `main` (65+ commits above the public head). Version bumped to 0.3.8 (`dc33dfb6`). **Push is the maintainer's** [M]: `git push public main`, wait for CI and the Security scan.
- macOS DMGs built by the maintainer on Nov 28 and checked: arm64 `5f44951a8e0929f3750257c854240b198bc647af731bdfd06184a3fe67c95a7a`, x86_64 `6abcf6fba8272c43b997d72a440390b1f55bbf7a0a05b52fba0c1b502880e8e4`; stapled, Gatekeeper accepts, app 0.3.8 with the right architecture. The app inside carries no stapled ticket (as the DMG is stapled).
- Full gate (Nov 30, tree of `4ed5e8ba`, the code of the release): fmt, clippy `-D warnings`, `cargo test --workspace --locked` and `cargo deny check` all passed (rc 0). The Nov 28 run had one flaky `cm-i18n` test, fixed in `43f3da1f`. The Trivy secret scan runs in CI (Security scan).
- Windows: lab build regression run first (CI package is not available before the push); repeat on the CI package after the push.

## Steps

1. **[M] Push** `main` to `public`; wait for CI green and the Security scan.
2. **[A/M] Windows files:** GitHub "Windows package" workflow on the pushed code commit; `scripts/testlab/regress.sh windows --tier full --allow screen --package-run <run id> --commit <sha>` (standard and hardware as in 0.3.7).
3. **[A] macOS:** `scripts/testlab/regress.sh macos --installer <dmg> --tier standard` (and full, hardware) on the arm64 DMG; reports `L1-macos-0.3.8-dmg-<sha>-*`.
4. **[A/M] Linux:** `packaging/linux/release-build.sh` on the ThinkPad (x86_64) and the aarch64 VM; `check-package.sh`; `regress.sh linux`; **[M]** minisign the eight files.
5. **[A]** Stage the 25 files in `/Users/trungtran/release-0.3.8/upload/`; `scripts/check-release-assets.sh 0.3.8 <folder>`.
6. **[M]** `CLAUDE.md` ("0.3.8 is released"), `docs/project/status.md`, plan header; commit and push; `git tag -a v0.3.8 -m "CaptureMann 0.3.8"` on the docs commit and `git push public v0.3.8`.
7. **[A]** `packaging/windows/release-files.sh 0.3.8`; the asset check again.
8. **[M]** `gh release create v0.3.8 -R craft-mann/capturemann --draft --title "CaptureMann 0.3.8: long audio made safe, and a new audio editor" --notes-file <body>`; upload; check; publish.
9. **After:** done on Nov 30 and Dec 1, 2026: published (12:38 UTC), public asset check (25 names) and both DMG hashes against `SHA256SUMS.txt`, Homebrew cask (tap commit `d6038cd`, pushed through `gh api`), APT repository with 0.3.0 to 0.3.8 (signed in the aarch64 VM, `InRelease` checked from the public URL), the Vietnamese draft review (applied before the build). **Open:** winget, the plugin line, the re-baseline of the audio-gate speed margins on a quiet machine, the big disk cleanup.
