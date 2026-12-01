# Clear voice: speech enhancers against the word error of the gate sets (Dec 1, 2026)

Status: **PARTIAL.** 0.3.9 item 5.1. One machine (M4 Pro, 2 threads), `large-v3-turbo`, the gate sets (`vi_farfield` 3 clips, `vi_fleurs` 3, `vi_mix` 3, `en_primock` 4). Each clip was enhanced (`crates/cm-ai/examples/enhance_set.rs`, `crates/cm-ai/src/enhance.rs`, sherpa-onnx 2.0.1 offline speech denoiser, 16 kHz) and transcribed again with the app's own path (`gate_run --system asr`) against the same references. The ship rule of 5.1: word error of the enhanced audio within one point of the original.

Models (downloaded from the sherpa-onnx `speech-enhancement-models` release; SHA-256 in `~/cm-audio-gate-data/models-denoise`): GTCRN `gtcrn_simple.onnx` (0.5 MB, MIT), DPDFNet 2 `dpdfnet2.onnx` (10.2 MB, Apache-2.0), DPDFNet 4 `dpdfnet4.onnx` (11.7 MB, Apache-2.0). Licences read from the upstream repositories' GitHub metadata, not from the licence texts.

| Set | Original | GTCRN | DPDFNet 2 | DPDFNet 4 |
|---|---|---|---|---|
| vi_farfield | 25.78 % | 41.73 % (+15.95) | 26.25 % (+0.47) | 24.32 % (-1.46) |
| vi_fleurs | 13.42 % | 15.28 % (+1.86) | 13.82 % (+0.40) | 14.15 % (+0.73) |
| vi_mix | 17.70 % | 25.32 % (+7.61) | 19.76 % (+2.05) | 20.30 % (+2.60) |
| en_primock | 18.37 % | 17.90 % (-0.46) | 17.81 % (-0.56) | 17.67 % (-0.70) |

Speed (audio seconds per processing second, 2 threads): GTCRN 23 to 47x, DPDFNet 2 about 9x on the Vietnamese far-field set and 5 to 7x on the others, DPDFNet 4 5 to 6x (so one hour of audio takes about 10 minutes with DPDFNet 2).

## Reading

- **GTCRN is out**: it damages Vietnamese (+1.9 to +16 points).
- **DPDFNet 2** is within one point on three of four sets (+0.47, +0.40, -0.56) and **+2.05 on `vi_mix`**, the synthetic mixes of voices that overlap 30 % of the time: an enhancer built to keep one voice treats the second talker as noise. DPDFNet 4 is no better (+2.60 there).
- By the plan's rule (within one point on the sets) **neither passes strictly**; the failing set is the overlapping-talkers case, which is a property of enhancement, not of one language. Clear voice is applied to an export copy only, never to the transcript, so the damage is to the listener's copy of overlapping voices, not to the text. The rule is therefore for the maintainer to apply after listening: samples are in `~/cm-audio-gate-data/clear-voice-samples` (25 s of three public clips, original and the three models).
- Not measured: music or video call audio with system sound, 48 kHz model `dpdfnet2_48khz_hr` (10.6 MB, the natural one for exports at 48 kHz), loudness interaction, other languages, Windows and Linux speed.
