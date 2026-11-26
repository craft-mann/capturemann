# Windowed audio (0.3.8, item A1)

How transcribing and finding speakers read a recording without holding it. Definition: `specs/features/07-ai.md`
("Windowed audio"). Measurements: `verification/benchmarks/windowed-audio-0.3.8-*.md`.

## What was wrong (0.3.7)

* `transcribe_recording` decoded the whole mix into one `Vec<f32>` (4 bytes a sample, 0.98 GB for 4 h) and
  kept it to the end: for the pieces, for the shape check of the lines, for the speech onset.
* `diarize_recording` decoded the mic, the system track **and** their mix: three whole copies.
* The "other audio" (original microphone against the noise-reduced copy) was a second whole decode, made the
  first time a piece looped.
* The windowed speaker run existed (`speaker_engine/windowed.rs`) but only above 20 minutes, over the whole slice,
  with windows that did not overlap.
* The two jobs ran together: 11.7 GB for the 4 h 14 min Vietnamese meeting.

## The design

```
file(s) --FFmpeg--> MixStream --one pass--> LevelIndex (3.6 MB for 4 h)
                        |                       |
                        |                       +--> piece plan, window cuts, room reference of the shape
                        |                            check, speech onset, energy of a speaker turn
                        +--> WindowReader --one window at a time--> piece / speaker window
```

* **`audio::stream`** (new). `SampleStream` is a forward-only source; `FfmpegStream` reads a file through the
  FFmpeg sidecar and **kills FFmpeg when dropped** (cancel frees at once). `MixStream` puts tracks on one
  timeline with the same add-and-clamp as `mix_at` (a test shows they are equal). `WindowReader` hands out a
  range and holds only what lies between the last range's start and this one's end; it starts the stream
  again only when asked for something it has passed (a resumed job reads and drops what it skips).
  `Gauge` counts held samples, so tests assert the most held at once. `GeneratedStream` makes a recording from
  a function (tests; no file, no memory).
* **`audio::level`** (new). `LevelBuilder` takes the chunks of one pass and keeps, per 20 ms frame, the mean
  square (the same `f32` sum the old level code used, so numbers are identical) and a digital-silence flag, and,
  sample-exact, the runs of digital silence of one second or more. `LevelIndex::quietest` finds the quietest
  100 ms block (smoothed over three blocks, 20 ms steps). The cutter now sits at 20 ms resolution instead
  of the 100 ms grid starting at a variable offset; cut places can differ by well under 100 ms from 0.3.7.
* **Pieces** (`pieces.rs`). `transcribe_source_resumable` takes an `AudioSource` plus the index. The `Job`
  loads, on the first read of a piece, the piece with `WINDOW_MARGIN_SECS` (20 s) on each side and reuses it
  for the re-reads, the gate, the gap check and the split of a looping piece; the next piece replaces it. The
  other audio is a second `AudioSource` opened the first time it is asked for, read the same way. The old
  `transcribe_pieces*` (audio in memory) are kept as wrappers over a `SliceSource`.
  **Seams:** pieces are cut at quiet spots and do not overlap (they never did); a word belongs to the piece
  that holds it; the test `a_long_recording_is_read_by_window_with_no_word_lost_or_doubled_at_a_seam` runs
  3 h 17 min and finds every second of the recording once.
* **Recording** (`recording.rs`). `run_recording` builds the index in one pass, then runs the pieces from a
  `StreamSource`. The shape check (`guard::Reference::from_levels`), the doubtful lines and the speech onset
  (`vad::speech_bounds_levels`) read the index. Resuming from the live state (`transcript.live.json`)
  compares against the index plan. Translation (`translate_recording`) still decodes the whole mix: it
  translates one block and is not part of A1.
