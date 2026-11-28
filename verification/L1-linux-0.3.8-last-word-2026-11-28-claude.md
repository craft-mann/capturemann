# Last-word check on Linux, ThinkPad T490 (Nov 28, 2026): PASS

Build: Linux x86_64 release tarball built on the laptop from `b56b7677` (the file name still says 0.3.7; the version number is not raised yet). Ubuntu 24.04, kernel 7.0.0-44, 8 CPUs, CPU only. Model `small` (ggml-small.bin), language English, private library and config under `~/lab/lw`, `CAPTUREMANN_SECRETS=file`. Script `scripts/`-free: `~/lab/lw_linux.sh` on the laptop.

Input: the same 39-minute public English speech file as the Windows run (`long.wav`).

| Check | Result |
| --- | --- |
| Words | 5321 |
| Words with end <= start | **0** |
| Transcript state | complete (`partial` false) |
| Transcribe time | 24 min 11 s (13:09:52 to 13:34:03) |
| Daemon memory | about 0.9 GB at the end |
| Crash or abort | none |

Windows gave 5314 words and 0 defects on the same file (`L1-windows-0.3.8-last-word-2026-11-27-claude.md`); the 7-word difference is normal between builds and platforms.

Limits: one file, one speaker style, English only; macOS not run; the tarball is a lab build, not the release file.
