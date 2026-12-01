# Speaker re-clustering on voice prints, first measurement (Dec 1, 2026)

Status: **PARTIAL, a prototype in Python on dumps from Rust; not yet a build and not a ship decision.** 11 clips, one machine (M4 Pro).

## What was compared

For each gate clip with a reference turn list (`en_primock` 4, `en_ami` 4, `vi_mix` 3; the Vietnamese clips are FLEURS voices mixed, see `docs/development/audio-gate.md`):

- **app**: the speaker engine as the app runs it (`gate_run --system diar`, `diarize_audio`: threshold 1.0, small speakers folded, turns tidied), count unknown.
- **sherpa**: the raw turns of the same engine at threshold 1.0 (no fold, no tidy).
- **agg T**: the engine run at threshold 0.6 (over-split), one CAM++ voice print per turn of 0.7 s or more (the middle 6 s), average-linkage clustering on cosine distance cut at T (`agg0.5`, `agg0.7`, `agg0.9`, `agg1.1`), then the app's fold rule (a cluster with under 8 s or under 4 % of the talk time joins the closest cluster).
- **spec**: the same prints, spectral clustering (cosine affinity, each row keeps its top 20 %, normalised Laplacian, eigengap for the count between 1 and 8, k-means on the eigenvectors), then the same fold. **spec_true**: the same with the true count (what a hint would give).

Numbers: "error" is `der_lite`, the share of reference speech frames with exactly one speaker (0.25 s around reference boundaries removed) that carry the wrong found speaker or none, after the best one-to-one mapping of speakers; it is not the gate's DER (no false alarm, no overlap). "Count error" is the mean absolute difference between speakers found and true.

## Result

| | all 11 clips: error | count error | tune split (6): error / count | held-out split (5): error / count |
|---|---|---|---|---|
| app | 19.2 % | 0.36 | 24.6 % / 0.67 | 12.7 % / 0.00 |
| sherpa raw | 19.4 % | 0.91 | 24.8 % / 1.00 | 12.9 % / 0.80 |
| agg 0.5 | 13.0 % | 0.36 | 16.2 % / 0.67 | 9.1 % / 0.00 |
| agg 0.7 | 15.1 % | 0.27 | 18.4 % / 0.33 | 11.0 % / 0.20 |
| agg 0.9 and 1.1 | 47.5 % | 1.82 | everybody merged into one | |
| spectral, eigengap | 13.8 % | 0.36 | 13.6 % / 0.33 | 14.0 % / 0.40 |
| spectral, true count | 12.6 % | 0.00 | 13.5 % / 0 | 11.5 % / 0 |

Per clip, the gain is concentrated: `ami_IS1009d` goes from 54.8 % (app finds 2 of 4 speakers) to 4.1 % with agg 0.5 and with spectral; without that clip the means are 15.6 % (app) and 13.9 % (agg 0.5). On the English consultations agg 0.5 is better on one clip, worse by 1 to 1.5 points on two. Threshold 0.5 and 0.7 were both tried on all clips (the split was not used to pick 0.5 before looking at both halves), so a held-out figure from fixed parameters is still to come.

## Reading

- Reclustering per-turn voice prints with a distance cut around 0.5 (or spectral) looks better than the shipped single pass, mostly by not collapsing speakers (`ami_IS1009d`), and its count error is no worse. Spectral with the eigengap is less stable than agglomerative (one clip merged to 2 speakers).
- The set is small (11 clips, 4 AMI meetings), the Vietnamese clips are synthetic, and the metric is a simplified one. **Not enough to ship.** Next: more held-out clips, the five library recordings for the count (count only, no tuning on them), the real DER with the gate's metric, and cost (embedding every turn).

Files: `crates/cm-ai/examples/turn_prints.rs` (dumps prints), the clustering script is `tests/tools/speaker_recluster_exp.py` (run with the venv Python, `-I`). Dumps stay in `~/cm-audio-gate-data/prints-0.3.9` (audio-derived, not committed).

## Second measurement: 11 unseen English clips (same day)

Nothing was tuned on these: 6 PriMock57 consultations (`consultation03`, `consultation04`, `skip 10`) and 5 AMI meetings (`ES2004a`, `ES2004d`, `TS3003c`, `TS3003d`, `EN2002d`; 3 or 4 speakers), 5 minutes each, built with `tests/tools/make_reference_clips.py` into `~/cm-audio-gate-data/sets-extra` (not part of the gate manifest). Same method and parameters as above.

| | error | count error |
|---|---|---|
| app (shipped pass) | **8.6 %** | **0.09** |
| sherpa raw | 8.6 % | 0.91 |
| agg 0.5 | 10.0 % | 0.27 |
| agg 0.7 | 15.0 % | 0.45 |
| spectral, eigengap | 11.5 % | 0.18 |
| spectral, true count | 10.1 % | 0 |

**Result: re-clustering does not win on unseen clips.** The shipped pass has the lower error and the lower count error here, and agglomerative at 0.5 is worse on 7 of 11 clips. The first measurement's gain came mostly from one meeting (`ami_IS1009d`), so it does not generalise. Under the ship rule (an item ships only when its numbers are better) **re-clustering is held back**; the engine stays as it is. The spectral method with the eigengap is the least stable of the three. VBx was not tried (no result suggests the prints are the problem: with the true count the spectral error is still 10.1 %, above the shipped pass).
