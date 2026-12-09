# AGT-1.AC7 report: a `.deb` upgrade or removal under a running background service

- **Date:** 2026-12-09
- **Who:** Claude (scripted over ssh; `sudo dpkg`; private library, config folder and socket in a throw-away folder; no recording)
- **Machine:** ThinkPad T490, Ubuntu 24.04; nothing of CaptureMann was installed before; the package was purged at the end
- **Build:** the 0.4.0 release package `157eca1d` (x86_64 `.deb`); the public 0.3.9 `.deb`

| Case | Result |
| --- | --- |
| 0.3.9 installed, its `cm-daemon` running, then `dpkg -i` 0.4.0 | PASS: the last lines of the upgrade say "CaptureMann is still running the previous version (cm-daemon). A background cm-daemon stops by itself within a minute once it is idle; quit and reopen the app to use this version." The 0.3.9 daemon stayed up after 40 s, as expected: it has no check of its own (the check is new in 0.4.0) |
| 0.4.0 installed, its `cm-daemon` running, then `dpkg -i` the same 0.4.0 package again | the daemon stayed up for 120 s. This is the rule, not a defect: the check compares the program file's size and modified time, which a reinstall of the same version does not change |
| 0.4.0 installed, its `cm-daemon` running, then a different version (the 0.3.9 `.deb`) replaced the files | PASS: the daemon was gone after 25 s and logged "cm-daemon was replaced or removed (an upgrade or uninstall); leaving so the next start uses the new version" |
| 0.4.0 installed, its `cm-daemon` running, then `dpkg -r` | PASS: the daemon was gone within 10 s; the removal output carried the same note; the library folder was untouched |

Not run: a recording or a job running during the upgrade (the idle rule is covered by the unit tests only), `install.sh`, an upgrade through apt, the aarch64 package, a graphical session with the app open.

PARTIAL: one machine, one system.
