# Noti YouTube

Tool Windows nhỏ: khi kênh YouTube bạn theo dõi đăng video mới, bot Zalo nhắn cho bạn tên kênh, tiêu đề và link.

- Một file `NotiYouTube.exe` (~4 MB), không cần cài gì thêm. Chạy nền, có icon ở khay hệ thống.
- Giao diện là trang web trên chính máy: **http://localhost:4730** (máy khác không vào được).
- Nhiều kênh (dán nhiều link một lần), nhiều bot Zalo, mỗi kênh chọn báo qua bot nào.
- Đọc RSS công khai của YouTube (không cần API key); gửi qua [Zalo Bot Platform](https://bot.zaloplatforms.com/docs).

## Tải về và dùng

1. Tải file `NotiYouTube-<phiên bản>-windows-x64.zip` ở trang [Releases](https://github.com/hoangduytn1703/noti-youtube/releases/latest), giải nén.
2. Nháy đúp `NotiYouTube.exe`. Lần đầu Windows có thể cảnh báo vì file chưa ký số: bấm *More info* → *Run anyway*.
3. Làm theo [`packaging/HUONG-DAN.txt`](packaging/HUONG-DAN.txt) (có sẵn trong file zip): tạo bot Zalo, thêm bot, lấy chat ID, thêm kênh, bật tự chạy.

## Build

Cần Rust (toolchain `stable-x86_64-pc-windows-gnu` + MinGW có `windres`, hoặc toolchain MSVC).

```powershell
cargo test                      # 17 test
cargo build --release           # target\release\NotiYouTube.exe
powershell -ExecutionPolicy Bypass -File packaging\package.ps1   # dist\NotiYouTube-<version>-windows-x64.zip
```

Chạy thử với thư mục dữ liệu riêng (không đụng dữ liệu thật):

```powershell
$env:NOTIYT_DATA_DIR = "$env:TEMP\notiyt-dev"; cargo run
```

Bản debug có cửa sổ dòng lệnh để xem log; bản release thì không, log nằm ở `%APPDATA%\NotiYouTube\app.log`.

## Dữ liệu

`%APPDATA%\NotiYouTube\`: `config.json` (bot, kênh, cài đặt; token mã hoá bằng Windows DPAPI), `state.json` (video đã thấy, lịch sử báo), `app.log`.

## Phát hành bản mới

Tăng `version` trong `Cargo.toml`, chạy `packaging\package.ps1`, rồi tạo release trên GitHub kèm file zip trong `dist\`.
