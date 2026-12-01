# Last-word check on macOS, M4 Pro (Dec 1, 2026): PASS

Build: dev build of `2b38e8c3` (daemon 0.3.8 string, version not raised yet), Metal, model `medium`, English, private library under `~/cm-audio-gate-data/runs-0.3.9/lastword`. Input: the same 39-minute public English speech file as the Windows and Linux runs (`long.wav`, 2354.6 s). The Mac was loaded by other jobs during the run.

| Check | Result |
| --- | --- |
| Words | 5361 |
| Words with end <= start or start before the previous word | **0** |
| End of the last word | 2354.595 s (the end of the file) |
| Transcribe time | 124.6 s |
| Crash or abort | none |

Windows gave 5314 and Linux 5321 words with 0 defects (`L1-*-0.3.8-last-word-*`). Limits: one file, English, medium model, dev build, not the release file.
