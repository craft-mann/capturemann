# Live engine try-out: tinyasr against the Whisper live reader (0.4.2 N1)

- **Date:** 2026-12-30
- **Who:** Claude (no microphone and no loudspeaker: macOS `say` voices and the maintainer's stored recordings read from disk)
- **Machines:** Apple M4 Pro (macOS 26); ThinkPad T490 (i5-8265U, Windows 11, one run, nothing else running)
- **Engines:** tinyasr (github.com/dkaraush/tinyasr, Apache-2.0, `main` of Dec 30; models `en-es-it-pt` and `vi`, Silero VAD) through its C API in a small test program, streaming 100 ms chunks; the live reader of 0.4.1 as shipped (`cm-ai` example `live_delay`: `small`, encoder context fitted, 4 threads, language fixed). The Windows Whisper build uses the release flags of `build-windows.ps1` (a first run without them was 11 times slower and is discarded).
- **Status:** PARTIAL. Generated speech only for the word errors; no checked text of a real recording; one run per cell.

## Generated speech with a known script (word errors)

| Audio | Words | Live reader (`small`) | tinyasr |
| --- | --- | --- | --- |
| English, Samantha, 6 sentences, 2.3 s pauses | 70 | 0 | 0 |
| English, Daniel | 70 | 0 | 1 |
| Vietnamese, Linh, 5 sentences | 75 | 12 | 0 |

## Delay and speed

| | M4 Pro | ThinkPad (Windows) |
| --- | --- | --- |
| tinyasr, word shown after it is spoken (median / p90) | 0.3 / 0.4 s English, 0.4 / 0.6 s Vietnamese | not measured |
| tinyasr, English real-time factor | 7.7 to 8.6 (2 threads, real files) | 3.7 to 4.3 (4 threads) |
| tinyasr, Vietnamese real-time factor | 2.8 to 3.0 (2 threads); 4 threads 59 s in 14 s | 1.4 (4 threads); slowest push 397 ms, chunk 320 ms |
| Live reader, reading time per 4 to 6 s phrase | 0.2 to 0.6 s | 1.0 to 2.7 s (phrase shows about 1.2 s + that after it ends) |

Beam width changes nothing in streaming (greedy). `low_cpu` was far slower and was dropped. Peak memory of the Vietnamese run: 266 MB (test program, 2 threads).

## The maintainer's recordings (no checked text)

Four recordings of 42 to 69 s (English and Vietnamese), microphone track. The two engines differ on 18 to 22 % of words in English and about 19 % in Vietnamese. Differences read by eye: Vietnamese, tinyasr right more often ("nguy kịch", "săn sóc tích cực", "tầng ba", "nhân viên", "phòng kế toán" against "vi kịch", "san sok", "thằng ba", "nhân biên", "phòng kệ"); English level (the live reader right on "outline the next phase"; tinyasr dropped a "thank you"; both wrong on a company name). This is a reading, not a count.

## Not covered

Real speech with a checked text, a nearly silent microphone, music beds, Linux, an Intel Mac, a busy machine, the per-word delay on the ThinkPad, `cargo deny` on the crate. These are the first item of N1 in `specs/plans/release-0.4.2-plan.md`.
