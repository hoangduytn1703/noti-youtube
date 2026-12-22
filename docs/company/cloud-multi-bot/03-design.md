# Thiết kế: Noti YouTube (Rust, Windows)

## Kiến trúc
- 1 tiến trình, `windows_subsystem = "windows"` (không có console ở bản release).
- **Luồng chính**: icon khay hệ thống (`tray-icon`) + vòng lặp thông điệp Win32.
- **Luồng web**: `tiny_http` trên `127.0.0.1:4730` (cố định, như bản Node), mỗi request 1 thread. Trả `ui/index.html` (nhúng vào exe) và API JSON.
- **Luồng kiểm tra**: ngủ theo chu kỳ, thức dậy sớm khi có lệnh *Kiểm tra ngay* hoặc đổi chu kỳ. Gọi mạng không giữ khoá dữ liệu.
- HTTP ra ngoài: `ureq` (rustls). JSON: `serde`. Thời gian: `time`. Regex: `regex`.
- Windows API (`windows-sys`): DPAPI mã hoá token, registry `HKCU\...\Run` cho tự chạy, MessageBox báo lỗi khởi động.
- Icon: vẽ bằng code (ô đỏ bo góc + tam giác trắng), dùng cho khay và nhúng vào exe qua `build.rs` + `embed-resource` (kèm VERSIONINFO).

## Dữ liệu (`%APPDATA%\NotiYouTube\`)
- `config.json`: `{ bots: [{id, name, token: "dpapi:<base64>", chatIds}], channels: [{id, name, url, enabled, addedAt, botIds: null | [..]}], intervalMin, skipShorts }`. `botIds: null` = tất cả bot.
- `state.json`: `{ resolved, seen, meta, history, lastRunAt }` (giống bản Node; history thêm tên bot đã gửi).
- `app.log`: nhật ký, tự cắt khi quá 1 MB.
- Ghi file kiểu an toàn: ghi `.tmp` rồi đổi tên.

## API (localhost)
`GET /api/ping`, `GET /api/status`, `POST /api/channels {inputs}`, `PATCH /api/channels/:id {enabled?, botIds?}`, `DELETE /api/channels/:id`, `POST /api/bots {name, token, chatIds}`, `PATCH /api/bots/:id {name?, token?, chatIds?}`, `DELETE /api/bots/:id`, `POST /api/bots/:id/test`, `POST /api/bots/:id/updates`, `PUT /api/settings {intervalMin, skipShorts, autostart}`, `POST /api/check`.
Bảo vệ: Host phải là `localhost:4730`/`127.0.0.1:4730`; request ghi phải là JSON và Origin (nếu có) cùng nguồn.

## Chạy 1 bản duy nhất
Không mở được cổng 4730 → gọi `/api/ping`: nếu là Noti YouTube thì mở trình duyệt vào bản đang chạy rồi thoát; nếu là ứng dụng khác thì hiện MessageBox báo cổng bị chiếm.

## Rủi ro
- Exe chưa ký số → SmartScreen cảnh báo; vài phần mềm diệt virus có thể nghi nhầm.
- RSS YouTube trễ vài phút; YouTube có thể chặn tạm nếu chu kỳ quá dày với nhiều kênh.
- Bot dùng chung với video-autopilot: nút *Lấy chat ID* (getUpdates) sẽ "giành" tin nhắn của video-autopilot nếu nó đang chạy.
