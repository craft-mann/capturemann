# Rà soát bản dịch tiếng Việt của CaptureMann 0.3.9

Đã rà soát 12 chuỗi, với 9 đề xuất chỉnh sửa trong cột “Đề xuất sửa”. Cột “Trạng thái gốc” ghi lại trạng thái trong tài liệu nguồn.

| # | Tiếng Anh | Tiếng Việt hiện tại | Đề xuất sửa | Trạng thái gốc | Lý do |
|---|---|---|---|---|---|
| 1 | Clear voice | Giọng rõ | Làm rõ giọng nói | fuzzy | Tên tuỳ chọn nên diễn đạt chức năng xử lý giọng nói. |
| 2 | Removes background noise and room sound from your voice. Takes longer. The recording itself is not changed. | Loại bỏ tiếng ồn nền và tiếng vang phòng khỏi giọng của bạn. Mất nhiều thời gian hơn. Bản ghi gốc không bị thay đổi. | Loại bỏ tiếng ồn nền và tiếng vang phòng để giọng nói rõ hơn. Quá trình xuất sẽ mất thêm thời gian. Bản ghi gốc được giữ nguyên. | fuzzy | Nêu rõ thao tác xuất mất thêm thời gian và dùng “giọng nói” tự nhiên hơn. |
| 3 | Needs your microphone in the export. | Cần có micrô của bạn trong bản xuất. | Cần chọn âm thanh micrô để xuất. | fuzzy | Điều kiện là có âm thanh từ micrô trong tệp xuất. |
| 4 | Loudness | Độ lớn âm thanh |  | fuzzy |  |
| 5 | Off _(context: loudness level)_ | Tắt |  | fuzzy |  |
| 6 | {lufs} LUFS podcast | {lufs} LUFS podcast | {lufs} LUFS · podcast | fuzzy | Thêm dấu phân cách giữa mức âm thanh và mục đích sử dụng. |
| 7 | {lufs} LUFS broadcast | {lufs} LUFS phát sóng | {lufs} LUFS · phát sóng | fuzzy | Đồng nhất với nhãn mức podcast. |
| 8 | Podcasts and players expect {lufs} LUFS; broadcast uses {broadcast} | Podcast và trình phát mong đợi {lufs} LUFS; phát sóng dùng {broadcast} | Podcast và trình phát thường dùng mức {lufs} LUFS. Phát sóng dùng mức {broadcast} LUFS | fuzzy | Thay cách dịch máy móc “mong đợi” và nêu đầy đủ đơn vị. Ứng dụng điền số −23 vào {broadcast}. |
| 9 | Cut words from a transcript | Cắt các từ khỏi bản chép lời | Xoá đoạn âm thanh bằng cách chọn từ trong bản chép lời | new | Làm rõ thao tác chọn từ sẽ cắt bỏ đoạn âm thanh tương ứng. |
| 10 | {n} word selected, {secs} s | Đã chọn {n} từ, {secs} giây |  | new |  |
| 11 | Cut the selected words from the audio | Cắt các từ đã chọn khỏi âm thanh | Xoá đoạn âm thanh tương ứng với các từ đã chọn | new | Đồng nhất với “Xoá đoạn” trong bảng thuật ngữ. |
| 12 | Bring the cut words back | Khôi phục các từ đã cắt | Khôi phục đoạn âm thanh đã xoá | new | Mô tả tác dụng của nút khôi phục trong phần chọn từ. |

## Ghi chú đối chiếu

- “Làm rõ giọng nói” xử lý âm thanh micrô khi xuất. Câu #3 yêu cầu chọn nguồn âm thanh micrô trong bản xuất.
- “Độ lớn âm thanh” ở #4 và “Tắt” ở #5 phù hợp với ngữ cảnh cài đặt loudness.
- Các chuỗi #9, #11 và #12 liên quan đến việc chọn từ trên bản chép lời để xoá hoặc khôi phục đoạn âm thanh tương ứng. Dùng “Xoá đoạn” theo bảng thuật ngữ của dự án.
- #8 được đối chiếu với giao diện xuất âm thanh. Các biến {lufs} và {broadcast} lần lượt được điền bằng −16 và −23.
