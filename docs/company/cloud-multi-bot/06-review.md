# Review + bảo mật (22/12/2026)

**Bỏ qua theo yêu cầu giám đốc** ("test lâu quá, skip test"). Agent review độc lập đã chạy một phần rồi bị dừng, chưa có báo cáo.

Đã có trước khi dừng:
- Test HTTP cho các lớp chặn (Host lạ, Origin lạ, body không phải JSON, token không lộ ra API) — đạt.
- Lỗi tìm được khi thử thật: Zalo `getUpdates` không có tin nhắn thì trả `ok:false "Request timeout"` → tool báo lỗi. Đã sửa (`src/net.rs`: coi là danh sách rỗng). Bản sửa này **chưa chạy lại test** (đã build release và đóng gói).

Nên làm sau (nếu muốn): chạy lại review độc lập trên `src/` trước khi gửi exe cho nhiều người.
