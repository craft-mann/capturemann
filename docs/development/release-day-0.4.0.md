# Release day, 0.4.0 (Windows, macOS, Linux): steps

Written on Dec 14, 2026 from `release-day-0.3.8.md` (the pattern). "[M]" = only the maintainer does this (push, tag, sign, notarize, publish, accounts). "[A]" = an agent can do it from this file. Text: `release-0.4.0-github-text.md`. Plan and board: `specs/plans/release-0.4.0-plan.md`, `release-0.4.0-status.md`.

## State on Dec 14, 2026

- **Code frozen at `e987558d`** (pushed, CI and Security scan green). Commits after it change only documents, reports and the test example `cm-audio/examples/mic_hold.rs`.
- **Full gate ran once on that code:** fmt, clippy `-D warnings`, `cargo test --workspace --locked` (5,797 passed, 0 failed, 67 ignored), `cargo deny check` and Trivy (no HIGH or CRITICAL, no secret).
- **Windows files:** GitHub "Windows package" run 49199946911 on `e987558d` (`capturemann-0.4.0-windows-x64-setup.exe` SHA-256 `59e451b6bccc..9bec`). Regression, install over 0.3.9, soak and meeting-notice reports are in `verification/`.
- **Linux files:** GitHub "Linux package" run 49207025129 on `e987558d` (artifacts `capturemann-linux-x86_64` and `capturemann-linux-aarch64`: tarball and `.deb` each with `.sha256`). These are the files that were tested (x86_64 on the ThinkPad with the `.deb` installed, aarch64 in the VM). They are not signed yet.
- **macOS:** the DMGs do not exist yet. The macOS regression ran on the development bundle only.

## Steps

1. **[M] Build the macOS DMGs** from the code of `e987558d` (`make release`-style, signed with Developer ID, notarized, stapled; arm64 and x86_64); tell me when they are in place and which folder.
2. **[A] macOS regression on the DMGs' own app:** `scripts/testlab/regress.sh macos --installer <dmg> --tier full --allow screen --commit e987558d` (Mac unlocked and awake), reports `L1-macos-0.4.0-dmg-*`; `scripts/verify-release.sh` style checks on both DMGs (signature, notarization, stapling, version).
3. **[M] Sign the Linux files** with minisign (eight `.minisig` files: tarball, `.deb` and their `.sha256`, both architectures) as in `docs/development/linux-apt.md`; give me the folder.
4. **[A] Stage the 25 files** in `/Users/trungtran/release-0.4.0/upload/` (DMGs, Windows zip and setup from run 49199946911 with `packaging/windows/release-files.sh`, Linux files with signatures, `SHA256SUMS.txt`); `scripts/check-release-assets.sh 0.4.0 <folder>`.
5. **[A] Last text pass:** the release text has no `[PENDING]` left except what step 2 adds (the macOS DMG report row); CHANGELOG dated; `CLAUDE.md` ("0.4.0 is released"), `docs/project/status.md`, plan header; commit.
6. **[M] Push** `main`; wait for CI and the Security scan; `git tag -a v0.4.0 -m "CaptureMann 0.4.0"` on the docs commit and `git push public v0.4.0`.
7. **[M]** `gh release create v0.4.0 -R craft-mann/capturemann --draft --title "CaptureMann 0.4.0: meetings: live transcript, one app's audio and a notice when a call starts" --notes-file <body>`; upload the 25 files; check with `scripts/check-release-assets.sh 0.4.0 --github craft-mann/capturemann`; publish (full release, not a pre-release).
8. **After [A/M]:** Homebrew cask (tap commit, push through `gh api`), APT repository with the 0.4.0 `.deb` files (signed in the aarch64 VM), winget, public asset check and DMG hashes against `SHA256SUMS.txt`.

## Open after the release

The winget packages, the APT repository update with 0.4.0, the plugin line, the audio-gate speed margins (E6: three runs on a quiet M4 Pro on Dec 14; the new baseline is stored only if it is better than the 0.3.9 one), live transcript delay tuning, echo removal (measured twice, no-go), GPU transcription (backlog), the 0.4.1 plan (Ask your recordings).
