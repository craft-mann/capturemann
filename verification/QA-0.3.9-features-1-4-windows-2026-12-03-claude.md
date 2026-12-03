# QA 0.3.9: edit by transcript, Clear voice, M4A chapters, action items out (Windows 11, CLI/daemon)

Date: Dec 3, 2026. Build: `2c645f18` source (pushed to the lab as a patch on the lab tree `C:\wt\m39`), release `cm-daemon` and `capturemann` built on the lab (`cargo build --release -p cm-daemon -p cm-cli`, sherpa-onnx v2.0.1 MD libraries from `packaging/sherpa/fetch-windows.ps1`, 12 min 51 s). Machine: ThinkPad T490, Intel i7-8665U, Windows 11 (build 26100), High performance power scheme, on mains. Daemon started through `schtasks` (private library, config dir and pipe `cmq39`, `CM_FFMPEG` = the lab's bundled FFmpeg, see 3). Result: **PARTIAL** (agent path and exported files only; nothing in the app window, nothing played by ear).

Material: the first 150 s of the public AMI IS1009b meeting (mono 16 kHz), imported with `capturemann import clip.wav --transcribe --wait`, transcribed with **`small`** (385 words; `medium` was started first and cancelled at 15 % after 11 min with "about 50 min left"; `small` took 692 s for 150 s of audio, 4.6x real time, which is the speed of this laptop, not a finding). No sensors, no personal recordings. The lab had `medium` only; `small` was downloaded from the pinned URL and its SHA-256 matched the catalogue (the daemon cannot download without a confirmer, `user_declined` / `no_confirmer`, which is expected headless).

## 1. Edit by transcript (`ai captions cut`)
- Cut 59.14 to 59.84 s (4 words, "What about the electronics?"): range 59.1 to 60.7 s, `removed_s` 1.6, duration 150 to 148.4 s, `can_undo` true.
- Export (M4A, loudness off): 148.4 s. Compared with the master after decoding to 16 kHz mono: before the cut at lag 0 the relative squared error is 0.22 %; after the cut the master shifted by 1.6 s at lag 0 gives 0.09 % (lags of plus or minus 1 sample 12 %, 2 samples 34 %, no shift 197 %), so the join is sample exact and the rest of the audio is intact.
- Same cut again: `changed:false`, no new revision. An overlapping cut (59.84 to 60.82) merges into one range 59.1 to 60.96 s (148.14 s). Undo, undo, redo give 150, (nothing more to undo), 148.4 s; `edit restore 59.1-60.7` gives 150 s and an undo gives 148.4 s again.
- Errors: `to` before `from` gives `invalid_input` ("to: must not be before `from`"); a range where no word starts (2.5 to 3.0 s, and 200 to 210 s) gives `invalid_input` "no word ... starts between"; an unknown id gives `not_found`. A 0.05 to 140 s cut removes 357 words, leaves 9.9 s, one undo restores it.
- Daemon restart (`schtasks /End`, process killed, started again): the cut and the undo/redo history are still there (undo gave 150 s, redo 148.4 s).
- Not covered: the word selection, Cut bar and strike-through in the window (AU-9), listening to the join.

## 2. Clear voice (export audio)
- Model `dpdfnet2.onnx` copied to `C:\lab\dpdfnet2.onnx` (SHA-256 equal to the Mac file), found through `CM_ENHANCE_MODEL`. Without the variable the answer is `not_found` with the reinstall text (a cargo build has no bundled model).
- Time for a 148.4 s export: plain 8 to 9 s, with Clear voice 36 to 47 s (3.2 to 4.1x faster than real time; macOS needed 10 s for the cleaning, so about 4x slower here). Duration 148.4 s in every variant, M4A and WAV.
- Loudness (ffmpeg ebur128 integrated, measured on the Mac on the pulled files) against the `loudness_lufs` in the answer, which is now the measured level:

| Export | measured | answer |
| --- | --- | --- |
| off | -19.9 | null (mode `off`) |
| podcast | -16.6 | -16.6 |
| broadcast | -23.0 | -23.0 |
| off + Clear voice | -20.2 | null |
| podcast + Clear voice | -16.6 | -16.6 |
| broadcast + Clear voice | -23.0 | -23.0 |

  The Q-1 fix holds on Windows (the job input still says -16.0 as the target, the result says -16.6, the true-peak ceiling effect on this clip).
- `--tracks system` with Clear voice is refused at once: `invalid_input`, "cleans the microphone, so it cannot be used with `tracks: system`".
- Not run: the word-difference check of a cleaned export (a transcript of the export would take about 12 min here; the macOS number was 5.4 % against 1.9 %), a listening test, 1 h timing.

## 3. Chapters in M4A
- Markers at 10, 59.9 (inside the cut), 90, 120 and 140 s were stored in `manifest.markers` (ticks 1200000, 7188000, 10800000, 14400000, 16800000) (the marker inside the cut is in the manifest; whether the export drops it was not checked, see below).
- **The exported M4A has no chapters at all** (ffprobe `chapters: []`), and the export reports success. Cause (from the code and one control test): `export_audio` drops the chapters without an error when the FFmpeg lacks the `ffmetadata` demuxer (`audio_export.rs`, "an older bundled FFmpeg without it exports without"). The lab's FFmpeg is `C:\wt\bundles\ffmpeg\ffmpeg.exe`, built Nov 13 (0.3.3 era, the one in the 0.3.8 package); `ffmpeg -f ffmetadata -i nul` says `Unknown input format: 'ffmetadata'`. The demuxer was added to `packaging/ffmpeg/build-windows.sh` in commit 8e52b1bd, so the FFmpeg of the 0.3.9 Windows package must be rebuilt (the CI cache key is the hash of that script, so a push rebuilds it; see Q-5).
- **Chapter timing, the dropped marker and the special-character titles were therefore not checked on Windows.** I downloaded a public LGPL FFmpeg build to try them with a full-featured FFmpeg; running that third-party binary was blocked by the session's permission classifier, so I stopped there and deleted the download. It would not have been the FFmpeg the product ships anyway.
- Quoting note (not a product finding): labels with a double quote lose it when passed through Windows PowerShell 5.1 to a native program (`Intro & "plan"` arrives as `Intro & plan`; the stored label with `\"` escapes was `Say "hi" & ; = # "`, the final backslash merged with the closing quote). The daemon stored what it received.

## 4. Action items out
- Not run. No text model is installed on the lab (only the speech models), so no report could be made; `ai report export ... --format tasks|ics` needs one. Not tried to download a text model (about 2 GB, and the daemon cannot confirm a download headless).

## Findings
- **Q-5 (medium, release):** the Windows FFmpeg that the lab and the 0.3.8 package carry has no `ffmetadata` demuxer, so on Windows 0.3.9 M4A exports silently have no chapters (graceful by design, but no warning to the user or in the answer). The release package must carry the FFmpeg rebuilt after 8e52b1bd, and the regression should have a case that reads chapters from a package export (`cm-regress`). Control test: unpack the final 0.3.9 Windows zip and run `ffmpeg -demuxers | find "ffmetadata"` and the export above.
- **Q-6 (low, design):** an M4A export that loses its chapters to an old FFmpeg says nothing: neither the job `result` nor the log has a field or line such as `chapters: dropped`. Suspected area: `cm-media` `audio_export.rs` around the `has_demuxer` check.
- **Q-9 (low, found on Linux, applies here too):** a marker label that ends in a backslash corrupts the M4A chapters (FFmpeg's ffmetadata reader treats `\\` plus the line break as a continuation and swallows the next chapter); see the Linux report. Not run on Windows (no FFmpeg with the demuxer).
- **Q-7 (note):** Clear voice cost on this laptop is about 4x the macOS time (36 to 47 s for 148 s, 3.2 to 4x faster than the clip); transcription with `small` is 4.6x slower than real time and `medium` about 12x (estimate, cancelled at 15 %). Not a defect; useful for the soak and gate speed plans.
- Observation (not a finding): `captions cut --from 0.05` reports `range` starting at tick 0 while the first word starts at 0.04 s, so the range edge is the start of that word (consistent with the macOS cut ranges).

## Not done
Chapter timing and title escaping with the product's FFmpeg, action items (no text model), the word-difference check of Clear voice, the app UI (AU-9, VOC-4 sheet, Vietnamese), 1 h Clear voice timing, `make licenses`.

Cleanup: the lab library, config dir, scheduled tasks and downloads of this run were removed; `C:\wt\m39` now holds `2c645f18` (a working tree with the patch applied, not committed there) and `C:\wt\target39` the release build.
