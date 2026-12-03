# QA 0.3.9: pass 3 and features 1 to 3 on a real recording (macOS, CLI/daemon)

Date: Dec 3, 2026. Build: `b999673a` debug `cm-daemon` / `capturemann`, private library (an APFS clone of the maintainer's recording; the original was not opened by anything). Maintainer consent for a real recording: Dec 3, 2026. Result: **PARTIAL** (agent path; no app window, nothing listened to). Counts and times only, no content.

Material: one 64 min audio recording, Vietnamese, 12,344 words, 976 caption lines, 5 speakers (876 speaker segments), 34 cuts already in its edit list, `medium` transcript.

## Pass 3: Find and replace with a long replacement (1.1, 1.3)
Whole-word replace of a 3-letter word (28 matches, diacritics) by a 62-character phrase:
- `lines_touched` 27 (lines changed, 1.3): the editor and the answer agree (lines 976 to 1013).
- Every new line starts on a transcript word (0 starts off a word before, 6 after the replace); the line length limit holds (12 lines over 84 characters before and after, the transcript's own, unchanged); word count unchanged (12,344).
- Pieces under 0.2 s: 1 before, 5 after; the 6 starts and 5 short pieces are the new words that have no transcript time (the fallback of Q3-1: character share inside the line).
- Speaker turns counted from the caption start against the speaker segments: 442 before, 452 after (+10 on a replacement that adds 37 lines). This is the known limit of 0.3.8 (a long replacement can change the turn count of an export); it is not new, and not worse than measured on public audio.
- Undo restores all 976 lines and the text exactly; redo gives the same text as the replace.

## Feature 1: Edit by transcript
- 6 words at about 20 min (51 s of silence before the first word): `removed_s` 0.95 for a word span of 0.91 s (lead 40 ms, no gap after); duration 3763.05 s.
- 4 words right after an existing cut: accepted, `changed`, a separate cut is added (34 to 36 cuts with the first); two undos return to the original 34.
- Not covered: listening, the window.

## Feature 3: chapters through 34 existing cuts
Markers at 300, 1500, 3000, 3600 s: chapters at 296.4, 1462.3, 2935.1, 3527.8 s, equal to the markers minus the cut time before them (0.07 s offset on the first is the recording's 72 ms trim). A first chapter from 0 carries the recording title. The export took 146 s (two-pass loudness) for 3764 s of audio.

## New finding
- **Q-4 (low): the M4A default level misses its target on quiet speech.** Target -16 LUFS, the file measures -17.1 (independent ebur128; the answer says -17.2 after the Q-1 fix, the value it measured). The recording is very quiet (about -42 LUFS in the first ten minutes), so the +25 dB gain meets the -1.5 dBTP ceiling and `loudnorm` runs dynamic instead of linear. Within a podcast player's tolerance, but not "-16". A limiter before `loudnorm` or a gain cap with a message are options; a suspicion, no control test yet. Decision for the maintainer: leave it as a note, or fix in 0.3.9.

## Not done on this recording
Clear voice and its 1 h timing (after 19:00, heavy), speaker export compare in Word-style and SRT, the window, translations. The clone stays in the scratchpad until the Clear voice run, then it is deleted.

## Clear voice on the 64 min recording (Dec 3, same machine, load average about 3 from other work)
- With `--loudness podcast`: 383 s wall (two loudness passes and the clean-up), 3764.0 s of audio, same length as the plain export, answer `loudness_lufs -17.0`, 34.5 MB.
- With `--loudness off`: 259 s wall (14.5 x real time); the daemon peaked at **838 MB** resident (the clean-up works in 2-minute pieces; the plain export of the same file took 146 s).
- The private clone and every export of it were deleted after this run (consent: text report only).
