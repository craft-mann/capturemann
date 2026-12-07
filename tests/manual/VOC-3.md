# VOC-3 Live transcript while recording: manual check (0.4.0, Preview)

Not run yet. It records your microphone: use a private library
(`CAPTUREMANN_LIBRARY`, `CAPTUREMANN_CONFIG_DIR`, `CAPTUREMANN_SOCKET`), keep takes short and
delete them afterwards. Needs the `base` (or `small`) speech model installed. Design: boards L1 to L3
of "0.4.0 Live meetings".

## Steps and pass criteria

1. Fresh settings. Record audio. **Pass:** no Live button, no panel (AC6).
2. Settings → AI models → turn **Live transcript** on. **Pass:** the switch in the audio Record
   sheet shows on too.
3. Start an audio recording. **Pass:** a **Live** button sits after Marker; the bar is still wholly on
   screen; nothing else moved.
4. Press Live. **Pass:** the panel opens above the bar, "Listening…", "Microphone only", the
   Preview tag and Send feedback; the bar did not move.
5. Say three short sentences with a pause after each. **Pass:** each line appears within 3 s of its
   pause (time it with a second device; AC1) and the time beside it matches the timer.
6. Talk without a pause for 30 s. **Pass:** lines arrive at most every 10 s; the text of a line is
   cut with an ellipsis rather than wrapping out of the panel.
7. Click a line, then press **Undo** on it. Click another and leave it. Stop. **Pass:** the recording
   has exactly one marker from the panel, at that line's time (AC5).
8. **Pass:** after Stop the normal transcript appears and does not keep the live text (AC4).
9. Stay silent for one minute with the panel open. **Pass:** no new lines, nothing invented (AC8).
10. Drag the bar to the top edge, open the panel. **Pass:** it opens below the bar. Close it; the bar
    is where it was. Collapse the bar with the panel open: the panel goes.
11. Unplug a laptop and start a recording. **Pass:** the panel opens by itself and asks;
    **Wait until Stop** leaves the recording running with no lines (AC7). Next recording asks again.
12. Remove the `base` and `small` models, record. **Pass:** the panel says it needs one and **Open
    AI models** opens that page.
13. Keyboard: Tab reaches Live, the lines and the buttons after a click on the bar; a screen reader
    names each line "Add a marker at mm:ss" (AC9).
    Linux Wayland: the bar opens top-left, the panel always opens **below** it, and Alt+Space on
    the bar offers Always on Top.
14. Vietnamese language: no clipped label in the bar or the panel.
15. A 20-minute recording with the panel on: note the CPU share of the app and the dropped count
    (AC2, AC3); compare `mic.wav` length with the timer.

Store the result in `verification/` with the machine, the model and the numbers.
