# PRD: Noti YouTube bản Windows (Rust), nhiều kênh, nhiều bot

**Đổi hướng (22/12, giám đốc chốt):** không lên Vercel. Chạy trên máy, đóng gói thành tool Windows (Rust, không Electron) để gửi bạn bè tải về dùng. Brief cũ (`01-brief.md`) giữ làm lịch sử.

## Người dùng
- Giám đốc và bạn bè: tải `NotiYouTube.exe`, nháy đúp là chạy, tự nhập bot Zalo của mình. Không cần cài Node/Rust.

## Tính năng (MVP)
1. **Thêm nhiều kênh một lần**: ô nhập nhiều dòng, mỗi dòng một link/@tên kênh/link video. Báo kết quả từng dòng (thêm được / lỗi gì / đã có).
2. **Nhiều bot Zalo**: thêm/sửa/xoá bot (tên, token, danh sách chat ID). Khi thêm, kiểm tra token bằng `getMe`. Nút *Gửi tin thử*, nút *Lấy chat ID* (nhắn bot 1 tin rồi bấm).
3. **Chọn bot cho từng kênh**: mặc định *Tất cả bot* (kể cả bot thêm sau); có thể chọn một vài bot.
4. **Tool Windows**: 1 file `.exe`, chạy nền, icon ở khay hệ thống (menu: Mở giao diện, Kiểm tra ngay, Thoát). Nháy đúp `.exe` lần nữa thì mở giao diện chứ không chạy bản thứ hai.
5. **Tự chạy khi bật máy**: công tắc trong Cài đặt.
6. Giữ nguyên các tính năng cũ: không báo lại video cũ, bật/tắt từng kênh, kiểm tra ngay, lịch sử đã báo, bỏ qua Shorts, chu kỳ 1-1440 phút (mặc định 5).

## Tiêu chí chấp nhận
- Dán 10 link (có dòng trống, dòng trùng, dòng sai) → thêm đúng các kênh hợp lệ, mỗi dòng có kết quả rõ.
- Token sai → không lưu bot, báo "Token không hợp lệ".
- Video mới của kênh gán cho bot A → chỉ bot A gửi; kênh "Tất cả bot" → mọi bot gửi.
- Token không bao giờ trả về trình duyệt (chỉ dạng che), lưu trên đĩa ở dạng mã hoá của Windows (DPAPI).
- Giao diện chỉ mở được từ chính máy (127.0.0.1), trang web khác không gọi được API.
- Không có cửa sổ dòng lệnh; tắt/mở lại máy (bật tự chạy) thì tool chạy lại và không báo trùng.

## Ngoài phạm vi (để sau)
- Ký số file `.exe` (Windows sẽ cảnh báo SmartScreen lần đầu: *More info → Run anyway*).
- Tự cập nhật phiên bản, bản cho macOS/Linux, ra lệnh qua chat Zalo.
