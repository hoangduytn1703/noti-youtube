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
cargo test                      # 24 test
cargo build --release           # target\release\NotiYouTube.exe
powershell -ExecutionPolicy Bypass -File packaging\package.ps1   # dist\NotiYouTube-<version>-windows-x64.zip
```

Chạy thử với thư mục dữ liệu riêng (không đụng dữ liệu thật):

```powershell
$env:NOTIYT_DATA_DIR = "$env:TEMP\notiyt-dev"; $env:NOTIYT_PORT = "4731"; cargo run
```

`NOTIYT_UPDATE_URL` trỏ chức năng cập nhật sang một server giả (chỉ dùng khi thử).

Bản debug có cửa sổ dòng lệnh để xem log; bản release thì không, log nằm ở `%APPDATA%\NotiYouTube\app.log`.

## Dữ liệu

`%APPDATA%\NotiYouTube\`: `config.json` (bot, kênh, cài đặt; token mã hoá bằng Windows DPAPI), `state.json` (video đã thấy, lịch sử báo), `app.log`.

## Cập nhật

Từ bản 1.1.0, tool tự hỏi GitHub có bản mới không (20 giây sau khi bật, rồi 12 tiếng một lần; hoặc bấm *Kiểm tra bản mới* trong Cài đặt). Có bản mới thì trang hiện thông báo kèm nút **Cập nhật ngay**: tool tải `NotiYouTube.exe` của bản mới, so mã SHA256 với file `.sha256` cùng bản phát hành, thay chính nó và tự khởi động lại. Bot, kênh, cài đặt giữ nguyên. Ai đang dùng 1.0.x thì tải bản mới bằng tay một lần.

## Phát hành bản mới

1. Tăng `version` trong `Cargo.toml`.
2. `powershell -ExecutionPolicy Bypass -File packaging\package.ps1`: tạo `dist\release\` gồm `NotiYouTube.exe`, `NotiYouTube.exe.sha256` và file zip.
3. Tạo release GitHub với tag `vX.Y.Z` và đính kèm **cả 3 file** (thiếu `NotiYouTube.exe` hoặc `.sha256` thì tool không tự cập nhật được):
   `gh release create vX.Y.Z dist\release\* --title "Noti YouTube X.Y.Z" --notes "..."`
