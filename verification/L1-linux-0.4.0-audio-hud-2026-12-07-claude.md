# VOC-3 / REC-5 report: the floating bar for audio recordings on Linux

- **Date:** 2026-12-07
- **Who:** Claude (injected pointer and keyboard input, screenshots)
- **Machine:** ThinkPad T490, Ubuntu 24.04, GNOME 46, one 1920x1080 display; X11 session and Wayland session
- **Build:** `4e860f99`, debug, `--no-default-features` (no speaker engine)
- **Audio:** synthetic speech played into a virtual microphone; speech model `base` on the CPU

## Steps

| Step | X11 | Wayland |
| --- | --- | --- |
| Audio recording shows the floating bar with Live, no banner | PASS | PASS (top-left) |
| Live opens the panel; lines appear | PASS (above the bar) | PASS (below the bar) |
| Panel near the top edge opens below | PASS | not applicable (always below) |
| Drag the bar | PASS | PASS |
| Click a line adds one marker at its time | PASS (19.215 s) | not run |
| Collapse and expand | PASS | not run |
| Stop closes the bar | PASS | PASS (the bar's Stop button) |
| Countdown floats | PASS (screen centre) | PASS (top-left) |
| Another window clicked | not run | the bar is covered; with Always on Top (Alt+Space) it stays in front |
| A screen recording still uses the banner, no bar | PASS | not run |

## Problems found

- The hint under the countdown ("Click, then Space skips · Esc cancels") is cut at both ends: the
  window is 176 px wide. Not from this change; the code is shared with macOS and Windows.
  **Fixed** in `81de1851` (window 340 px, disc still centred): the full line was seen on the same
  laptop under X11; not seen on Wayland, macOS or Windows.
- "The microphone has delivered only silence" stayed on the bar after speech had been heard from the
  virtual microphone. Not investigated.
- The live reader left phrases out (debug build, CPU). No latency or CPU numbers were taken.

## Verdict

PARTIAL: a debug build, synthetic audio, no real microphone, no second display.
