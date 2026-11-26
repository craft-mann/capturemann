# The audio quality gate (0.3.8, A2)

One command measures the speech and speaker engines of a build on public sets and compares the numbers with a
stored baseline, per metric and per language, so a change that helps English cannot silently hurt Vietnamese (the
0.2.7 speaker retune did). A3 (the hallucination rule) and A1 (windowed audio) are judged against it; the plan is
`specs/plans/release-0.3.8-plan.md` (A2 and the ship rule at its top).

The audio never goes into the repository. Sets live in `~/cm-audio-gate-data/` (any folder); only scripts, clip ids,
numbers and licence notes are committed. Nothing here downloads a model.

## What is measured

Per set, per language (`en`, `vi`), the groups are named `<language>` and `<language>/<set>`:

| Metric | Meaning | Read |
| --- | --- | --- |
| `wer` | exact word error rate (tone marks count), pooled over the clips: errors over reference words | lower; absolute (0.01 = 1 point) |
| `invented_per_hour` | words written over audio that holds no speech (probe clips, and the stretches of speech clips more than 0.5 s from every known speech span), per hour of such audio | lower; absolute words per hour |
| `der`, `der_true_count` | diarization error rate at the app's settings (speaker count unknown), and given the true count; 0.25 s collar, pooled | lower; absolute |
| `speaker_count_err`, `speaker_count_exact` | mean absolute difference between speakers found and true; share of clips with the exact count | lower / higher; absolute |
| `rtf`, `rtf_diar` | audio seconds per processing second of transcription / speaker finding | higher; relative |
| `peak_rss_mb_asr`, `peak_rss_mb_diar` | peak resident memory of the process that measured the set | lower; relative |

The engines are the product's own (no re-implementation): `crates/cm-ai/examples/gate_run.rs` runs
`transcribe_pieces` over `RepairTimes` over the quiet-input lift (`pipeline::Configured`), as `cm-daemon` assembles it
by default, then the shape check (`guard::drop_unsupported` and `drop_doubtful`) for the languages the shipped build
applies it to (`guard::applies_to`: Vietnamese). The speaker numbers run `diarize_audio` with the shipped
`SherpaDiarizer`. Both the words before (`words_raw`) and after the shape check are in every row, so a change of that
rule can be compared. The decoder is Whisper `large-v3-turbo`, the model most installs use (`--whisper-model-id`
and `--whisper-model` name another one; a baseline belongs to one model).

Speed is measured wall time on whatever else the machine is doing; the run records `uptime` and a number taken while
the machine is busy is rough. Memory is the peak of one process per set.

## Sets

`tests/tools/audio_gate_build_sets.py` builds all of them with fixed seeds (rebuilding gives identical files, and the
manifest holds a SHA-256 per file):

| Set | Language | Content | Clips |
| --- | --- | --- | --- |
| `en_primock` | en | PriMock57 doctor-patient consultations, channels mixed, 3 to 5 minutes, hand-timed turns (2 speakers) | 4 |
| `en_ami` | en | AMI headset-mix meetings, balanced windows (3 to 4 speakers, overlap) | 4 |
| `vi_fleurs` | vi | FLEURS vi_vn utterances joined with room-tone gaps (short, and one long gap in four) | 3 |
| `vi_farfield` | vi | the same three clips through an OpenSLR SLR26 simulated room impulse response (medium room, direct-to-reverberant ratio -6 to +2 dB, 0.3 to 0.9 s tail), speech at -36 dBFS, room noise at -50 dBFS | 3 |
| `vi_mix` | vi | 2 and 3 FLEURS speakers taking turns, 30 % of the changes overlapping, each at its own room position, room noise at -49 dBFS; reference turns and text known | 3 |
| `probe_room`, `probe_muted`, `probe_music` | en and vi | no speech: room tone (pink noise with hum, fan, keyboard clicks over quiet hiss, rumble), muted stretches (digital zeros, one-bit dither, pops, -80 dB hiss) and synthesised music beds; each decoded once as English and once as Vietnamese; expected words: none | 4 per set and language, 120 s each |

`tune` and `held_out` alternate within every set (the `split` of each clip in `manifest.json`): thresholds for A3 are
fitted on `tune` clips and confirmed on `held_out` ones. Which clips earlier benchmark reports used for tuning is in
those reports; AMI IS1009a/b/d and the PriMock57 consultation numbers overlap their meetings, so the English sets are
a regression gate, not a clean held-out for new English tuning.

