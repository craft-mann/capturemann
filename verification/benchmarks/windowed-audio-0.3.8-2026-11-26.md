# Windowed audio: memory and accuracy of transcripts and speakers on 1 to 4 hour files (0.3.8, item A1)

- **Date:** 2026-11-26. **Status: PARTIAL.** Apple M4 Pro (14 cores, 48 GB, Metal), macOS 26, one run per cell unless said, the machine was shared with another agent's work, so times are not clean (memory and word error rates are). Not "verified": no manual script.
- **Question:** does reading the audio by window (item A1: a streaming decode, a level index built in one pass, pieces and speaker windows read one at a time, one heavy step at a time) bring the peak memory of a 4 hour recording with speakers to a flat figure, without changing the word error rate (WER) or the diarization error rate (DER) by more than 0.5 points?
- **Short answer.**
  1. **Memory: met with the Medium model, not met with Large v3.** 4 h with speakers, the transcript and the speaker job started together as the app starts them: **5.73 GB (0.3.7) to 2.43 GB** with Medium (1.5 GB model, about 1.6 GB resident right after loading it); the 1 h file went from 3.24 to 2.50 GB, and 4 h costs the same as 1 h (2.43 against 2.50 GB), so the audio no longer grows the peak. With Large v3 the model alone is 3.1 GB, so "under 3 GB" cannot hold whatever the audio does: 1 h took 4.95 GB before and 4.30 GB after (4 h with Large v3 not run).
  2. **Accuracy: met on the Medium runs and on the 8 clips, not met on one Large v3 run.** Medium, 1 h and 4 h: WER +0.04 and +0.10 points, DER -0.62 and -1.82 points. 8 public clips (up to 5 min): identical numbers (the short path is the 0.3.7 path). **Large v3, 1 h: WER 28.15 % to 32.45 % (+4.30 points)**, from one piece of 5 minutes in which every sentence was written three times; the same code on the same piece started 80 ms earlier does not do it (979 words against 2,398). That is Whisper's sensitivity to where a piece starts plus a repetition the loop checks did not catch (the 3 times repeated sentences), not windowing (section 4); it is open and goes to item A3.
  3. **Wall time:** the gate that makes the two jobs take turns (the plan's "never at full size together") doubles the 1 h wall time against running them together (607 s against 301 s, memory 2.50 against 2.60 GB), but the 4 h run was still shorter than 0.3.7 (2,779 s against 3,267 s) because windowed speakers are much faster than the whole-file run did on the same machine. The maintainer may prefer a limit of 2 (`CM_AUDIO_JOBS=2`); decision in section 6.
- **Build:** branch `track/a1-windowed-audio` (code of `f0bed340` and the examples of the commit after it); the "before" figures are `a6d09967` (the 0.3.7 code plus the 0.3.8 specs), built once as `target/release/examples/a1_long_audio` before any change and kept as a separate binary. Release builds, whisper.cpp with Metal, sherpa-onnx 2.0.1, the shipped pyannote segmentation 3.0 and CAM++ models, the models of the model store (Medium, Large v3; nothing downloaded).

## 1. Data

Public clips only (CC BY 4.0), the held-out set of the 2026-10-29 and 2026-11-03 reports where it overlaps, cut by `tests/tools/make_reference_clips.py`:

- 8 clips of about 5 minutes: AMI `IS1009a`, `IS1009b`, `IS1009d`, `TS3003b` (4 speakers, overlapping speech) and PriMock57 days 2 to 5 `consultation02` (2 speakers). Reference words and RTTM turns come with the clips.
- **Tiled stand-ins (labelled as such):** `tests/tools/a1_tile.py` repeats the three AMI `IS1009` clips (same 4 people) end to end, with reference text and turns shifted to match: `tile1h` 3,826 s (13 clips), `tile2h` 7,357 s, `tile4h` 14,419 s (49 clips). **Speech repeats every 15 minutes, so these say how memory, the pieces and the windows behave over a long file, not how a real meeting reads; WER is high (27 to 28 %) because AMI far-field overlapping speech with deletions is hard.** They are the same file for the "before" and the "after".
- The private recordings of the maintainer (the 4 h 14 min Vietnamese meeting of the 0.3.2 report) were not used and not read: its figure of 11.7 GB (4.3 GB for the transcript alone) is quoted from `long-audio-transcription-vietnamese-4h13-large-v3-m4pro-2026-11-10.md`.

## 2. Setup and how to repeat

```sh
python3 -I tests/tools/a1_tile.py --out <dir> --name tile4h --secs 14400 <ami_IS1009a.wav> <ami_IS1009b.wav> <ami_IS1009d.wav>
cargo build --release -p cm-ai --examples          # a1_long_audio (the app's own jobs on a bundle), measure
git worktree add ../base a6d09967 && (cd ../base && cp <this branch's crates/cm-ai/examples/a1_long_audio.rs> crates/cm-ai/examples/ && cargo build --release -p cm-ai --example a1_long_audio)   # the "before" binary
/usr/bin/time -l a1_long_audio tile4h.wav --work run --tasks transcribe,speakers --concurrent \
    --model <ggml-medium.bin> --model-id medium --sherpa <dir with the two speaker .onnx files> --language en --people 4
measure wer tile4h.txt run/transcript.json ; measure der tile4h.rttm.txt run/diarization.json
```

`a1_long_audio` builds a bundle around the WAV and calls `transcribe_recording` and `diarize_recording` (what the daemon's two jobs call) on two threads, as the app starts them; peak memory is `getrusage` maximum resident size of the process (a 5 s `ps` sampler agrees within 5 %). Settings: automatic pipeline defaults, language `en`, original audio, speaker count 4 for the AMI tiles and 2 for the PriMock clips. Heavy runs one at a time under `/tmp/cm-gpu2`.

## 3. Results

### 3.1 Memory and time (Medium, transcript and speakers started together)

| Input | Peak 0.3.7 | Peak 0.3.8 | Wall 0.3.7 | Wall 0.3.8 |
|---|---|---|---|---|
| clip, 5 min (IS1009a) | 2.20 GB | 2.07 GB | 50 s | 70 s (the speaker window ran first) |
| tile, 1 h | 3.24 GB | **2.50 GB** | 688 s | 607 s |
| tile, 4 h | 5.73 GB | **2.43 GB** | 3,267 s | 2,779 s |
| tile, 1 h, two jobs together (`CM_AUDIO_JOBS=2`) | | 2.60 GB | | 301 s |
| tile, 1 h, Large v3 (3.1 GB model) | 4.95 GB | 4.30 GB | 526 s | 772 s |

- The resident size right after the model was loaded was about 1.6 GB (Medium; 1.66 GB in the 4 h run) and 3.4 GB (Large v3). So the audio and the two engines add about 0.8 GB with Medium at any length (0.3.7: 1.6 GB at 1 h, 4.1 GB at 4 h), and about 0.9 GB with Large v3 at 1 h.
- 4 h 0.3.8 per job (they take turns): transcript 2,778 s of wall including waits, speakers 2,242 s; 0.3.7: transcript 1,383 s, speakers 3,267 s (the whole-file run is slower than the windows). The times of the two jobs in the same process are not their cost alone.
- The 0.3.7 figure grows with the file (2.20, 3.24, 5.73 GB for 5 min, 1 h, 4 h); the 0.3.8 figure does not (2.07, 2.50, 2.43 GB).
- Speakers alone, whole-file run on the new code (`CM_SPEAKERS_WHOLE=1`, the comparison the item asks to keep), 1 h: 185 s, peak 1.15 GB; windows are slower per file when run alone but the whole run is worse (below).

### 3.2 Accuracy

Tiles (Medium):

| Input | WER 0.3.7 | WER 0.3.8 | DER 0.3.7 | DER 0.3.8 | Speakers found (true 4) |
|---|---|---|---|---|---|
| tile 1 h | 27.76 % | 27.80 % (+0.04) | 10.07 % | 9.45 % (-0.62) | 4 / 4 |
| tile 4 h | 27.51 % | 27.61 % (+0.10) | 11.33 % | 9.51 % (-1.82) | 4 / 4 |
| tile 1 h, speakers by the whole-file run (new code, comparison) | | | | 22.71 % | 4 |
| tile 1 h, Large v3 | 28.15 % | **32.45 % (+4.30)** | 10.07 % | 9.45 % | 4 / 4 |
| tile 1 h shifted by 80 ms, Large v3 | 27.85 % | **32.40 %** | | | |

The 8 clips (each under 20 minutes, so one window and exactly the 0.3.7 path; Medium; `measure` with a 0.25 s collar):

| clip | WER before | WER after | DER before | DER after | speakers | peak MB before / after |
|---|---|---|---|---|---|---|
| ami_IS1009a | 29.07 | 29.07 | 13.38 | 13.38 | 4 / 4 | 2201 / 2072 |
| ami_IS1009b | 31.13 | 31.13 | 9.89 | 9.89 | 4 / 4 | 2322 / 2256 |
| ami_IS1009d | 21.33 | 21.33 | 54.87 | 54.87 | 4 / 4 | 2255 / 2265 |
| ami_TS3003b | 31.39 | 31.39 | 14.23 | 14.23 | 4 / 4 | 2300 / 2282 |
| primock day2 | 23.79 | 23.79 | 18.64 | 18.64 | 2 / 2 | 2294 / 2262 |
| primock day3 | 21.35 | 21.35 | 9.47 | 9.47 | 2 / 2 | 2310 / 2252 |
| primock day4 | 13.71 | 13.71 | 50.23 | 50.23 | 2 / 2 | 2287 / 2249 |
| primock day5 | 12.06 | 12.06 | 20.67 | 20.67 | 2 / 2 | 2321 / 2245 |
| mean of 8 | 22.98 | 22.98 | 23.92 | 23.92 | | |

(The clips with a DER of 50 % and more are the known hard ones of the earlier reports: overlapping speech and a doctor and patient the engine merges; they are the same before and after.)

### 3.3 Cancel

| | Transcript stops | Speakers stop | Process resident size right after |
|---|---|---|---|
| 0.3.8, 4 h, cancel at 600 s | 0.07 s after the request | 29 s (a window run of sherpa-onnx, which ignores a stop until the run ends) | 0.63 GB (2.3 to 2.5 GB while running) |
| 0.3.7, 1 h, cancel at 120 s | 0.21 s | 25 s | 1.38 GB (3.3 GB while running) |

The unit tests assert that every held window is released the moment a run returns (the held-samples gauge is 0 after dropping the source). FFmpeg is killed when its stream is dropped (`Drop for FfmpegStream`); that is not unit-tested.

### 3.4 Unit and integration tests added (all run in CI; no real model, no download)

- `pieces::windowed_tests`: a 3 h 17 min generated recording (never held): **every second of the recording is in the transcript exactly once and in order, so no word is lost or repeated at a seam of 30+ pieces**; the engine is never given more than 1.5 pieces; the most samples held at once is about three windows (a gauge counts them) and is 0 at the end; cancel frees the windows; the windowed run equals the in-memory run piece for piece; the cuts fall in the quiet stretches of the index.
- `speaker_engine::windowed::tests`: a 3 h generated recording by window: the engine never sees more than a window plus its overlap, the held audio is a few windows, the same speaker keeps one number in all 540 blocks **across every seam**, the speech is tiled without gap or overlap; **with voice prints that say nothing (all alike) only the overlap anchors link the speakers, and without the overlap the same setup mixes them up (the control)**; cancel between windows frees everything; an engine without prints runs the whole audio as before.
- `audio::stream`, `audio::level`, `audio::heavy`: the mix equals `mix_at`, the index of a stream equals the index of the samples whatever the chunking, a killed stream is opened again, the gate lets one step run at a time in turns and a waiter can be cancelled.
- `tests/windowed_audio.rs`: a 15 minute bundle through the real FFmpeg path, 48 kHz stereo master; every second once; and `diarize_recording` over it.
- `cm-daemon`: the progress line (stage first, percent last).
- Existing: all of `cm-ai` and `cm-daemon` pass (`cargo test -p cm-ai -p cm-daemon --no-fail-fast`: 77 test targets ok, 0 failed), `cargo clippy -D warnings` on `cm-ai`, `cm-daemon`, `cm-platform` (all targets) and `cargo fmt` are clean. One existing test counted progress calls and was made independent of waits at the gate.

## 4. The Large v3 loop (the one miss)

On the 1 h tile with Large v3 the second piece (294.5 s to 611.9 s) came out with every sentence written three times (1,287 words in a 5 minute block that has 784), which adds 513 insertions: WER 28.15 % to 32.45 %. Checks made to see whether windowing causes it:

- The new code through the **in-memory path** (`a1_slice`, which never touches a stream) gives the same 3,216 words as the streamed path on the 700 s head of the file; the 0.3.7 binary gives 1,796. So it is not the streaming.
- The two cut positions differ by 80 ms (0.3.7: 294.45 s, index: 294.53 s; the other eleven cuts differ by less than 0.1 s except one by 2 s: `a1_cuts`). The piece that starts at the 0.3.7 cut and is run alone (same new code, one piece) gives 979 words; the piece that starts at the new cut, 80 ms later, gives 2,398. **Only the start moved.**
- With the whole file shifted by 80 ms, 0.3.7 gives 27.85 % and the new code 32.40 %: the new cutter picks the same place in the content again, and the same loop follows.
- The same cut change gave +0.04 and +0.10 points with Medium (1 h, 4 h) and nothing on the clips.

So: Whisper Large v3 loops on this piece when it starts at one place and not at another 80 ms before, and the loop checks of the pieces (an exact run of 4 or more repeats; a sentence repeated 3 times is only a suspect) do not remove a piece in which every sentence is written exactly 3 times. That is item A3's ground (the guards), not windowing; I did not change `whisper.rs` or the guards. It does mean the claim "WER within 0.5 points" holds for the runs above with Medium and not for this Large v3 run, and a re-run on other cuts would move it either way. I did not try to copy the 0.3.7 cut positions: they come from 100 ms blocks starting at an arbitrary sample, which the index (20 ms frames) cannot reproduce, and matching one file's luck is not a technique.

## 5. What this does not show

- **No real long recording.** The long inputs are 15 minutes of AMI speech tiled; one meeting, English, far-field, overlap. Nothing about Vietnamese, music, or a 4 h file with real changes of speakers and rooms. The 4 h 14 min Vietnamese file of 0.3.2 is private and was not re-run: its 11.7 GB figure is the old one, not remeasured.
- **Large v3 at 4 h** was not run (1 h only); with Large v3 the target of 3 GB cannot be met by any change of the audio side (the model is 3.1 GB). With Medium it is met (2.43 GB). Large v3 Turbo was not run.
- **A 16 GB machine** was not used; peak memory of one 48 GB machine says nothing of swapping.
- One run per cell; the only repeated cell is the Large v3 pair above. Times were taken on a machine that was not idle. The speaker times of the two sides are not comparable cell by cell.
- The 4 h run of 0.3.7 and the first two runs of the new code finished or failed under the same conditions only partly: **two runs of the new code (1 h at 470 s and 4 h at 1,367 s) ended with "FFmpeg could not read the audio" on both jobs at the same moment**, and eight later runs (1 h, 4 h, clips, cancel; FFmpeg started through a logging wrapper) had no failure and every FFmpeg ended with status 0. The cause was not found (a process killing FFmpeg from outside is the likeliest: both jobs fail within microseconds of each other, and 0.3.7 never kept FFmpeg alive for hours). Because a job now holds FFmpeg for as long as it runs, **the reader opens a failed stream again once (and the index pass too)**; a unit test shows a killed stream is read again and the window is correct. The runs counted above are those that finished.
- The progress line (stage, time left, memory) is covered by a unit test of its text and one existing test of the stage and the percent; the UI that shows it is another track's and was not looked at. The line reads `Transcribing (about 35 min left, 1.2 GB in use) 42%`.
- Windows, Linux, Intel: only the macOS build was run (`current_rss_bytes` has Linux and Windows branches that were compiled for macOS only).
- The live step during a recording and translation still decode the whole file (section 6 of `docs/development/windowed-audio.md`).

## 6. Decision and follow-up

- **Ships in 0.3.8** by the plan's rule ("only if the measured numbers are better than the 0.3.7 baseline"): memory is better in every cell (2.43 against 5.73 GB at 4 h, flat in the length), DER is better or equal, WER is equal within 0.1 point for Medium and the clips. The Large v3 loop above is a risk that is not windowing and that the plan's A3 should take (a sentence written three times over a piece, caught by shape, not by phrase).
- **Open for the maintainer:** the default of one heavy step at a time doubles the wall time of a recording that is transcribed and diarized at the same time (607 s against 301 s for 1 h) for a memory saving of 0.1 GB; with both jobs windowed, running them together is no longer "full size". `CM_AUDIO_JOBS=2` (or a setting) gives the faster behaviour; I kept 1 because the plan says "in sequence or share one window". Measured both.
- **Open:** a 4 h run with Large v3 and a real recording on a 16 GB machine (the numbers above do not say it fits); a cause for the two lost runs; the A2 gate should carry the long case (`a1_long_audio`).

## 7. Follow-up, Nov 26, 2026 (evening): the Large v3 loop

**What was changed.** A piece is also bad when too many of its 8-word groups repeat an earlier one over the whole piece (`Badness::too_repeated`, `DUPLICATE_SHARE` = 10 %, at least 200 groups). The existing path then runs (read again from the other audio when there is one, else cut in half at a quiet spot and each half read again, up to three levels; what still repeats has its later repeats dropped, now also when no dense stretch exists). Before, only an exact run of 4 or more repeats or a dense stretch (30 of 60 groups) counted, and a piece in which every sentence is written three times had neither. The limit comes from the shares of all the transcripts of this report, not from the one file: loop pieces 22 % to 35 % of the groups, every clean 5 minutes at most 2 % (`dup` column below), the soft loops of Oct 28 10.8 %. No phrase is read.

**1. Offsets, Large v3, the same 405 s piece started 160 ms earlier to 160 ms later** (`a1_offsets`, the in-memory path, one piece; 0.3.7 = built at `a6d09967`; words and the share of repeated groups, `dup`):

| offset (ms) | -160 | -80 | -40 | 0 | +40 | +80 | +160 |
|---|---|---|---|---|---|---|---|
| 0.3.7 words / dup | 1028 / .04 | 972 / 0 | 972 / 0 | 978 / 0 | 954 / 0 | **2398 / .32** | 953 / 0 |
| new words / dup | 1053 / .04 | 972 / 0 | 982 / 0 | 979 / 0 | 982 / 0 | 988 / 0 | 953 / 0 |

So **0.3.7 has the same fragility**: the loop is at +80 ms for 0.3.7 and at the 80 ms later cut of the index for the new code before the change; one start in seven loops. After the change none of the seven loops (the +80 piece is cut three times and read again, 988 words).

**2. The 8 clips (about 5 minutes, one piece each), Large v3, WER % by start offset** (positive: that much dropped from the start, negative: that much digital silence put before it; 0.3.7 then new, "-" is not finished):

| clip | -160 | -80 | -40 | 0 | +40 | +80 | +160 |
|---|---|---|---|---|---|---|---|
| IS1009a | 27.9 / 27.9 | 29.4 / 29.4 | 28.3 / 28.3 | 30.0 / 30.0 | 30.0 / 30.0 | 33.7 / 33.7 | 29.3 / 29.3 |
| IS1009b | 29.6 / 29.6 | 31.4 / 31.4 | 30.5 / 30.5 | 29.6 / 29.8 | 30.9 / 30.9 | 29.6 / 29.6 | 30.9 / 30.9 |
| IS1009d | 20.0 / 19.7 | 19.7 / 19.3 | 19.7 / 19.7 | 20.4 / 19.3 | 19.6 / 19.3 | 19.6 / 18.8 | 25.0 / 25.0 |
| TS3003b | 26.5 / 26.5 | 27.0 / 27.0 | 26.9 / 26.9 | 28.9 / 28.9 | 27.9 / 27.9 | 28.7 / 28.7 | 27.3 / 27.3 |
| primock day2 | 25.3 / 25.3 | 24.9 / 24.9 | 23.4 / 22.1 | 24.5 / 24.5 | 24.5 / 24.5 | 24.7 / 24.7 | 22.7 / 22.7 |
| primock day3 | 17.7 / 17.4 | **24.6** / 17.1 | 16.8 / 16.8 | **39.9** / 16.6 | 17.3 / 17.5 | 25.2 / 25.2 | 17.5 / 17.0 |
| primock day4 | 16.0 / 16.0 | 14.4 / 14.4 | 13.7 / 13.9 | 15.4 / 15.4 | 13.4 / 13.4 | 13.3 / 13.3 | 14.1 / 14.1 |
| primock day5 | 15.3 / 15.3 | **21.0** / 12.2 | 11.9 / 12.3 | 12.7 / 12.7 | 12.1 / 12.1 | 14.7 / 14.7 | 10.7 / 10.4 |
| mean | 22.29 / 22.22 | 24.07 / 21.98 | 21.41 / 21.32 | 25.18 / 22.16 | 21.95 / 20.44 | 23.68 / 21.75 | 22.21 / 20.80 |

(the "+40" and later means of the new column include day5 up to the runs that finished; the full lines are in `~/cm-a1-data/runs/off-clips-*.jsonl`, outside the repository.) 0.3.7 loops on the clip `day3` at offset 0 (WER 39.9 %, 933 words, 10.7 % repeated groups) and has a worse reading at -80 on `day3` and `day5`; the new code reads those cleanly (16.6 %, 17.1 %, 12.2 %). The cells that differ elsewhere by 0.2 to 1.3 points are the split of a piece at a quiet spot (found in the index now). **Not fixed: `day3` at +80 (25.2 % in both, 714 words, no repeats)**: a different failure, a stretch the model leaves out, which the repetition check cannot see.

**3. The 1 h tile again** (the same harness as section 3, transcript and speakers started together, code `aa198c3a`):

| | WER | DER | peak | wall |
|---|---|---|---|---|
| Large v3, 0.3.7 | 28.15 % | 10.07 % | 4.95 GB | 526 s |
| Large v3, the new code before this change | 32.45 % | 9.45 % | 4.30 GB | 772 s |
| **Large v3, now** | **28.43 % (+0.28)** | **9.45 %** | 4.27 GB | 786 s |
| Medium, 0.3.7 | 27.76 % | 10.07 % | 3.24 GB | 688 s |
| Medium, before this change | 27.80 % | 9.45 % | 2.50 GB | 607 s |
| **Medium, now** | **27.81 %** | **9.45 %** | 2.52 GB | 361 s (the machine was quieter) |

**What this shows and does not.** The loop of the 1 h tile is gone and the number is inside 0.5 point of 0.3.7 with DER better; Medium does not change. It shows the repetition shares separate loops (22 to 35 %) from every clean reading (at most 2 %, `day3` 0.3.7 loop 10.7 % just over the line) on this data only: English, Large v3 and Medium, AMI and PriMock; **a Vietnamese or noisy recording with more natural repetition could have a share nearer 10 %**, and was not measured (the private files were not used). The offsets are 7 per file and the clips are one piece each, so this says nothing about longer pieces. The `day3` +80 miss shows a second kind of fragility the share does not touch. One run per cell, a shared machine; the unit tests added: a piece with every sentence three times is bad, the same sentences once and a few repeated lines are not, a short piece is never judged by the share, and the last resort drops the repeats.