* **Speakers** (`speakers.rs`, `speaker_engine.rs`, `windowed.rs`). `Diarizer::diarize_source` reads by
  window; `SherpaDiarizer` implements it with `run_with_hints_source`:
  * audio up to `Tuning::long_secs` (20 minutes, at most 77 MB held) is **one window, run exactly as before**
    (the exact speaker count and the clustering are unchanged, which is what keeps the clip DER);
  * longer audio is cut into windows of about 10 minutes at quiet spots from the index, **each run with
    `Tuning::overlap_secs` (30 s) on both sides**, loaded, run and dropped in turn;
  * only a window's own part of its turns is kept; a turn that crosses a cut is joined by `tidy_turns`;
  * **anchors:** two speakers of neighbouring windows who talk at the same time in the overlap (mutual best
    match, at least half of the shorter one's talk there) are one person before any voice print is compared.
    The test `the_overlap_links_speakers_when_the_prints_cannot` shows the anchors alone do it (prints all
    alike), and that without the overlap the same setup mixes the speakers up. Voice prints still link
    what the overlap cannot, and a known count still merges down to that count. **The clustering threshold
    (1.0) and `link_distance` (0.5) are not changed.**
  * the whole-file run stays only as a comparison: `CM_SPEAKERS_WHOLE=1`.
  * the headset rules take the activity of the microphone from the index (100 ms RMS) and diarize the system
    track by window.
* **One heavy step at a time** (`audio::heavy`). A transcript piece and a speaker window each hold a gate
  while they run, in first come, first served order, so the two jobs of one recording take turns instead of
  running together: neither is ever at full size beside the other, and neither waits for the whole of the
  other. A waiting job can be cancelled; while it waits its progress callback is called every 200 ms and
  `heavy::is_waiting()` is true on its thread. `CM_AUDIO_JOBS=N` lets N steps run together (default 1), for
  measuring what the gate costs.
* **A stream that fails.** A job now holds FFmpeg for as long as it runs. `WindowReader` (and the index pass, `index_of_open`) opens a stream again once when it fails and reads on from the range asked for; a second failure is the error. Two long runs of the measurement lost both jobs to an FFmpeg that ended without a message and the cause was not found, see the report.
* **Cancel.** The progress callback of every piece, window and wait returns `false` -> the cancelled error;
  the `Job`, the windows, the `WindowReader` and the `FfmpegStream` are dropped as the error returns (FFmpeg is
  killed). Tests: `cancel_frees_the_windows_at_once`, `a_stream_run_can_be_cancelled_and_frees_its_audio`.
* **Progress.** The job message is `Stage (about 35 min left, 1.2 GB in use) 42%`
  (`cm_daemon::ai::jobs::LongJobLine`): the stage first and the percent last, so a reader that takes the stage
  from everything before the last word (the app does) keeps working; while waiting for a turn it says so.
  The time left is the rate of this attempt, said after 2 % of the audio. The memory is the resident size of
  the app (`cm_platform::memory::current_rss_bytes`). Partial results are the existing `transcript.partial.json`
  after every piece. The UI shows more of this in another track.

## What is not windowed

* The live step during a recording (`recording/live.rs`) decodes the growing file whole each time a piece is
  certain. It is a background job of a recording in progress, not the transcript job, and is left as it was.
* Translation, as above. The speech engines themselves (whisper.cpp, sherpa-onnx) keep their own
  working memory for a window.
* The model sits in memory next to the window: large-v3 is 3.1 GB, so a transcript with large-v3 cannot be
  under 3 GB whatever the audio does. The aim "under 3 GB" is therefore about what the audio costs on top of the
  model; the report gives both.

## Measure it again

```sh
python3 -I tests/tools/a1_tile.py --out <dir> --name tile1h --secs 3600 <ami_IS1009a.wav> <ami_IS1009b.wav> <ami_IS1009d.wav>
cargo build --release -p cm-ai --examples
/usr/bin/time -l target/release/examples/a1_long_audio <dir>/tile4h.wav --work <dir>/run --tasks transcribe,speakers \
    --concurrent --model <ggml-medium.bin> --model-id medium --sherpa <dir with the two speaker .onnx files> --language en --people 4
target/release/examples/measure wer <dir>/tile4h.txt <dir>/run/transcript.json
target/release/examples/measure der <dir>/tile4h.rttm.txt <dir>/run/diarization.json
```

Run the same example built from the 0.3.7 code (`git worktree add ../base a6d09967`) for the "before" figures;
`CM_SPEAKERS_WHOLE=1` and `CM_AUDIO_JOBS=2` give the whole-file speaker run and the two jobs together on the new code.

## Result (see the report for the tables and what it does not show)

On the Apple M4 Pro with Medium: 4 h with speakers 5.73 GB before, 2.43 GB after (flat in the length: 2.50 GB at 1 h); WER +0.04 to +0.10
points, DER -0.6 to -1.8 points on 1 h and 4 h tiles of public clips, identical on the 8 clips. With Large v3 the model alone is 3.1 GB, so
the aim of 3 GB cannot hold; a Large v3 run of 1 h gained 4.3 WER points from one looping piece that started 80 ms later than in 0.3.7
(Whisper's sensitivity to where a piece starts, not the windowing; for A3). The default of one heavy step at a time doubled the wall time of
a 1 h recording with both jobs (607 s against 301 s) for 0.1 GB; `CM_AUDIO_JOBS=2` lets two steps run.

## The repetition check over a whole piece (Nov 26, evening)

Large v3 can write every sentence of a piece three times; that has neither an exact run of 4 nor a dense stretch, so it went through
(WER +4.3 on the 1 h tile). `Badness::too_repeated` now calls a piece bad when 10 % of its 8-word groups repeat an earlier one (at
least 200 groups), which sends it through the existing path: the other audio, then cutting in half at a quiet spot (so each half starts
somewhere else) up to three times, then dropping the later repeats. 0.3.7 had the same fragility (the same piece looped at +80 ms of
start offset, and the clip `primock day3` at offset 0); the report, section 7, has the offset tables and the 1 h figures
(Large v3 28.43 % against 28.15 %, DER 9.45 % against 10.07 %; Medium unchanged).
