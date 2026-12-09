# VOC-3 report: live transcript timing and a noisy microphone on Linux

- **Date:** 2026-12-09
- **Who:** Claude (scripted: `cm-daemon` and CLI of the package, private library, no window)
- **Machine:** ThinkPad T490 (i5-8265U class, 8 threads, no GPU used), Ubuntu 24.04, X11 session
- **Build:** release package `157eca1d` x86_64 (0.4.0). Later commits changed tests, the Vietnamese catalogue and documents only.
- **Audio:** six synthetic English sentences 4 s apart, one 21 s stretch without a pause, then silence (60 s after a 5 s tail).
- **Measure:** delay = time `ai transcript --live` first showed the line, minus the time the sentence ended in the played file (polled about 4 times a second). CPU = daemon CPU time over wall time during the speech, in cores.

## Results

| Run | Delay after the pause | Pieces dropped | CPU (cores) | Lines during the silence |
| --- | --- | --- | --- | --- |
| `base`, virtual microphone (clean) | 6.9 to 8.1 s (six sentences) | 0 | 1.4 | none (digital silence) |
| `small`, virtual microphone (clean) | 24 to 38 s; three of the six sentences shown | 5 | 1.8 | none (digital silence) |
| `base`, built-in microphone, speech from the laptop's speakers | 6 to 13 s | 0 | 1.1 | 8 invented lines |

Text of `base` on the clean run matched the sentences apart from capitals and a comma.
The after-Stop transcript of the built-in microphone run (`base`) had 2 invented lines in the same silence; the clean runs had none.

## The built-in microphone

- As found, capture gain was +30 dB and internal mic boost +30 dB: the signal clipped constantly and the live lines were unrelated to the speech.
- For the run above: capture +20 dB, boost +10 dB, speaker volume 65 %. The noise floor was still about -23 dBFS, 91 % of it below 100 Hz, and speech was only a few dB above it.
- The live cutter calls a frame speech above `floor + 9 dB`, never more than -35 dBFS (`cm-ai/src/live_text.rs`, `THRESHOLD_DB`). On a separate capture of the same playback, every quiet frame was above -35 dBFS, also after high-pass filters of 80 to 300 Hz. So no pause was found: pieces were cut at the 10 s limit, sentences were split, and silence was sent to the model.
- The mixer settings were restored after the runs. Test libraries and audio were deleted.

## Verdict

- **VOC-3.AC1 (text within 3 s of the pause): FAIL** on this machine.
- **VOC-3.AC8 (nothing invented in silence): FAIL** with this microphone; not tested with a quiet real microphone.
- VOC-3.AC3 (pieces dropped and counted when behind): seen with `small`.
- PARTIAL overall: one machine, synthetic voice, no panel on screen, no person speaking, no battery or marker steps. macOS and Windows not run.
