# Brief: noti-youtube lên cloud, nhiều kênh, nhiều bot

## Hiện trạng
- Node 24, không thư viện ngoài. `index.js` (lõi + vòng lặp kiểm tra), `server.js` (API JSON), `public/index.html` (giao diện vanilla JS, sáng/tối, chạy được trên điện thoại).
- Dữ liệu trên đĩa: `.env` (1 token bot), `config.json` (kênh, người nhận, chu kỳ), `state.json` (video đã thấy, lịch sử báo).
- Chạy trên máy: `start.bat` → http://localhost:4730, kiểm tra RSS mỗi 10 phút. 12 test (`node --test`), đã kiểm tra giao diện bằng Playwright.
- Gửi Zalo thật đã chạy. Bot đang dùng chung với video-autopilot (bên đó đọc tin nhắn bot bằng `getUpdates`).

## Mục tiêu
1. **Nhiều kênh**: hiện đã thêm được nhiều kênh nhưng từng cái một → cho dán nhiều link một lần.
2. **Nhiều bot Zalo**: mỗi bot có token và người nhận riêng; mỗi kênh chọn báo qua bot nào.
3. **Chạy 24/24 không cần bật máy**: repo GitHub private + deploy Vercel.

## Sự thật về Vercel (đã đọc docs, 12/2026)
- Vercel **không giữ chương trình chạy liên tục** như trên máy bạn. Muốn chạy 24/24 thì Vercel phải được "gọi" định kỳ.
- Gói miễn phí (Hobby): *Cron Jobs* chỉ chạy **1 lần/ngày**. *Vercel Schedules* (đang **Beta**) cho chạy tối đa **15 phút/lần**, có thể lệch tới 15 phút, giới hạn 5.000 lần chạy/tháng (15 phút/lần ≈ 2.900 lần → đủ).
- Vercel **không có ổ đĩa lưu file** → `config.json`/`state.json` phải chuyển vào database.
- Web nằm trên Internet → **bắt buộc có mật khẩu**, nếu không ai có link cũng thêm/xoá kênh, xem token được.

## Các phương án chạy 24/24
| | Cách | Độ trễ báo | Chi phí |
|---|---|---|---|
| **A (đề xuất)** | YouTube tự đẩy thông báo (WebSub) về web khi kênh đăng video + kiểm tra dự phòng 15 phút/lần | khoảng 1-5 phút (push trượt thì ≤ 30 phút) | 0đ |
| B | Chỉ kiểm tra 15 phút/lần | 15-30 phút + vài phút trễ RSS | 0đ |
| C | Vercel Pro, kiểm tra mỗi phút | 1-5 phút | 20 USD/tháng |

## Ràng buộc
- Repo **private** `hoangduytn1703/noti-youtube`. Commit/push/deploy chỉ sau khi duyệt G4.
- Token bot lưu trong database, **mã hoá**, không bao giờ gửi về trình duyệt.
- Không bật webhook Zalo (sẽ phá cách video-autopilot đọc tin nhắn bot).
- Database lấy qua Vercel Marketplace (gói miễn phí), tạo mới, không dùng chung DB của dự án khác.

## Đo thành công
- Kênh đăng video → tin Zalo tới trong ≤ 5 phút (A) hoặc ≤ 30 phút (B); không gửi trùng, không sót.
- Dán 10 link kênh một lần, thêm xong dưới 1 phút.
- Không có mật khẩu thì không xem/sửa được gì.
