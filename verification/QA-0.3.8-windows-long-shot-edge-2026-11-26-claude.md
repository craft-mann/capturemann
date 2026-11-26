# QA 0.3.8, Windows 11, Long Shot of Edge with a second tab (PARTIAL)

- **Date:** 2026-11-26, about 13:30 to 14:10 local. **Who:** Claude (QA agent), driven from the Mac; the maintainer was at the laptop and approved the on-screen dialog of each Auto scroll run.
- **Machine:** ThinkPad T490, Windows 11 Pro, one internal display 1920x1080 at 150 % (DPI 144), user `trung` on the console.
- **Build under test:** the lab build of Nov 24 in `C:\wt\target\release` (`cm-desktop.exe` 21:43, `capturemann.exe` 21:18; the commit is not recorded on the laptop; the Long Shot code of `main` was unchanged after it). Not the shipping package.
- **Method:** `C:\lab\lsw.ps1` (and the copies `lsw4.ps1`, `lsw5.ps1`) started the app in the console session, opened a fresh Edge profile maximised with `about:blank` and the fixture page `C:\lab\long-page.html` in a second tab, and ran `capturemann --json capture screenshot --long --window "Long Shot test page"` (Auto scroll). `CM_LONG_SHOT_DEBUG_DIR` and `CM_LONG_SHOT_TRACE_DIR` were set; a sampler (`sampler.ps1`) logged the visible big windows and one screen pixel every 0.7 s. Isolated library, config and socket under `C:\lab\q3`, `q4`, `q5`.

## Results

| Item | Result | What I saw |
| --- | --- | --- |
| P-3: maximised Edge, second tab, Auto scroll | 5 of 6 runs `reached_end`; 1 run `no_overlap` (explained) | The five runs gave 7 to 10 frames, `restored: true`, page offset 3540 px. The sixth (`q4` run 1): 7 frames, then `no_overlap` "a fixed header or footer changed between two parts", `restored: false`. Every traced frame of that run was dimmed (mean grey 96 against 240); the last frame was not. In batch `q5` the sampler shows the cause of such a dim: an Edge window of 786x546 at 567,116 (a first-run pop-up of the fresh profile) over the browser for about 3 s, then gone. It is not a CaptureMann window. Stopping with the reason and keeping the 7 frames is the designed result when the page changes under the run. |
| F-9: first step | Not lost; the second step overshoots and is recovered | In all three runs of `q5` the first step (302 px asked, 453 px moved) joined. The next step (466 px asked, 699 expected) moved the page about 831 px: `NoOverlap` once (43 overlap lines, 27 of 27 compared lines differ), then "scrolled back by 233 (retry 1)" joined, then the learned smaller steps (176 to 230 px asked) joined to the end. No row is missing in the stitched image (checked by eye in the 0.3.7 retest and in the `q3` run). Cost: one scroll-back per run. |

## Not changed, and why

A try to make the second step a moderate probe (55 % of the content instead of 80 %) failed two existing tests on pages of repeating content (`ls_flaky_repeated_paragraphs_join_by_the_expected_step`, `cap_6_terminal_lines_that_differ_in_a_few_pixels_do_not_stop_the_join`: `no_overlap`): a smaller step leaves more overlap, and on repeating content more equally good shifts. It was reverted. The scroll-back recovery stays; `lsreal_a_first_step_that_overshoots_is_scrolled_back_and_joined` covers it.

## Not run

Edge with a profile that has finished its first run (no pop-up), other browsers on Windows, a second monitor, mixed DPI, Windows 10.
