# Kế hoạch

1. **Dọn chỗ**: chuyển bản Node vào `legacy/node/` (giữ lại, chưa xoá). Kiểm tra: thư mục gốc chỉ còn tài liệu.
2. **Lõi Rust** (`src/feed.rs`, `src/model.rs`): parse RSS, nhận dạng link kênh, so sánh video, tạo tin nhắn, kiểm tra cài đặt. Kiểm tra: `cargo test` (port các test của bản Node).
3. **Lưu trữ + bảo mật** (`src/store.rs`, `src/win.rs`): config/state trong `%APPDATA%`, DPAPI, registry tự chạy, log. Kiểm tra: test DPAPI mã hoá/giải mã, ghi/đọc file.
4. **Kiểm tra định kỳ + gửi Zalo** (`src/monitor.rs`, `src/zalo.rs`): nhiều bot, chọn bot theo kênh. Kiểm tra: test chọn bot; chạy thật với kênh @YouTube.
5. **Web API** (`src/server.rs`): các route trong thiết kế + chặn Host/Origin. Kiểm tra: test HTTP thật trên cổng tạm.
6. **Giao diện** (`ui/index.html`): thêm nhiều kênh, mục Bot Zalo, chọn bot theo kênh, công tắc tự chạy. Kiểm tra: Playwright (desktop + điện thoại + chế độ tối), xem ảnh chụp.
7. **Khay hệ thống + 1 bản duy nhất + icon exe** (`src/main.rs`, `build.rs`). Kiểm tra: chạy exe release, nháy lần 2 mở giao diện, menu Thoát.
8. **Đóng gói**: `cargo build --release` → `dist/NotiYouTube.exe` + hướng dẫn cho bạn bè. Kiểm tra: chạy exe từ thư mục khác, dữ liệu vào `%APPDATA%`.
9. **Chuyển dữ liệu của giám đốc**: thêm bot hiện tại (token video-autopilot) qua API. Kiểm tra: *Gửi tin thử* tới Zalo.
10. **Review + bảo mật**, cập nhật README/CLAUDE.md, báo cáo G4 (repo + cách chia sẻ file exe).
