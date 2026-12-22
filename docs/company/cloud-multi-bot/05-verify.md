# Kiểm tra (22/12/2026)

Chạy bản release `target\release\NotiYouTube.exe` với thư mục dữ liệu thử (`NOTIYT_DATA_DIR`), không đụng `%APPDATA%` thật.

| Tiêu chí (PRD) | Cách kiểm | Kết quả |
|---|---|---|
| Dán nhiều kênh, kết quả từng dòng | Playwright: 6 dòng (2 kênh thật, 1 dòng trống, 1 trùng theo ID, 1 kênh không tồn tại, 1 link không phải YouTube) | Đạt: 2 thêm, 1 "đã có", 2 lỗi rõ ràng; ô nhập chỉ giữ lại 2 dòng lỗi; mất 1,4 giây |
| Token sai không được lưu | Playwright: thêm bot với token giả | Đạt: "Token không hợp lệ." |
| Token thật | Thêm qua API (token của bot hiện tại) | Đạt: qua `getMe`, lưu dạng `dpapi:...` trên đĩa |
| Chọn bot theo kênh | Playwright: kênh YouTube chỉ chọn "Bot chính"; gửi thật | Đạt: kênh chỉ chọn Bot chính → chỉ Bot chính gửi; kênh "Tất cả bot" → Bot chính gửi được, bot giả báo lỗi `Unauthorized` hiện ngay trên kênh, video vẫn được ghi nhớ (không gửi lại) |
| Token không ra trình duyệt | Test HTTP (`server::tests`) | Đạt: `/api/status` chỉ có dạng che `1234…ken` |
| Trang khác không gọi được API | Test HTTP: Host lạ → 403, Origin lạ → 403, không phải JSON → 400 | Đạt |
| Chỉ 1 bản chạy | Mở exe lần 2 | Đạt: bản 2 thoát sau 0,16 giây, chỉ còn 1 tiến trình |
| Tự chạy khi bật máy | Bật/tắt trên giao diện, đọc registry | Đạt: ghi `"...\NotiYouTube.exe" --background` vào HKCU Run; tắt thì xoá |
| Không có cửa sổ dòng lệnh | Chạy bản release | Đạt (subsystem windows) |
| Giao diện điện thoại + chế độ tối | Playwright 375 px, dark | Đạt: không tràn ngang |
| Unit test | `cargo test` | 17/17 đạt |

## Chưa kiểm
- Bấm tay vào icon khay hệ thống và menu (Mở giao diện / Kiểm tra ngay / Thoát): không tự động hoá được; log không có lỗi tạo icon.
- Khởi động lại máy thật với tự chạy bật.
- Nút "Lấy chat ID" khi có tin nhắn thật (cần người nhắn bot). Đường "chưa có tin nhắn" đã thử qua API với bot thật: lúc đầu Zalo trả lỗi "Request timeout" và tool báo lỗi; đã sửa để hiểu là "chưa có tin nhắn" (xem 06-review.md).
- Hộp thoại khi cổng 4730 bị chương trình khác chiếm (sẽ chặn màn hình nên không chạy tự động).
- Máy Windows khác / tài khoản khác (bạn bè).
