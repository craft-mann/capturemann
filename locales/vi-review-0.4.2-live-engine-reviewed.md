# CaptureMann 0.4.2 — Chép lời trực tiếp nhanh (N1)

Đã rà soát 15 chuỗi. Đề xuất sửa 9 chuỗi và giữ nguyên 6 chuỗi.

## Bảng đối chiếu cho Claude Code

Chỉ cập nhật bản dịch tiếng Việt ở những dòng có nội dung trong cột **Sửa**. Ô trống nghĩa là giữ nguyên bản dịch hiện tại. Giữ nguyên biến `{size}`, đơn vị MB, tên riêng và mã giấy phép.

| # | English | Context | Tiếng Việt (nháp) | Sửa |
|---|---|---|---|---|
| 1 | Fast engine |  | Công cụ nhanh | Công cụ chép lời nhanh |
| 2 | Fast engine for the live transcript |  | Công cụ nhanh cho bản chép lời trực tiếp | Dùng công cụ nhanh để chép lời trực tiếp |
| 3 | Shows each word within a second of being spoken, in the languages whose model files are installed (Preview). Off: Whisper reads a phrase after each pause. |  | Hiện từng từ trong vòng một giây sau khi được nói, với các ngôn ngữ đã cài tệp mô hình (bản thử nghiệm). Tắt: Whisper đọc từng cụm sau mỗi quãng nghỉ. | Với các ngôn ngữ đã cài mô hình, mỗi từ sẽ hiển thị trong vòng một giây sau khi được nói ra (thử nghiệm). Khi tắt tùy chọn này, Whisper sẽ chép lại từng cụm từ sau mỗi quãng nghỉ. |
| 4 | A faster reader for the live transcript, on this computer. It reads Vietnamese, English, Spanish, Italian and Portuguese, and the live transcript goes back to the standard reader when the computer cannot keep up. Licence: Apache-2.0; trained on YODAS v3 (CC BY 3.0); Silero VAD (MIT). |  | Bộ đọc nhanh hơn cho bản chép lời trực tiếp, chạy ngay trên máy này. Đọc được tiếng Việt, Anh, Tây Ban Nha, Ý và Bồ Đào Nha; khi máy không theo kịp, bản chép lời trực tiếp quay lại bộ đọc tiêu chuẩn. Giấy phép: Apache-2.0; huấn luyện trên YODAS v3 (CC BY 3.0); Silero VAD (MIT). | Công cụ này chép lời trực tiếp nhanh hơn ngay trên máy của bạn. Công cụ hỗ trợ tiếng Việt, tiếng Anh, tiếng Tây Ban Nha, tiếng Ý và tiếng Bồ Đào Nha. Nếu máy không xử lý kịp, ứng dụng sẽ tự chuyển sang công cụ chép lời tiêu chuẩn. Công cụ sử dụng giấy phép Apache-2.0. Mô hình được huấn luyện trên YODAS v3 (CC BY 3.0). Silero VAD sử dụng giấy phép MIT. |
| 5 | Delete a fast live transcript model |  | Xóa mô hình chép lời trực tiếp nhanh | Xoá mô hình chép lời trực tiếp nhanh |
| 6 | Download ({size} MB) |  | Tải xuống ({size} MB) | |
| 7 | Download a fast live transcript model |  | Tải mô hình chép lời trực tiếp nhanh | Tải xuống mô hình chép lời trực tiếp nhanh |
| 8 | Downloaded |  | Đã tải xuống | |
| 9 | Downloading… |  | Đang tải xuống… | |
| 10 | Fast live transcript |  | Chép lời trực tiếp nhanh | |
| 11 | List fast live transcript models |  | Liệt kê các mô hình chép lời trực tiếp nhanh | |
| 12 | Reads while you record |  | Đọc ngay khi bạn ghi hình | Chép lời ngay trong lúc quay |
| 13 | The fast reader could not keep up, so the standard one reads now. A draft. |  | Bộ đọc nhanh không theo kịp nên bộ đọc tiêu chuẩn đang đọc. Bản nháp. | Công cụ chép lời nhanh không xử lý kịp nên ứng dụng đã chuyển sang công cụ tiêu chuẩn. Bản chép lời này vẫn là bản nháp. |
| 14 | English, Spanish, Italian, Portuguese |  | Tiếng Anh, Tây Ban Nha, Ý, Bồ Đào Nha | Tiếng Anh, tiếng Tây Ban Nha, tiếng Ý và tiếng Bồ Đào Nha |
| 15 | Vietnamese |  | Tiếng Việt | |

## Ghi chú biên tập

- Dòng 1–2 nêu rõ chức năng của công tắc. Dòng 10 giữ tên mục “Chép lời trực tiếp nhanh”.
- Dòng 3 phân biệt hai cách chép lời. Công cụ nhanh hiển thị từng từ trong vòng một giây. Khi tắt tùy chọn này, Whisper chép từng cụm từ sau quãng nghỉ.
- Dòng 4, 12 và 13 dùng “chép lời” để người dùng dễ phân biệt với tính năng đọc văn bản thành tiếng. Dòng 13 cũng làm rõ bản chép lời vẫn là bản nháp sau khi chuyển công cụ.
- Dòng 5, 7 và 12 dùng “Xoá”, “Tải xuống” và “quay” theo bảng thuật ngữ của dự án.
