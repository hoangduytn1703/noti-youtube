# Noti YouTube

Tool Windows nhỏ: khi kênh YouTube bạn theo dõi đăng video mới, bot Zalo nhắn cho bạn tên kênh, tiêu đề và link.

- Một file `NotiYouTube.exe` (~4 MB), không cần cài gì thêm. Chạy nền, có icon ở khay hệ thống.
- Giao diện là trang web trên chính máy: **http://localhost:4730** (máy khác không vào được).
- Nhiều kênh (dán nhiều link một lần), nhiều bot Zalo, mỗi kênh chọn báo qua bot nào.
- Đọc RSS công khai của YouTube (không cần API key); gửi qua [Zalo Bot Platform](https://bot.zaloplatforms.com/docs).

## Tải về và dùng

1. Tải file `NotiYouTube-<phiên bản>-windows-x64.zip` ở trang [Releases](https://github.com/hoangduytn1703/noti-youtube/releases/latest), giải nén.
2. Nháy đúp `NotiYouTube.exe`. Lần đầu Windows có thể cảnh báo vì file chưa ký số: bấm *More info* → *Run anyway*.
3. Làm theo [`packaging/HUONG-DAN.txt`](packaging/HUONG-DAN.txt) (có sẵn trong file zip): tạo bot Zalo, thêm bot, nhắn "hi" cho bot để kết nối, thêm kênh, bật tự chạy.

## Build

Cần Rust (toolchain `stable-x86_64-pc-windows-gnu` + MinGW có `windres`, hoặc toolchain MSVC). Trên Linux: `cd dev/linux && cargo test` / `cargo run` chạy được phần lõi (không có icon khay).

```powershell
cargo test                      # 28 test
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

GitHub tự build, không cần máy Windows (`.github/workflows/release.yml`):

1. Tăng `version` trong `Cargo.toml` (và `Cargo.lock`, `dev/linux/Cargo.toml`), thêm mục `## X.Y.Z` vào [`CHANGELOG.md`](CHANGELOG.md): mục này thành ghi chú "Có gì mới" hiện trong tool.
2. Commit, `git push origin main`, rồi `git tag vX.Y.Z && git push origin vX.Y.Z`.
3. GitHub chạy test, build, mở thử file exe vừa build, rồi tạo bản phát hành kèm `NotiYouTube.exe`, `NotiYouTube.exe.sha256` và file zip (khoảng 10 phút). Xong là mọi máy đã cài thấy "Có bản mới" và bấm **Cập nhật ngay**.

Build tay trên Windows vẫn được: `packaging\package.ps1` rồi `gh release create vX.Y.Z dist\release\* ...` (phải đủ cả 3 file).
