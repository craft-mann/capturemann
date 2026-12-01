# Music beds and room noise: the level-only rule against a Silero second opinion (Dec 1, 2026)

Status: **PARTIAL.** Carry-over 1.6 of the 0.3.9 plan. One machine (M4 Pro), `large-v3-turbo`, the gate sets of `docs/development/audio-gate.md` (probes are generated, not recordings), words as the app's own path leaves them (`gate_run --system asr`, which already applies the level-only rule AC17), then a check of every line against the Silero VAD v5.1.2 speech probabilities (`ggml-silero-v5.1.2.bin`, MIT, SHA-256 `29940d98...ea2cf` checked against the catalogue pin).

Rule tried: words are grouped into lines (a pause of 0.8 s or 7 s ends a line); a line is removed when the share of its span with Silero speech probability of 0.5 or more is below T. `crates/cm-ai/examples/silero_check.rs`; `silero.rs` already holds the model wrapper and `speech_share`.

## Invented words that survive the level-only rule (all words in a probe are invented)

| Probe | Audio | Words kept | Per hour | Removed at T = 0.05, 0.1, 0.2, 0.3, 0.5 |
|---|---|---|---|---|
| music, en | 8 clips, 16 min | 20 | 150 | all 20 at every T |
| music, vi | 8 clips, 16 min | 227 | 1702 | all 227 at every T |
| room, en | | 6 | 45 | all 6 |
| room, vi | | 45 | 337 | all 45 |
| muted, en and vi | | 0 | 0 | |

## Real words removed by the same rule (all words are real)

| Set | Words | T = 0.05 | 0.1 | 0.2 | 0.3 | 0.5 |
|---|---|---|---|---|---|---|
| en_ami (4 clips) | 2803 | 15 (0.5 %) | 15 | 18 | 26 | 64 |
| en_primock (4) | 2764 | 17 (0.6 %) | 18 | 20 | 28 | 102 |
| vi_mix (3, synthetic mixes) | 1655 | 10 (0.6 %) | 10 | 10 | 16 | 73 |
| vi_fleurs (3) | 1508 | 20 (1.3 %) | 20 | 20 | 20 | 38 |
| vi_farfield (3) | 1502 | 21 (1.4 %) | 21 | 21 | 41 | 100 |

## Reading

- On these probes music beds still leak text after the level rule (Vietnamese 1702 invented words per hour for music, 337 for room tone; English 150 and 45), which is the 0.3.8 known limit in numbers, and a Silero line check removes **all** of it at any T.
- It costs real words: 0.5 to 1.4 % of the words of speech clips at T of 0.05 to 0.1, which is about one point of word error (the gate's margin for word error is one point), more at larger T. The words removed are lines Silero finds almost silent (very quiet, far, or overlapping speech).
- **Not a clear win under the ship rule**: it trades about 1 % of real words for text that only appears over non-speech. The probes are generated music and room tone, not music with singing or a video with background music, so the other side of the trade (real music beds in real recordings) is not measured here either. **Held back; the limit stays in the release text with the numbers above.** A version that removes a line only when Silero finds no speech *and* the line's own signals are weak (confidence, no-speech probability) is the next thing to try; the dumps do not carry confidence yet.
