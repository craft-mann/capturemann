# Quick Capture bar placement on GNOME Wayland, ThinkPad T490 (Nov 28, 2026): PARTIAL

Machine: ThinkPad T490, Ubuntu 24.04, GNOME 46 Wayland (switched with `scripts/testlab/rec-session.sh wayland`; the first restart came up on X11, the second on Wayland), one built-in display 1920x1080, scale 1.0. Build: Linux x86_64 tarball from `b56b7677` (lab build), private config, library and socket under `~/lab/wl` (removed afterwards).

Steps: started `cm-desktop`, clicked "Quick Capture..." in the app, took a screenshot of the display with `capturemann capture screenshot --display 1` (GNOME's own screenshot service refuses callers; the app's portal path worked and shows the bar).

## Result

- The bar opened ("quick_capture window opened" in the app log) and is complete and usable-looking: kind, target, options and the Capture button visible.
- **It opens at the top-left of the display area, over the main window (bar's left edge at x about 117, top at y about 83), not centred.** GNOME Wayland lets a program place nothing, so the "centred" rule of `place.rs` cannot take effect there.
- This is the behaviour the spec already names (`specs/features/21-quick-capture.md`, Linux limits and AC12; release text 0.3.7: "On a Wayland session the bar opens at the top-left because a program cannot place itself there"). Plan item 1.2 is therefore **answered, not fixed**: nothing in the portal or the compositor lets the app place the bar.

## Not run

The after-capture bar on Wayland (it needs a click-driven capture from the bar); a second monitor; KDE; other Wayland compositors; HiDPI scale.
