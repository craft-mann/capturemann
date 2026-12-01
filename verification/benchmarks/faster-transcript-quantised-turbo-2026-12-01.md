# Quantised large-v3-turbo as a "Faster" model: measured, held back (Dec 1, 2026)

**Result: PARTIAL, not shipped.** Machine: M4 Pro MacBook, Metal, run from 19:00 to 19:16 on Dec 1 with other jobs running (load average 26 at the end), so the times are rough. Commit 2b38e8c3. Raw lines: `~/cm-audio-gate-data/runs-0.3.9/{turbo,q5_0,q8_0}-<set>.jsonl` (counts only, no text).

Word error (folded, speech clips of the five audio-gate ASR sets) and seconds of transcription time:

| Set | Turbo | q5_0 | q8_0 |
|---|---|---|---|
| en_primock | 18.37 % / 108 s | 18.60 % / 102 s | 18.14 % / 96 s |
| en_ami | 26.09 % / 62 s | 25.74 % / 52 s | 26.06 % / 69 s |
| vi_mix | 16.62 % / 43 s | 17.40 % / 30 s | 19.09 % / 43 s |
| vi_fleurs | 11.89 % / 36 s | 12.82 % / 33 s | 12.09 % / 32 s |
| vi_farfield | 24.05 % / 63 s | 24.65 % / 52 s | 24.72 % / 47 s |
| **All** | **20.39 % / 313 s** | **20.67 % / 268 s (-14 %)** | **20.81 % / 288 s (-8 %)** |

**Decision (plan section 2, ship rule: faster at the same word error, within 0.5 points).** Pooled, q5_0 is +0.28 points and 14 % faster, but on the three Vietnamese sets it is worse by 0.6 to 0.9 points each (q8_0: up to +2.5 on vi_mix), and the time gain comes from a loaded machine. The rule is per language, so the "Faster" model is **not added in 0.3.9**; it is named in the release text as measured and held back. Not measured: the ThinkPad CPU.
