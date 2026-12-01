# WeSpeaker ResNet34-LM against CAM++ as the voice-print model (Dec 1, 2026)

Status: **PARTIAL.** One machine (M4 Pro), the 11 gate clips with reference turns (`en_primock` 4, `en_ami` 4, `vi_mix` 3; Vietnamese is synthetic), the speaker engine as the app runs it (`gate_run --system diar`, count unknown) with only the voice-print model and the clustering threshold changed (`GATE_EMBEDDING`, `GATE_THRESHOLD`).

Model: `wespeaker_en_voxceleb_resnet34_LM.onnx` from the sherpa-onnx `speaker-recongition-models` release (SHA-256 `e9848563da86f263117134dfd7ad63c92355b37de492b55e325400c9d9c39012`, 26.5 MB; WeSpeaker, trained on VoxCeleb, CC-BY-4.0 as the plan notes; the licence text was not re-read from the release page).

Metric: `der_lite` of `tests/tools/speaker_recluster_exp.py` (share of single-speaker reference speech frames, collar 0.25 s, with the wrong found speaker or none, after the best mapping), and the mean absolute speaker-count error.

| Voice-print model | Threshold | Error | Count error |
|---|---|---|---|
| CAM++ zh-en (shipped) | 1.0 | **19.2 %** | **0.36** |
| WeSpeaker LM | 0.3 | 42.8 % | 1.18 |
| WeSpeaker LM | 0.45 | 35.1 % | 0.91 |
| WeSpeaker LM | 0.6 | 33.9 % | 0.91 |
| WeSpeaker LM | 0.8 | 43.8 % | 1.36 |
| WeSpeaker LM | 1.0 | 43.9 % | 1.55 |

**Result: WeSpeaker is worse than CAM++ at every threshold tried (best 33.9 % against 19.2 %).** The shipped model stays. Not tried: other thresholds between the values above, `wespeaker_en_voxceleb_resnet34.onnx` (non-LM), the zh-cn model, per-language breakdown (the English-only training of this model is a likely reason for the Vietnamese clips, but the table is the total).