### Licences (checked at the source on Nov 26, 2026)

| Source | URL | Licence | What was checked | Used |
| --- | --- | --- | --- | --- |
| PriMock57 | github.com/babylonhealth/primock57 | CC BY 4.0 | `LICENSE.md` of the repository is the CC BY 4.0 legal text (GitHub's detector reports "NOASSERTION"); the Hugging Face mirror `sdialog/Primock-57` also says cc-by-4.0 | yes (attribute in reports) |
| AMI Meeting Corpus | groups.inf.ed.ac.uk/ami/corpus/license.shtml | CC BY 4.0 | the licence page says the corpus and annotations are CC BY 4.0. The files come from the Hugging Face mirror `diarizers-community/ami_ihm_with_transcripts`, whose card states no licence of its own, so the source's licence is the one relied on | yes (attribute) |
| FLEURS vi_vn | huggingface.co/datasets/google/fleurs | CC BY 4.0 | the dataset card metadata lists `cc-by-4.0` and the README says all datasets are CC-BY | yes (attribute) |
| OpenSLR SLR26, simulated RIRs | openslr.org/26 | Apache 2.0 | the resource page names Apache 2.0; the data are impulse responses the authors simulated by the image method (README inside the archive), no third-party recording | yes |
| OpenSLR SLR28, RIRs and noises | openslr.org/28 | Apache 2.0 stated | contains real RIRs from RWCP, REVERB 2014 and AIR and point-source noises taken from MUSAN: third-party corpora whose own terms were not checked | **no** |
| MUSAN (SLR17) | openslr.org/17 | CC BY 4.0 stated | 11 GB, a mix of origins whose per-file licences were not checked | **no** |
| VIVOS | AILAB, HCMUS | CC BY-NC-SA 4.0 | non-commercial and share-alike | **no** |
| Room noise, muted stretches, music beds | generated by `audio_gate_build_sets.py` | none (no third-party material) | | yes |

Speaker identity: FLEURS publishes no speaker id, so the `vi_mix` reference turns rest on an inference.
`tests/tools/audio_gate_fleurs_speakers.py` groups the recordings by voice with an embedding model that is not the
one the product ships (the English VoxCeleb CAM++ of spike S7, `packaging/sherpa/.downloads/`), average-linkage on
cosine distance at 0.3, keeping each group's core. The `vi_vn` test split holds few voices: the groups with a centre
cosine of 0.6 or less were mixed (`spk01+spk02`, `spk01+spk03`, and the three together); a 4-speaker Vietnamese mix is
not made because a fourth separable voice was not found (English AMI carries the 4-speaker case). **A DER and a speaker
count on `vi_mix` are relative to these inferred labels; their purity is not known.**

## Build the sets

```text
mkdir -p ~/cm-audio-gate-data && cd ~/cm-audio-gate-data
python3 -m venv venv && venv/bin/pip install pyarrow numpy scipy soundfile     # AMI needs pyarrow
python3.12 -m venv venv12 && venv12/bin/pip install onnxruntime kaldi-native-fbank numpy scipy soundfile
# English (curl and ffmpeg on PATH; AMI is about 900 MB of parquet, cached in en/cache)
venv/bin/python tests/tools/make_reference_clips.py primock --out en --count 4 --skip 6
venv/bin/python tests/tools/make_reference_clips.py ami --out en --count 4 --skip 4 --balanced
# Vietnamese: FLEURS test wavs and transcripts (545 MB), SLR26 room impulse responses (178 MB)
mkdir -p vi/cache/test rir/sim
curl -fsSL -o vi/cache/test.tsv https://huggingface.co/datasets/google/fleurs/resolve/main/data/vi_vn/test.tsv
curl -fsSL -o vi/cache/test.tar.gz https://huggingface.co/datasets/google/fleurs/resolve/main/data/vi_vn/audio/test.tar.gz
tar -xzf vi/cache/test.tar.gz -C vi/cache/test
curl -fsSL -o rir/sim_rir_16k.zip https://www.openslr.org/resources/26/sim_rir_16k.zip && unzip -q rir/sim_rir_16k.zip -d rir/sim
venv12/bin/python -I tests/tools/audio_gate_fleurs_speakers.py --wavs vi/cache/test/test --tsv vi/cache/test.tsv \
  --model <3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx> --out vi/speakers.json --threshold 0.3 --method average --min-recordings 8 --audit
# Everything into one folder with manifest.json
venv12/bin/python -I tests/tools/audio_gate_build_sets.py --data ~/cm-audio-gate-data --out ~/cm-audio-gate-data/sets
```

Run the repository scripts from the repository root (paths above are relative to it for the scripts and to the data
folder for the data). Downloaded archives are untrusted data: extract each into its own folder and run Python with
`-I`.

## Run it

```text
cargo build --release -p cm-ai --example gate_run -p cm-regress      # `make sherpa` first, or SHERPA_ONNX_LIB_DIR
target/debug/cm-regress --tier audio \
  --audio-gate-sets ~/cm-audio-gate-data/sets \
  --audio-gate-runner target/release/examples/gate_run \
  --whisper-model "<ggml-large-v3-turbo.bin>" --whisper-model-id large-v3-turbo \
  --speaker-models <folder with pyannote-segmentation-3-0.onnx and campplus-sv-zh-en-16k-advanced.onnx> \
  --audio-gate-baseline verification/benchmarks/audio-gate-baseline-0.3.7-2026-11-26.json \
  --audio-gate-out /tmp/fresh.json --out /tmp/gate-out
```

`--tier audio` (or `--only audio.gate`) runs only this case and needs no package. It SKIPS with the missing piece
named when the sets, the runner, a model or the speaker models are absent. Without `--audio-gate-baseline` it records
the run and compares nothing. On a Mac shared with other work wrap each heavy process with
`CM_GATE_WRAP="/tmp/cm-gpu nice -n 10"` (a `lockf` wrapper so only one runs). Time: about an hour on an Apple M4 Pro
when idle (transcription of about 138 minutes of audio and speaker finding on 50 of them, twice for the true-count
run); two to three times that on a busy machine.

A fresh run can be compared later without running anything:
`cm-regress --audio-gate-compare /tmp/fresh.json --audio-gate-baseline <baseline.json>` (exit 1 when a number is worse
than its margin, 2 on a bad file).

## The baseline and its margins

A baseline is built from at least two, normally three, fresh runs of the same code:

```text
cm-regress --audio-gate-make-baseline run1.json,run2.json,run3.json --audio-gate-out baseline.json --commit <sha>
```

For every group and metric the baseline stores the median, the spread (largest minus smallest of the runs; for the
relative metrics a fraction of the median) and the margin **`max(3 x spread, floor)`**. The floor exists because the
same build decodes the same audio the same way, so three runs can agree to the last word and a spread of zero would
make the gate fail on any change; the floors are the smallest change worth acting on:

| Metric | Floor |
| --- | --- |
| `wer` | 0.5 point, or five words of the group's reference when that is more |
| `invented_per_hour` | two words, expressed per hour of the group's non-speech audio |
| `der`, `der_true_count` | 1 point |
| `speaker_count_err`, `speaker_count_exact` | 0.25 |
| `rtf`, `rtf_diar` | 15 % of the baseline |
| `peak_rss_mb_*` | 10 % of the baseline |

The gate fails for a group and metric when the fresh number is worse than the baseline by more than the margin
(higher is worse for errors, lower for speed and exact counts). It also fails when a number the baseline has is
missing from the run (the gate runs on the whole set) or has no margin. A number better than the margin is listed
but never fails. The numbers in the baseline file are the median of the runs, with every run's value kept under
`run_values`.

## When the baseline changes

A baseline belongs to one build behaviour, one model and one machine class. Speed and memory are machine facts: do
not compare a Windows or Linux run with a Mac baseline; make one baseline per machine class (the plan only asks for
the Mac one in 0.3.8). A release that is meant to change a number (A3 lowering `invented_per_hour`) gets a new
baseline from three runs of the new code, stored next to the old one with a report of why each number moved; it is
never overwritten to make a failing run pass.

## What it does not show

- One decoder (`large-v3-turbo`), one Mac; Medium and Large v3 are not gated.
- Synthetic probes: music beds and room tone are generated, not recorded, and Whisper's invented text on real room
  noise, real music or a muted microphone can differ. The probe numbers are a repeatable stress, not a measure of what
  users see.
- `vi_vn` FLEURS has few voices and read speech; far-field and mixing are synthetic (simulated rooms, overlap by
  construction); the speaker labels are inferred (see above). WER on overlapped speech uses the turns in order of
  their start, which is one of several defensible references.
- The English sets overlap meetings used in earlier tuning; a private Vietnamese meeting measured elsewhere
  (`CM_GATE_PRIVATE_DIR`) is not read by this version of the gate.
