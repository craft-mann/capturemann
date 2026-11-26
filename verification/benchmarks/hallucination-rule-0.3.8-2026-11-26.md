# One rule against text over room-only audio, for every language (0.3.8 A3, D4)

Date: Nov 26, 2026. Apple M4 Pro, macOS 26, busy machine (load 26 to 35 during the runs, so speed numbers are rough and are not the point here). Model `large-v3-turbo`. Wording: "measured"; this is one machine and synthetic probes, see section 5.

## 1. Question and short answer

*Can the signals the engine already has be combined into one rule, for every language, that removes the invented sign-off over audio with no speech without removing real words (aim: at most 0.2 % of real words)?* And under the maintainer's ship rule of Nov 26: are the numbers better than the 0.3.7 baseline?

**Yes, with a level-only rule; the Silero part of the plan could not be measured.**

- Rule (AI-1.AC17): a line (as in AC12) of **two or more words** whose 80th percentile 20 ms level is **less than 5 dB** over the room (10th percentile of the recording's non-silent frames) is written as `[noise]` instead of as words, in every language. Y = 5 dB, N = 2 words. **X (Silero speech share) was not measured**: the Silero file (`ggml-silero-v5.1.2.bin`) is a download on request and is not installed on this machine, and nothing may be downloaded in this task. It is also not installed by default on users' machines (the hallucination gate that uses it is off by default), so a rule that needs it would not run for most users.
- Invented words per hour on the probes (measured by the gate runner, whole gate run): Vietnamese room 1710 to 338, muted 900 to 0, music 2940 to 1703; English room 180 to 15, muted 120 to 0, music 233 to 75. Real words removed: 21 of 10 217 (0.21 %), all in the far-field Vietnamese set at room level, none in English (0 of 5534). Vietnamese WER went **down** (20.6 % to 19.1 %); English WER unchanged (22.47 % to 22.44 %); DER and speaker count unchanged.
- Gate against the 0.3.7 baseline: 74 numbers compared, **0 worse**, 14 better, 60 within the margin; `audio.gate` PASS. **The rule ships under the ship rule.**

## 2. Setup and commands

- Code: branch `track/a3-hallucination-rule` (`guard::drop_room_level`, `guard::check_lines`; `recording.rs` and the `gate_run` example call `check_lines`).
- Sets: the A2 sets in `~/cm-audio-gate-data/sets/` (unchanged), `tune` and `held_out` alternate within each set (`manifest.json`). Probe clips are 120 s each, 4 per set and language.
- Step 1, features without a rule: the example `crates/cm-ai/examples/a3_features.rs` runs the gate's own path (`transcribe_pieces` over `RepairTimes` over the quiet-input lift) with no guard and prints, per line, word times and confidences, level percentiles (p20, p50, p80), the share of frames 10 dB over the room, the decoder's segment numbers and the recording's room level. Stored without text in `hallucination-rule-0.3.8-features/*.jsonl`.
- Step 2, the sweep: `tests/tools/a3_grid.py`, `a3_report.py` (`PYTHONPATH=tests/tools python3 tests/tools/a3_report.py`). "Real" words are the words of speech clips whose middle lies inside a known speech span (vi sets: `speech_spans`, widened 0.5 s; en sets: all RTTM turns widened 0.5 s, and **words outside the turns still counted as real**, the conservative way). "Invented" are words in probe clips and in the gaps of speech clips with spans.
- Step 3, the rule was coded, tested, and `cm-regress --tier audio` was run once against the stored baseline: `a3_out` copies in `verification/L1-macos-0.3.8-a3-audio-gate-2026-11-26.md` and `verification/benchmarks/hallucination-rule-0.3.8-gate-run-2026-11-26.json` (one run; the baseline notes the engine is deterministic on the same input, spread 0).
- After the gate run the order inside `check_lines` was changed (Vietnamese shape checks first, so a doubtful line keeps its `[unclear]` as the 0.3.6 test requires; the room-level rule second). Re-run of four sets (probe_room, probe_music, vi_farfield, vi_mix) gave the same word counts, invented words and word errors as the gate run (51/47/0, 247/237/0, 1504/10/397, 1661/0/294), so the numbers above hold for the final code; the full gate was not repeated.
- Parameters chosen **on the tune clips only**: Y by the smallest value on the plateau of invented words removed (5 and 6 are equal on tune, 5 was taken); N by tune results (N = 1 costs 0.6 % real words on tune, N = 2 and 3 cost 0.17 %).

## 3. Data

### Signals that did not help

| Signal | What the 142 probe segments and the speech segments show |
|---|---|
| Whisper no-speech probability | at most 0.00002 on every segment, probe or speech: carries nothing in this engine |
| Segment average log-probability | about 0 (-0.0 to -0.1) on invented Vietnamese lines, but real clear speech also reaches -0.03; and -0.5 to -1.0 on invented English lines. No stable separation |
| Words per second | invented 2 to 4.3 (collapsed up to 48), real median 2.9: overlaps |
| Word confidence | invented Vietnamese lines are mostly 0.97 or more, but the first line of each clip is 0.5 to 0.7 and the English ones 0.1 to 0.5: a confidence condition loses 35 invented words of 334 on tune without saving a real word (the two real lines hit have confidence 0.41 and 0.71) |

### The signal that did: level against the room

Line 80th percentile level over the recording's room (dB), per kind of line:

| Lines | n | min | p10 | median | p90 | max |
|---|---|---|---|---|---|---|
| invented, probe clips | 86 | 0.3 | 0.5 | 3.5 | 8.1 | 15.9 |
| real, in speech clips | 1093 | -1.4 | 11.3 | 36.1 | 60.8 | 71.3 |
| invented, gaps in speech clips | 31 | -1.2 | -0.04 | 1.7 | 3.9 | 10.8 |

(The real line at -1.4 and the real ones under 5 dB are the lines in section 4: audio at room level.)

### Trade-off table (offline sweep, words with a letter or digit)

Invented words removed / total, real words removed / total; N = words a line needs, Y = dB over the room. The chosen row is N = 2, Y = 5.

| N | Y dB | tune invented | tune real | held-out invented | held-out real |
|---|---|---|---|---|---|
| 1 | 2 | 38 / 334 (11 %) | 13 / 5955 (0.22 %) | 165 / 585 (28 %) | 10 / 4262 (0.23 %) |
| 1 | 4 | 232 / 334 (69 %) | 36 / 5955 (0.60 %) | 289 / 585 (49 %) | 26 / 4262 (0.61 %) |
| 1 | 5 | 320 / 334 (96 %) | 38 / 5955 (0.64 %) | 304 / 585 (52 %) | 40 / 4262 (0.94 %) |
| 1 | 8 | 328 / 334 (98 %) | 64 / 5955 (1.07 %) | 459 / 585 (78 %) | 49 / 4262 (1.15 %) |
| 2 | 2 | 27 / 334 (8 %) | 0 / 5955 (0.00 %) | 160 / 585 (27 %) | 0 / 4262 (0.00 %) |
| 2 | 3 | 114 / 334 (34 %) | 10 / 5955 (0.17 %) | 166 / 585 (28 %) | 0 / 4262 (0.00 %) |
| 2 | 4 | 211 / 334 (63 %) | 10 / 5955 (0.17 %) | 279 / 585 (48 %) | 0 / 4262 (0.00 %) |
| **2** | **5** | **299 / 334 (90 %)** | **10 / 5955 (0.17 %)** | **294 / 585 (50 %)** | **11 / 4262 (0.26 %)** |
| 2 | 6 | 299 / 334 (90 %) | 10 / 5955 (0.17 %) | 371 / 585 (63 %) | 11 / 4262 (0.26 %) |
| 2 | 8 | 306 / 334 (92 %) | 30 / 5955 (0.50 %) | 448 / 585 (77 %) | 13 / 4262 (0.31 %) |
| 2 | 10 | 306 / 334 (92 %) | 62 / 5955 (1.04 %) | 486 / 585 (83 %) | 20 / 4262 (0.47 %) |
| 2 | 12 | 306 / 334 (92 %) | 312 / 5955 (5.24 %) | 517 / 585 (88 %) | 38 / 4262 (0.89 %) |
| 3 | 5 | 283 / 334 (85 %) | 10 / 5955 (0.17 %) | 264 / 585 (45 %) | 11 / 4262 (0.26 %) |
| 3 | 6 | 283 / 334 (85 %) | 10 / 5955 (0.17 %) | 339 / 585 (58 %) | 11 / 4262 (0.26 %) |

(`a3_report.py` prints every row.) Y = 6 would have removed 77 more held-out invented words at no more real loss; it was not taken because the choice was made on the tune clips only (5 and 6 tie there).

## 4. Results

### Before and after (the gate runner, whole path, one run)

Invented words per hour (probe groups; 4 clips of 120 s per language and set), baseline 0.3.7 against this branch:

| Probe | en before | en after | vi before | vi after |
|---|---|---|---|---|
| room | 180 | 15 | 1710 | 338 |
| muted | 120 | 0 | 900 | 0 |
| music | 233 | 75 | 2940 | 1703 |
| group (all clips of the language) | 178 | 30 | 1823 | 648 |

Held-out clips alone (from the offline sweep, same rule): Vietnamese room (fan, rumble) 75 of 120 invented words removed, music (arpeggio, dance) 45 of 272, muted 120 of 120; English room 14 of 16, muted 16 of 16, music 0 of 7. The remaining music words sit at 6 to 16 dB over the clip's own room: a level rule cannot see them; they need a speech detector (Silero or another).

Real words removed (offline sweep with the rule; the gate's WER confirms):

| Set | Real words | Removed | Gate WER before, after |
|---|---|---|---|
| en_primock | 2744 | 0 | 18.27 %, 18.27 % |
| en_ami | 2790 | 0 | 26.14 %, 26.09 % |
| vi_fleurs | 1506 | 0 | 13.42 %, 13.42 % |
| vi_farfield | 1515 | 21 | 29.30 %, 26.38 % |
| vi_mix | 1662 | 0 | 19.15 %, 17.76 % |
| all | 10 217 | 21 (0.21 %) | en 22.47 %, 22.44 %; vi 20.58 %, 19.14 % |

The 21 words are two lines of `vi_farfield` (11 words at 4.3 dB and 10 words at 2.4 dB over the clip's room, confidences 0.41 and 0.71); the audio under them is at the room's level and WER of that set fell by 2.9 points, so they were insertions or unreadable stretches rather than words a listener could have used. English: 0 of 5534 real words, so the rule is removed from the Vietnamese-only limit **as a rule**; the older shape checks (AC12, AC12b) are not: on the English sets they removed 5 real words of AMI and no invented word, and they stay Vietnamese-only.

### Gate against the 0.3.7 baseline (`cm-regress --audio-gate-compare`)

74 numbers compared: 0 worse, 0 missing, **14 better**, 60 within the margin.

| Metric | Margin | Result |
|---|---|---|
| WER en (primock, ami) | 0.5 point | within (22.47 to 22.44) |
| WER vi (fleurs, farfield, mix) | 0.5 point | better on farfield, mix and the group |
| DER, speaker-count error (en, vi) | 1 point, 0.25 | identical to the digit |
| Invented words per hour | 5 (4.6) per hour, 15 on the probe groups | better on 10 groups (list in the gate JSON), `vi_fleurs` unchanged |
| Peak memory, transcript | 10 % | within (2133 and 2138 MB against 2128 and 2084) |
| Real-time factor | 82 % (en) and 63 % (vi) | within or better (busy machine, rough) |

## 5. What this does not show

- **X was not measured and the rule does not use Silero.** If a speech detector were installed it might also remove the music beds, where 45 to 60 % of the invented Vietnamese words remain (1703 per hour); that is a limit of the rule, to be named in the release text.
- The probes are synthetic (generated room tone, muted stretches, music). Real room noise or a muted microphone may be read differently by Whisper; the real-recording check (the maintainer's private meetings, `CM_GATE_PRIVATE_DIR`) was not run.
- Real-word loss is measured on read speech (FLEURS), simulated far-field and two English meeting sets that overlap earlier tuning; soft speech in a loud room, whispered speech and single quiet words were not tested. N = 2 exists because single-word lines cost 0.6 to 0.9 % real words.
- One run of the gate (the baseline records a spread of 0 for these metrics because the engine is deterministic on the same input; I did not repeat it). Speed and memory were taken on a loaded machine.
- A recording of steady, flat speech (no pauses, speech and room less than about 5 dB apart) would be written as `[noise]`; none of the 17 speech files here is like that (room to speech range 13 dB or more), and recordings under 30 s still need the 15 dB separation of AC12.
- Only `large-v3-turbo` was run; `medium` and `large-v3` were not.
- Tuning and held-out clips come from the same sources (same voices, same generators): held-out here means other clips, not another corpus.

## 6. Decision

Ship the rule (AI-1.AC17) under the ship rule: fewer invented words per hour on every probe group of both languages, no WER or DER loss beyond the margins on any set (Vietnamese WER improved), real-word loss 0.21 % overall and 0 on English. Known limits to state in the release text: music beds still get invented Vietnamese text over a speech-free stretch (1703 words per hour in the probe), and the rule has not run on a real recording of room noise. Open: measure X with the Silero model, and re-run the held-out music clips with it.
