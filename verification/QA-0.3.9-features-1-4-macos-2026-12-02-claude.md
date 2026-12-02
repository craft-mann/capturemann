# QA 0.3.9: edit by transcript, Clear voice, M4A chapters, action items out (macOS, CLI/daemon)

Date: Dec 2, 2026. Build: `996a4ee7` debug `cm-daemon`/`capturemann` (dev app untouched; private library, config and socket). Result: **PARTIAL** (agent path and exported files only; nothing in the app window, nothing played by ear).

Material: 150 s of a public meeting (AMI IS1009b, English, `medium` model, 380 words) and a 40 s synthetic meeting (macOS `say`) with three spoken action items. No sensors, no personal recordings.

## 1. Edit by transcript (`ai captions cut`)
- Cut 59.52 to 60.2 s (4 words, "What about the electronics?"): range 59.52 to 60.84 s, removed 1.32 s, duration 150 to 148.68 s, one revision, `can_undo` true.
- Export: 148.68 s; before the cut the audio matches the master (AAC noise 4 %), after the cut it matches the master shifted by 1.32 s at lag 0 (3 %, lags of 1 sample 36 %). The rest of the audio is intact.
- Same cut again: `changed:false`, no new revision. Overlapping cut merges into one range. Undo, undo, redo give 148.68, 150, 148.68 s. `restore_segments` over the cut words brings them back. After a daemon restart the cuts and the undo history are still there. Transcript word count unchanged (380) throughout.
- Errors: `to` before `from` and a time with no word give `invalid_input` with a clear message; unknown id gives `not_found`. A 0.05 to 140 s cut removes 352 words, leaves 9.83 s, one undo restores it.
- Not covered: the word selection, Cut bar and strike-through in the window (AU-9, maintainer), listening to the join.

## 2. Clear voice (export audio)
- 148 s export: cleaning took 10 s (about 15x real time); same duration (148.0 s) with the cuts applied, M4A and WAV; chapters kept when combined with it.
- Loudness (ffmpeg ebur128, integrated): off -20.2, podcast -16.6, broadcast -23.0 LUFS. **Finding Q-1 (low):** podcast reports `loudness_lufs -16.0` but measures -16.6 on this clip, with and without Clear voice (so older than 5.1; true-peak limiter or measurement offset).
- `--tracks system` with Clear voice is refused (`invalid_input`). Without the model file the answer is `not_found` with the reinstall text (the debug daemon has no model; `CM_ENHANCE_MODEL` was set for the other runs).
- Words: transcribing the cleaned export gave 5.4 % difference from the original transcript against 1.9 % for the plain export (this meeting has overlapping voices; the benchmark found +2 points on such sets). Not a listening test.

## 3. Chapters in M4A
- Markers at 10, 59.9 (inside the cut), 90 and 140 s on a recording with a 2.0 s cut: chapters at 0 (first chapter named after the recording), 10, 88, 138 s; the marker inside the cut is dropped; duration 148.0 s.
- Titles with `& " ; = # \` come back exactly through ffprobe JSON. Same result with the system FFmpeg and with the bundled one (`packaging/ffmpeg/out`, 9.0.2). WAV has no chapters (expected).
- Not covered: a podcast app (Apple Podcasts, Overcast), a long recording.

## 4. Action items out
- 3 tasks from the synthetic meeting (`gemma-4-e2b`): Markdown checklist and `.ics` correct; `.ics` has CRLF, unique UIDs, `\,` escaping, `STATUS:NEEDS-ACTION`. `--times` adds citations to the checklist; the second export gets `(2)` instead of overwriting.
- A report with no tasks writes an empty VCALENDAR (valid, no warning). **Q-2 (low):** the `.ics` always carries the `[mm:ss]` citations in DESCRIPTION, although `--times` is off by default. **Q-3 (note):** due dates stay in the task text, no `DUE` property; "Linh" was heard as "Lin" and "next Monday"/"Friday December 11" were dropped by the model on two of three tasks (transcript and model quality, not the export).
- Not covered: importing the file into Calendar, Reminders, Outlook.

## Not done
Windows and Linux, the app UI (AU-9, VOC-4 sheet, Vietnamese), 1 h Clear voice timing, `make licenses`.

## Fixes after this run (Dec 2)
- **Q-1 fixed:** `export_audio` measures the written file and reports that level (`loudness_lufs`); the same clip now says -16.6 for podcast (was -16.0, a true-peak ceiling holds this clip below the target) and -23.0 for broadcast. Test: `cm-media` `audio_export` (answer within 0.3 LU of an independent measure).
- **Q-2 fixed:** the `.ics` carries the `[mm:ss]` citations only with `--times` / `include_times`, as the checklist does (0 citations without, 3 with, on the synthetic meeting); spec AI-9.AC12, CLI and MCP text, reference pages updated; test in `cm-ai` report tests.
- Q-3 stays: a `DUE` date is written when the due field is `YYYY-MM-DD`; the model here wrote dates in the task text. An empty calendar for a report with no tasks is by design (AC12).
