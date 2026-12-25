# Noti YouTube: có gì mới

Mỗi bản một mục `## <phiên bản>`. Mục của bản đang phát hành được đưa nguyên văn vào trang phát hành trên GitHub
và hiện trong tool ở "Có bản mới → Có gì mới", nên viết cho người dùng đọc: ngắn, tiếng Việt, không thuật ngữ.

## 1.1.3

**Mới:**
- **Mục "Đã báo gần đây" gọn hơn:** mỗi trang chỉ hiện 10 thông báo, bấm **Cũ hơn / Mới hơn** để xem tiếp (tool giữ 100 thông báo gần nhất). Muốn 5, 20 hay 50 thông báo một trang thì chọn ở **Cài đặt**.
- **Ẩn được mục Bot Zalo:** bấm **Ẩn mục này** ở góc mục Bot Zalo, hoặc tick **Ẩn mục Bot Zalo** trong Cài đặt. Bot vẫn báo bình thường. Cần thêm, sửa hay xoá bot thì vào Cài đặt bỏ tick rồi lưu. Khi có bot chưa kết nối Zalo, mục này tự hiện lại để bạn không bỏ sót.

## 1.1.2

**Sửa lỗi:**
- **Cập nhật xong trang tự tải lại:** trước đây bấm "Cập nhật ngay" xong, trang đang mở vẫn hiện giao diện của bản cũ cho tới khi bấm F5, nên trông như chưa cập nhật. Giờ trang tự tải lại và báo "Đã cập nhật lên…".

## 1.1.1

**Sửa lỗi:**
- **Hết lỗi "YouTube trả lỗi HTTP 503":** máy chủ của YouTube có những ngày từ chối phần lớn lượt hỏi, làm kênh nào cũng báo đỏ, video mới bị báo trễ và không thêm được kênh. Giờ tool tự thử lại, vẫn không được thì đọc danh sách video của kênh theo đường khác, nên vẫn báo và vẫn thêm kênh bình thường.
- **Kết nối bot Zalo dễ hơn:** thêm bot xong chỉ cần mở Zalo nhắn "hi" cho bot. Tool tự nhận ra tin nhắn, tự lưu bạn làm người nhận và bot nhắn lại "đã kết nối". Không cần bấm "Lấy chat ID" nữa (đó là nút trên trang tool, không phải câu để gõ vào Zalo).

## 1.1.0

**Mới:**
- **Tự cập nhật:** khi có bản mới, đầu trang hiện "Có bản mới…" → bấm **Cập nhật ngay**. Tool tự tải, kiểm tra mã SHA256, tự khởi động lại; bot, kênh, cài đặt giữ nguyên.
- **Báo nhanh hơn:** sửa lỗi YouTube trả danh sách video cũ, làm video mới có lúc bị báo trễ hơn 10 phút.

## 1.0.0

Bản đầu tiên: theo dõi kênh YouTube, có video mới thì bot Zalo nhắn kèm link.
