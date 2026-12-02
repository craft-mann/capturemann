# VOC-4: Clear voice on export (0.3.9)

Covers VOC-2.AC27 to AC29. Needs the microphone track of a real recording (use a recording you already have; do not record anything for this) and a pair of headphones. About 15 minutes. Nothing here records the screen, the camera or the microphone.

## Setup
- A build with the speaker engine and `Resources/Models/speaker/dpdfnet2.onnx` (the bundle made by `make sherpa` and `make bundle`), or `CM_ENHANCE_MODEL=<dpdfnet2.onnx>` for a development build.
- A recording with a microphone track that has some noise: a fan, a room with echo, a keyboard. Two to five minutes is enough.

## Steps
1. Open the recording in the audio editor and press **Export audio**. Expect a **Clear voice** row with a switch (off) and the loudness choice **Off / −16 LUFS podcast / −23 LUFS broadcast** (M4A: podcast selected).
2. Choose **Mic only**, leave Clear voice off, loudness **Off**, and export (M4A). Keep the file as `plain`.
3. Turn **Clear voice** on, same choices, export again. Expect the progress to run to the end (the first half is the cleaning) and a toast with the file. Keep it as `clear`.
4. Listen to both with headphones. Pass: the voice in `clear` is the same words at the same times (no shift against `plain`), with the background noise and room sound clearly lower; no words missing, no robotic or watery voice on normal speech. Note: the sound is the speech band of a 16 kHz recording, a little duller on the top end than `plain`; that is expected (AC27).
5. Compare the lengths: they must be equal to the second (`plain` and `clear`).
6. Choose **Mix** with Clear voice on and a recording that has a system track: expect your voice cleaned and the other people's audio as it was.
7. Choose **System only**: the Clear voice switch must be off and say it needs the microphone.
8. Export with **−16 LUFS podcast** and then **−23 LUFS broadcast**: the second is quieter by about 7 LU (check in a loudness meter or with `ffmpeg -i file -af ebur128 -f null -`).
9. Start a Clear voice export of a long recording and cancel it half-way: no file is left in the recording's `exports/` folder and no `cm-clear-voice-*` folder in the temporary folder.
10. Command line: `capturemann export <id> --audio --tracks mic --clear-voice --loudness podcast --wait` gives the same file as step 3. `capturemann export <id> --audio --tracks system --clear-voice` is refused naming `clear_voice`.
11. Open the recording: the transcript, the speakers and the playback sound are unchanged (Clear voice never touches them).
12. Without the model (rename `dpdfnet2.onnx` away, or run a build without the speaker engine): the export with Clear voice is refused with a clear message, and no unenhanced file is made.

## Report
Store the result in `verification/` (template in its README): the recording (length only), the build, each step PASS or FAIL, and for step 4 what the listener heard. Say "verified" only with that report.
