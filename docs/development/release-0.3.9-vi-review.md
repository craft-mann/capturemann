# Vietnamese review for 0.3.9 (`locales/vi.po`)

Strings new or changed since 0.3.8. Please correct the *Vietnamese* column; mark anything you change. "fuzzy" = my draft, not yet read by a native speaker. `{n}`, `{secs}` and similar are filled in by the app.

| # | English | Vietnamese (now) | State |
| --- | --- | --- | --- |
| 1 | Clear voice | Giọng rõ | fuzzy |
| 2 | Removes background noise and room sound from your voice. Takes longer. The recording itself is not changed. | Loại bỏ tiếng ồn nền và tiếng vang phòng khỏi giọng của bạn. Mất nhiều thời gian hơn. Bản ghi gốc không bị thay đổi. | fuzzy |
| 3 | Needs your microphone in the export. | Cần có micrô của bạn trong bản xuất. | fuzzy |
| 4 | Loudness | Độ lớn âm thanh | fuzzy |
| 5 | Off _(context: loudness level)_ | Tắt | fuzzy |
| 6 | {lufs} LUFS podcast | {lufs} LUFS podcast | fuzzy |
| 7 | {lufs} LUFS broadcast | {lufs} LUFS phát sóng | fuzzy |
| 8 | Podcasts and players expect {lufs} LUFS; broadcast uses {broadcast} | Podcast và trình phát mong đợi {lufs} LUFS; phát sóng dùng {broadcast} | fuzzy |
| 9 | Cut words from a transcript | Cắt các từ khỏi bản chép lời | new |
| 10 | {n} word selected, {secs} s | Đã chọn {n} từ, {secs} giây | new |
| 11 | Cut the selected words from the audio | Cắt các từ đã chọn khỏi âm thanh | new |
| 12 | Bring the cut words back | Khôi phục các từ đã cắt | new |

## Result (Dec 3)
The maintainer's feedback is in `release-0.3.9-vi-feedback.md`. Applied to `locales/vi.po`: rows 1 to 3 and 6 to 9 and 11 and 12 as suggested, with two changes: row 8 ends with a full stop, and row 9 (the tool name in Settings → Agents & CLI, a short label) is "Xoá đoạn âm thanh theo từ trong bản chép lời" instead of the longer sentence. Rows 4, 5 and 10 accepted as they were. No draft or fuzzy mark is left for 0.3.9 strings (`cm-i18n coverage`: 0 draft).
