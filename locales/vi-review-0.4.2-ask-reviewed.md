# CaptureMann 0.4.2 — Hỏi AI

Đã rà soát 18 chuỗi về lịch sử trò chuyện và câu hỏi mẫu. Đề xuất sửa 7 chuỗi và giữ nguyên 11 chuỗi.

## Bảng đối chiếu cho Claude Code

Chỉ cập nhật bản dịch tiếng Việt ở những dòng có nội dung trong cột **Sửa**. Ô trống nghĩa là giữ nguyên bản dịch hiện tại. Giữ nguyên khóa, ngữ cảnh và biến `{n}` trong cả hai dạng số ít và số nhiều.

| # | English | Context | Tiếng Việt (current) | Sửa |
|---|---|---|---|---|
| 1 | History |  | Lịch sử | |
| 2 | Delete this chat |  | Xoá cuộc trò chuyện này | |
| 3 | More questions |  | Thêm câu hỏi | Xem thêm câu hỏi |
| 4 | Fewer questions |  | Ít câu hỏi hơn | Thu gọn danh sách câu hỏi |
| 5 | Meeting summary |  | Tóm tắt cuộc họp | |
| 6 | Summarize this meeting in five bullet points. |  | Tóm tắt cuộc họp này trong năm ý chính. | Tóm tắt cuộc họp này bằng 5 gạch đầu dòng. |
| 7 | Decisions |  | Quyết định | |
| 8 | List every decision that was made. |  | Liệt kê mọi quyết định đã được đưa ra. | |
| 9 | Action items |  | Việc cần làm | |
| 10 | List the action items and who owns each one. |  | Liệt kê các việc cần làm và người phụ trách từng việc. | |
| 11 | Open questions |  | Câu hỏi còn mở | Câu hỏi chưa được giải đáp |
| 12 | Which questions are still open? |  | Những câu hỏi nào vẫn còn mở? | Những câu hỏi nào vẫn chưa được giải đáp? |
| 13 | Risks and blockers |  | Rủi ro và vướng mắc | |
| 14 | What risks or blockers were mentioned? |  | Đã nhắc đến những rủi ro hoặc vướng mắc nào? | Những rủi ro hoặc vướng mắc nào đã được nhắc đến? |
| 15 | Numbers and dates |  | Con số và ngày tháng | |
| 16 | Which numbers, dates and amounts were mentioned? |  | Đã nhắc đến những con số, ngày tháng và số tiền nào? | Những con số, ngày tháng và số tiền nào đã được nhắc đến? |
| 17 | {n} question / {n} questions |  | {n} câu hỏi | |
| 18 | Ask your recordings |  | Hỏi về các bản ghi của bạn | |

## Ghi chú biên tập

- Dòng 3–4 dùng động từ để phân biệt thao tác mở rộng và thu gọn danh sách câu hỏi mẫu. “Thêm câu hỏi” dễ bị hiểu là tạo câu hỏi mới.
- Dòng 6 giữ cả số lượng và định dạng mà câu lệnh tiếng Anh yêu cầu.
- Dòng 11–12 nói về những câu hỏi chưa được giải đáp trong cuộc họp. “Câu hỏi mở” dễ được hiểu là loại câu hỏi cho phép trả lời tự do.
- Dòng 17 dùng cùng một cách viết `{n} câu hỏi` cho cả hai dạng.
- Dòng 18 đã khớp với tên trang được đề xuất ở bản 0.4.1.
