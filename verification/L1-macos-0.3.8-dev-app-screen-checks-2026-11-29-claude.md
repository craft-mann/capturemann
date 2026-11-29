# L1 macos 0.3.8: screen checks through the dev app (not the regression suite)

- **Date:** 2026-11-29. **Who:** Claude, with the maintainer's consent for a screen recording (screen only, no mic or camera).
- **Why this report exists:** `cm-regress --tier full --allow screen` on the 0.3.8 dev bundle skipped the 35 cases that need Screen Recording (`verification/L1-macos-0.3.8-regression-full-dev-bundle-dc33dfb6-2026-11-29-claude.md`): the suite starts the headless `cm-daemon` from Terminal, and `CGPreflightScreenCaptureAccess` from that shell returned false. The dev app itself has all five permissions (maintainer's screenshot of Settings > Permissions, 5 of 5).
- **Build:** `~/Applications/CaptureMann-dev.app`, version 0.3.8 (code of `dc33dfb6`), signed with the CaptureMann Local Dev identity. Launched with `open -n` on its own config, library and socket; the maintainer's dev app was not running; quit and deleted afterwards.
- **Method:** the `capturemann` CLI of that bundle against the app's own daemon. **This is not the suite**; it covers part of `targets.list`, `shot.display`, `shot.region`, `shot.invalid` and `rec.screen_cursor` by hand and does not replace a suite run.

| Check | Result |
|---|---|
| `targets` | PASS: 1 display (3024x1964, scale 2) and 24 windows listed |
| Display screenshot | PASS: PNG 3024x1964 |
| Region screenshot `100,100,400,300` | PASS: 400x300 |
| Bad display id 99 | PASS: error `not_found` |
| Screen recording 8.5 s with pause (4 s, pause 3 s, 4 s), default settings, `--fps 30` | PASS: no warnings; `screen.mp4` HEVC 3024x1964 at constant 30/1; duration 8.5 s; the manifest records one gap of 363,011 ticks (3.025 s) for the pause |

Images and recordings were not viewed and were deleted. Not run: the other suite cases that need Screen Recording (kill -9 recovery, minimum region, hotkey overlay, the confirmation tier and policy cases), cursor-track contents, encoder-unavailable wording.
