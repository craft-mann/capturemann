# VOC-3 report: live transcript with a real voice on Windows

- **Date:** 2026-12-11
- **Who:** Claude (scripted: `cm-daemon` and CLI of the package, private library, no window); the maintainer read the sentences
- **Machine:** ThinkPad T490 (Intel UHD 620, no GPU used), Windows 11 Pro 10.0.26300
- **Build:** CI "Windows package" of `5ad4b779` (0.4.0), installed by the regression run of the same day it was built
- **Audio:** the built-in microphone at 100 % input volume (set by the maintainer), a person counting to ten and reading six English sentences about 4 s apart
- **Measure:** delay = time `ai transcript --live` first showed the line (polled about 4 times a second, plus the 2 s between record start and the first poll) minus the line's end time in the recording. One run with `base`.

## Results

| Sentence | Live line | Delay | After Stop |
| --- | --- | --- | --- |
| 1. The release meeting starts on Monday at nine o'clock. | right ("9") | 6.9 s | right |
| 2. Please send the budget report to the finance team. | "budget's" | 9.8 s | "budget's" |
| 3. We tested the recorder on three different computers. | "test" | 11.6 s | "test" |
| 4. The next version adds a live transcript of the meeting. | **missing** (1 piece dropped) | not shown | "next person adds" |
| 5. Remember to charge the laptop before the demonstration. | "change" | 8.5 s | "change" |
| 6. Our customer asked for a shorter summary of the call. | "short summary of the code" | 10.6 s | "sort, similar, of the code" |

- The counting at the start appeared as three lines.
- One line ("Ha!") appeared after the last sentence, where the script was quiet; whether there was a sound then is not known.
- CPU: about 1.65 cores while speaking. Transcript after Stop (`base`, about 100 s of audio): 17 s.
- Input at 100 % clipped (289 clip events); the room floor measured about -46 dBFS. Word errors may come partly from the clipping; this was not tested.

Two earlier runs the same day are not counted: in one the microphone picked up almost nothing (about -65 dBFS) and invented lines appeared; in the other the sentences were not read.

## Verdict

PARTIAL. **VOC-3.AC1 (text within 3 s of the pause): FAIL** (7 to 12 s). The live transcript shows what was said with some word errors. Not run: `small`, a lower input volume, the app's panel (CLI only), macOS.

The recordings were deleted by the script.
