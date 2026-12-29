# Release day, 0.4.1 (Windows, macOS, Linux): steps

Same as `release-day-0.4.0.md`; what changes is listed here. Draft, Dec 29, 2026.

- **Code:** the commit that carries the version bump and the final fixes; the Windows files come from the GitHub "Windows package" run on it (candidate run 52460947643 was on `7c200123`; rerun on the final commit unless the maintainer accepts the candidate, see the release text), the Linux files from the "Linux package" run or the lab build, the DMGs from the maintainer.
- **Gate:** fmt, clippy (stable and the newest stable), `cargo test --workspace`, `cargo deny check`, Trivy, once on the final tree.
- **Regression:** `cm-regress` full tier on Windows (CI package), Linux x86_64 and aarch64 (`.deb`), and the macOS DMG's own app (`scripts/testlab/regress.sh macos --installer <dmg>`).
- **Files:** 25 assets, `scripts/check-release-assets.sh 0.4.1 <folder>`; sign the Linux files with minisign; APT repository with the 0.4.1 `.deb` files; Homebrew cask to 0.4.1 (tap checkout `~/source/repos/homebrew-tap`, push through the GitHub API and check it there).
- **After publishing:** CHANGELOG `[Unreleased]` becomes `[0.4.1] - <date>`, `docs/project/status.md`, the CLAUDE.md state paragraph, the memory note of the release, the public assets and both DMG hashes checked.
