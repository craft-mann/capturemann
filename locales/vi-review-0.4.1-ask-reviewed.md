# CaptureMann 0.4.1 — Rà soát bản dịch Hỏi AI

Đã rà soát 53 chuỗi. Đề xuất sửa 20 chuỗi và giữ nguyên 33 chuỗi.

## Hướng dẫn áp dụng cho Claude Code

Chỉ cập nhật bản dịch tiếng Việt ở những dòng có nội dung trong cột **Sửa**. Ô trống nghĩa là giữ nguyên bản dịch hiện tại. Đối chiếu cả chuỗi tiếng Anh và ngữ cảnh để phân biệt các mục trùng tên. Giữ nguyên các biến trong dấu ngoặc nhọn.

| # | English | Context | Tiếng Việt (current) | Sửa |
|---|---|---|---|---|
| 1 | Answer a question from your recordings |  | Trả lời câu hỏi từ các bản ghi của bạn | Trả lời câu hỏi dựa trên các bản ghi của bạn |
| 2 | Answers come only from this recording’s transcript, with a time for every point. Nothing leaves this computer. |  | Câu trả lời chỉ lấy từ bản chép lời của bản ghi này, mỗi ý kèm thời điểm. Không có gì rời khỏi máy này. | Câu trả lời chỉ dựa trên bản chép lời của bản ghi này. Mỗi ý đều kèm mốc thời gian. Không có dữ liệu nào được gửi ra ngoài máy. |
| 3 | Answers need a text model. Download one in AI models, then ask again. |  | Câu trả lời cần một mô hình văn bản. Hãy tải một mô hình trong Mô hình AI, rồi hỏi lại. | Để Hỏi AI có thể trả lời, hãy vào mục Mô hình AI, tải một mô hình văn bản rồi hỏi lại. |
| 4 | Answers only from this recording |  | Chỉ trả lời từ bản ghi này | Chỉ dựa vào bản ghi này để trả lời |
| 5 | Anything still open? |  | Còn việc nào chưa xong không? | |
| 6 | Ask |  | Hỏi | |
| 7 | Ask a question about one recording and get an answer from its transcript, with the moment of each statement. |  | Hỏi về một bản ghi và nhận câu trả lời từ bản chép lời của nó, kèm thời điểm của từng ý. | Đặt câu hỏi về một bản ghi. Câu trả lời dựa trên bản chép lời và kèm mốc thời gian cho từng ý. |
| 8 | Ask about this recording |  | Hỏi về bản ghi này | |
| 9 | Ask about this recording… |  | Hỏi về bản ghi này… | |
| 10 | Ask again |  | Hỏi lại | |
| 11 | Ask AI | audio panel tab | Hỏi AI | |
| 12 | Ask AI | inspector tab | Hỏi AI | |
| 13 | Ask AI |  | Hỏi AI | |
| 14 | Ask AI | feature name | Hỏi AI | |
| 15 | Ask AI is off. Turn it on in AI models. |  | Hỏi AI đang tắt. Hãy bật trong trang mô hình AI. | Tính năng Hỏi AI đang tắt. Bạn có thể bật trong mục Mô hình AI. |
| 16 | Ask in your own words. The answer comes from your transcripts, on this computer, and every statement links to the moment it was said. |  | Hãy hỏi theo cách của bạn. Câu trả lời lấy từ các bản chép lời, ngay trên máy này, và mỗi ý đều dẫn đến thời điểm được nói. | Hãy đặt câu hỏi theo cách của bạn. Hỏi AI tìm câu trả lời trong các bản chép lời ngay trên máy này. Mỗi ý đều có liên kết đến đúng đoạn nói về ý đó. |
| 17 | Ask your recordings | page title | Hỏi các bản ghi của bạn | Hỏi về các bản ghi của bạn |
| 18 | Download the search model |  | Tải mô hình tìm kiếm | |
| 19 | Download the search model ({size} MB) |  | Tải mô hình tìm kiếm ({size} MB) | |
| 20 | Download the search model to start. |  | Hãy tải mô hình tìm kiếm để bắt đầu. | |
| 21 | Downloading the search model… |  | Đang tải mô hình tìm kiếm… | |
| 22 | Go to {moment} in this recording |  | Đến {moment} trong bản ghi này | |
| 23 | Indexing your recordings: {done} of {total} |  | Đang lập chỉ mục các bản ghi: {done}/{total} | |
| 24 | It only reads the transcript of the recording you ask about, on this computer; nothing in your library changes. |  | Chỉ đọc bản chép lời của bản ghi bạn hỏi, ngay trên máy này; thư viện của bạn không thay đổi. | Hỏi AI xử lý dữ liệu ngay trên máy này và chỉ đọc bản chép lời của bản ghi bạn hỏi. Nội dung trong thư viện vẫn được giữ nguyên. |
| 25 | New chat |  | Cuộc trò chuyện mới | |
| 26 | No transcribed recordings yet. |  | Chưa có bản ghi nào được chép lời. | |
| 27 | Not found in this recording |  | Không tìm thấy trong bản ghi này | |
| 28 | Not found in your recordings |  | Không tìm thấy trong các bản ghi của bạn | |
| 29 | Off. Nothing is indexed while it is off. |  | Đang tắt. Khi tắt, không có gì được lập chỉ mục. | Đang tắt. Khi tính năng này tắt, ứng dụng không lập chỉ mục cho bất kỳ bản ghi nào. |
| 30 | Open a transcribed recording and use its Ask AI tab: the answer comes from that recording’s transcript, with the moment of each statement. Everything runs on this computer. |  | Mở một bản ghi đã chép lời và dùng thẻ Hỏi AI của nó: câu trả lời lấy từ bản chép lời của bản ghi đó, kèm thời điểm của từng ý. Mọi thứ chạy trên máy này. | Mở một bản ghi đã có bản chép lời rồi chọn thẻ Hỏi AI. Câu trả lời chỉ dựa trên bản chép lời đó và kèm mốc thời gian cho từng ý. Toàn bộ quá trình diễn ra trên máy này. |
| 31 | Open {title} at {moment} |  | Mở {title} tại {moment} | |
| 32 | Questions about one recording |  | Câu hỏi về một bản ghi | |
| 33 | Reading this recording… |  | Đang đọc bản ghi này… | |
| 34 | Reading your recordings… |  | Đang đọc các bản ghi của bạn… | |
| 35 | Remove the search model |  | Gỡ mô hình tìm kiếm | |
| 36 | Search needs its model. Download the search model in AI models, then ask again. |  | Tìm kiếm cần mô hình riêng. Hãy tải mô hình tìm kiếm trong Mô hình AI, rồi hỏi lại. | Hãy vào mục Mô hình AI để tải mô hình cần thiết cho việc tìm kiếm rồi hỏi lại. |
| 37 | Search needs its model. Download the search model in AI models, then ask. |  | Tìm kiếm cần mô hình riêng. Hãy tải mô hình tìm kiếm trong trang mô hình AI rồi hỏi lại. | Hãy vào mục Mô hình AI để tải mô hình cần thiết cho việc tìm kiếm rồi đặt câu hỏi. |
| 38 | Send |  | Gửi | |
| 39 | Show the state of Ask your recordings |  | Xem trạng thái của Hỏi các bản ghi | Xem trạng thái của tính năng “Hỏi về các bản ghi của bạn” |
| 40 | Sources |  | Nguồn | |
| 41 | Stays on this computer |  | Chỉ ở trên máy này | Dữ liệu chỉ nằm trên máy này |
| 42 | Summarize this recording. |  | Tóm tắt bản ghi này. | |
| 43 | The answer could not be read. |  | Không đọc được câu trả lời. | |
| 44 | The closest recordings: |  | Các bản ghi gần nhất: | Các bản ghi liên quan nhất: |
| 45 | The download did not finish. Try again. |  | Việc tải chưa hoàn tất. Hãy thử lại. | Tải xuống chưa hoàn tất. Hãy thử lại. |
| 46 | This recording has no transcript yet. Transcribe it, then ask. |  | Bản ghi này chưa có bản chép lời. Hãy chép lời trước rồi hỏi. | Bản ghi này chưa có bản chép lời. Hãy chép lời bản ghi rồi đặt câu hỏi. |
| 47 | What did we decide about pricing last month? |  | Tháng trước chúng ta đã quyết định gì về giá? | |
| 48 | What did we decide? |  | Chúng ta đã quyết định gì? | |
| 49 | Who owns each next step? |  | Ai phụ trách từng bước tiếp theo? | |
| 50 | Your question |  | Câu hỏi của bạn | |
| 51 | Your recordings are still being indexed. Ask again in a moment. |  | Các bản ghi của bạn vẫn đang được lập chỉ mục. Hãy hỏi lại sau giây lát. | Ứng dụng vẫn đang lập chỉ mục cho các bản ghi của bạn. Hãy hỏi lại sau giây lát. |
| 52 | {done} of {total} recordings are indexed. |  | Đã lập chỉ mục {done}/{total} bản ghi. | |
| 53 | {n} statement(s) were left out because their source did not check out. |  | {n} ý đã bị bỏ vì nguồn của chúng không khớp. | Đã lược bỏ {n} ý vì không xác minh được nguồn trích dẫn. |

## Ghi chú biên tập

- Dòng 11–14 giữ tên tính năng “Hỏi AI”. Dùng “tác nhân AI” cho “AI agent” khi thuật ngữ này xuất hiện. Cả 53 chuỗi đều không nhắc đến tác nhân AI.
- Dòng 17 và 39 dùng cùng tên trang. Dòng 36 dành cho thao tác hỏi lại, còn dòng 37 dành cho lần hỏi đầu tiên.
- Dòng 44 hiểu “closest” theo mức độ liên quan đến câu hỏi. “Gần nhất” dễ khiến người đọc nghĩ đến thời gian ghi.
- Dòng 53 diễn đạt việc xác minh nguồn không thành công, tránh khẳng định nguồn chắc chắn sai.
