# Release 0.3.8: status board (Nov 26, 2026)

Plan: `release-0.3.8-plan.md`. Updated as work lands; "done" means committed with tests or a stored report, not "verified" unless a report in `verification/` says so.

| Item | Part | State | Where |
| --- | --- | --- | --- |
| 1.4 `list_library` kind `guide` with status | Bugfix | Done: no code change was needed, tests added for the daemon, MCP and CLI | `6dee7e97` |
| 1.3 Long Shot first step (F-9) | Bugfix | Closed: first step joins, the overshoot of the second step is recovered by the scroll-back; a moderate-step try was reverted | `verification/QA-0.3.8-windows-long-shot-edge-2026-11-26-claude.md` |
| 1.3 Edge second tab (P-3) | Bugfix | Closed: 5 of 6 runs reached the end, the one stop came from Edge's own first-run pop-up | same report |
| 1.5 Long Shot HUD Stop and Esc hang (macOS, Chrome, Auto scroll) | Bugfix | Fixed (cause: the join search ignored Stop for minutes on a 4K window; now bounded and cancellable); verified by the maintainer by hand on Nov 28 | commit below |
| 1.6 Screenshot crop: Enter moved the crop, nothing looked cropped | Bugfix | Fixed in code with a test; in the dev bundle of Nov 26 15:30; verified by the maintainer on Nov 28 | |
| 1.2 Wayland placement | Bugfix | Answered, not fixed: on GNOME Wayland the bar opens at the top-left (a program cannot place itself there); matches the spec and the 0.3.7 release text; after-capture bar not run | `verification/L1-linux-0.3.8-wayland-quick-capture-placement-2026-11-28-claude.md` |
| A3 hallucination rule (D4) | Bugfix | Done and merged under the ship rule: level-only rule AC17 for every language, Silero X not measured; invented words per hour en 178 to 30, vi 1823 to 648; gate PASS; music beds still leak (known limit) | `a1e1b14b` |
| Last word of a piece | Bugfix | Windows done: 39 min real speech, 5314 words, 0 with end <= start (`verification/L1-windows-0.3.8-last-word-2026-11-27-claude.md`); Linux done too (5321 words, 0 defects, `verification/L1-linux-0.3.8-last-word-2026-11-28-claude.md`); macOS not run | |
| A1 windowed audio | Feature | Done and merged, **clear under the ship rule** (Nov 27): Medium 4 h peak 5.73 to 2.43 GB, DER better (4 h 11.33 to 9.51; 1 h 10.07 to 9.45), WER unchanged; Large v3 1 h WER 28.15 to 28.43 (within 0.5) after the repeated-share check for looping pieces (≥10 % of 8-word groups repeated; offset table in the report); Large v3 cannot be under 3 GB (model 3.1 GB); default `CM_AUDIO_JOBS=1` kept (1 h 688 s to 607 s). Limits: check validated on English only; one omission (`day3` at +80 ms) not caught; no Windows, Linux or 16 GB run | `2f7b9d17`, `verification/benchmarks/windowed-audio-0.3.8-2026-11-26.md` |
| A6 audio editor AU-1 to AU-8 | Feature | Built and merged, tested with fakes; seen by the maintainer on Nov 27 ("look good so far"): flat A1 structure, 330 px panel with Speakers and Minutes tabs, speaker cards and markers, Save as and ⋯ drop-downs, misheard words (wavy amber line, not dotted: gpui has no dotted underline), find and replace, Suggest title, per-word keyboard access, pause bar per A3; three new tools (`fix_transcript_words`, `replace_in_transcript`, `suggest_title`): **93 MCP tools** (CLAUDE.md to update at release); open: lane label column 100 px (board 118) and ruler 24 px (board 14) shared with the video timeline, Markers lane kept, drop-downs and positions unchecked by eye | `5deeec11`, `787e66b2`, `8938a899` |
| A2 audio quality gate | Others | Done: runner, sets, `cm-regress --tier audio`, margins from three runs, baseline report (D4 measured: Vietnamese probes 900 to 2940 invented words per hour); speed margins wide (busy machine), to re-baseline quiet | `dce6ce85` |
| A4 spec hygiene | Others | Done | `b1db1b2c` |
| A5 live-mode hardware gate | Others | Linux run done, **Stop-to-ready not met** with large-v3-turbo on the T490 (not ready after 3640 s in both runs; live starts at minute 10 and cannot catch up at 0.25x real time); recording clean (0 gaps, 0 resyncs, 0 drops, drift 8 ppm); run on the 0.3.7 package; accepted by the maintainer on Nov 28 as a known limit of slow CPUs (no retest with small); Windows not run, macOS approved | `verification/L1-linux-0.3.8-a5-live-mode-2026-11-27-claude.md` |
| 3e Vietnamese strings | Others | Done: 16 translated as drafts, 100 % (391 drafts), review list `locales/vi-review-0.3.8.md` | `189c82cd` |
| 3f `cm-regress` baselines | Others | Done: `installer.silent` baseline, macOS Screen Recording skip | `cd679bfe` |
| 3g APT listing | Others | Done: `linux-apt.md` says why both architectures are listed | `a6d09967` |
| 3g winget | Others | Open: account matter | |
| 3g DMG public check | Others | Open: after the build | |
