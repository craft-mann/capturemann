# VOC-3 report: live transcript with a real voice on macOS

- **Date:** 2026-12-11
- **Who:** Claude (scripted: a private instance of the dev bundle app, private library and settings, CLI); the maintainer read the sentences
- **Machine:** Apple M4 Pro, macOS 26.6.2
- **Build:** `CaptureMann-dev.app` built Dec 8 16:53 (0.4.0); the live transcript code did not change after it
- **Audio:** the Mac's default microphone, six English sentences about 4 s apart
- **Measure:** delay = time `ai transcript --live` first showed the line (polled about 4 times a second, plus the 2 s between record start and the first poll) minus the line's end time in the recording. One run with `base`.

## Results

| Sentence | Live line | Delay | After Stop |
| --- | --- | --- | --- |
| 1. The release meeting starts on Monday at nine o'clock. | right ("9") | 1.6 s | "meetings start" |
| 2. Please send the budget report to the finance team. | **missing** (0 pieces counted as dropped; cause not established) | not shown | "budget's" |
| 3. We tested the recorder on three different computers. | "their recorder on three different computers" (start lost) | 3.2 s | "We test their recorder" |
| 4. The next version adds a live transcript of the meeting. | two lines, "person" for "version" | 1.0 and 4.4 s | "person" |
| 5. Remember to charge the laptop before the demonstration. | "check" | 0.8 s | "track" |
| 6. Our customer asked for a shorter summary of the call. | "a softer samurai of the coal" | 1.4 s | "a software semi-ribe of the call" |

- Input level at the end: -48 dBFS RMS, no clipping. The room was not measured.
- Transcript after Stop (`base`): 0.8 s. It ends with an extra line "person".

## Verdict

PARTIAL. **VOC-3.AC1 (text within 3 s of the pause): not met on every line** (0.8 to 4.4 s; 4 of 6 lines within 3 s). One sentence of six never appeared live. Word accuracy was weak, sentence 6 especially, both live and after Stop. Not run: `small`, the app's panel (CLI only), another microphone.

The recording and the private library were deleted by the script.
