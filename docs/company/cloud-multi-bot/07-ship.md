# Ship (22/12/2026)

Giám đốc duyệt G4: tạo repo **public**, xoá bản Node cũ, phát hành để bạn bè tải.

- Repo: https://github.com/hoangduytn1703/noti-youtube (public, nhánh `main`).
- Bản phát hành: https://github.com/hoangduytn1703/noti-youtube/releases/tag/v1.0.0 kèm `NotiYouTube-1.0.0-windows-x64.zip` (1.737.579 byte, SHA256 `BAFC4F13C8653A49E6D3AC08D7A8234AC1A0913492C41CCC15DA6B5A63F959CC`).
- Link tải cố định cho bạn bè: https://github.com/hoangduytn1703/noti-youtube/releases/latest/download/NotiYouTube-1.0.0-windows-x64.zip (đã thử tải không đăng nhập: HTTP 200, đủ dung lượng).
- Trước khi push đã rà: không có token, chat ID, dữ liệu (`config.json`, `state.json`, `.env`) trong repo; `.gitignore` chặn các file này.
- `legacy/node/` (bản Node, có token dạng chữ thường trong `.env`) đã xoá khỏi máy, không vào git.
- Bản của giám đốc chạy từ `dist\NotiYouTube.exe`, dữ liệu ở `%APPDATA%\NotiYouTube`.
