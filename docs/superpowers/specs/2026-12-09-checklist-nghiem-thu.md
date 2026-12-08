# Checklist nghiệm thu đợt 2 — sếp chạy trên máy thật

Cài bản build mới (thư mục `dist\build-…\Azr-…\azr.exe`), thoát Azr cũ trước khi chạy bản mới.
Mặc định mọi thứ như cũ; cái mới phải **bật trong Cài đặt** mới thấy.

## 0. Không đổi gì khi chưa bật (làm trước)
- [ ] Mở Azr bản mới với cài đặt hiện tại: Dock, thanh trên, Island, Stage, Launchpad, Alt+Tab chạy như trước.

## D. Chuột trong LoL (sửa thẳng)
- [ ] Chơi 1 trận ~10 phút: chuột không mất, đưa ra 4 mép kéo camera bình thường.
- [ ] Alt+Tab ra Windows rồi vào lại: vẫn có chuột. Dock/Island không đè lên game.
- [ ] Thoát game: Dock/thanh trên/Island hiện lại ngay.
- [ ] Xem video F11 trên Chrome rồi thoát F11: Dock hiện lại trong khoảng 1 giây.
- Nếu còn lỗi: gửi ghost file `%APPDATA%\Azr\Azr.log` (giờ log ghi rõ app nào, kiểu toàn màn hình nào).

## G. Bấm icon Dock (sửa thẳng) — khi app **chưa chạy**
- [ ] League of Legends, Discord, Windows Terminal, Claude, Zalo: bấm icon là mở được.
- [ ] Chrome, VS Code: vẫn mở như trước (không mở nhầm web app YouTube).
- [ ] App đang nằm trong hàng bên phải của Stage: bấm icon Dock thì nó quay lại màn hình.

## I. Phím Windows (sửa thẳng)
- [ ] Bấm Win nhiều lần, kể cả lúc Stage đang trượt cửa sổ: luôn mở Launchpad, không bật menu Start của Windows.
- [ ] Win+E, Win+D, Win+Tab, Alt+Tab, Ctrl+Shift+Esc vẫn bình thường.

## J. Gõ tiếng Việt trong Launchpad / Tìm kiếm (sửa thẳng)
- [ ] Gõ có dấu bằng Telex của Windows và bằng Unikey/EVKey: khung gõ hiện ngay tại ô tìm, không nhảy lên góc trái.

## E + H. Stage (Cài đặt → Quản lý cửa sổ)
Bật: **Số app trên màn hình chính = 3**, **Bấm thu nhỏ (—) thì đưa app vào: Hàng bên phải**, **Kiểu chuyển cảnh: Lần lượt**, **Khi hàng bên phải đầy: Xuống Dock**. Tắt **Tạm dừng nội dung của ứng dụng nền**.
- [ ] YouTube trên Chrome vào hàng bên phải vẫn nghe tiếng.
- [ ] 3 app dạng cửa sổ cùng nằm trên màn hình chính; mở app thứ 4 thì app dùng lâu nhất sang phải.
- [ ] Phóng to 1 app: chỉ còn nó trên màn hình chính.
- [ ] Bấm — : cửa sổ **trượt sang phải** vào hàng, không rơi xuống dưới.
- [ ] Bấm thẻ trong hàng: app đang hiện trượt sang phải **trước**, rồi app được chọn trượt vào **từ bên phải** (không mọc từ dưới lên).
- [ ] Phóng to → vào hàng → ra hàng → ❐: thanh tiêu đề nằm dưới thanh menu, kéo được; lặp 5 lần không trôi.
- [ ] Hàng đầy: app cũ nhất xuống Dock, bấm icon Dock mở lại đúng chỗ.

## B. Thanh trên cùng (Cài đặt → Dynamic Island → Hoạt động: **Ẩn khi phóng to**)
- [ ] Phóng to Chrome: thanh trượt lên ẩn, Chrome lên sát mép trên.
- [ ] Chạm mép trên: thanh hiện; mở bảng âm thanh/wifi thì thanh không ẩn tới khi đóng.
- [ ] ❐ / thu nhỏ / đóng Chrome: thanh hiện lại.

## F. Island (Cài đặt → Dynamic Island → Hiện: **Lời chào và thông tin**, Lời chào khi đang phát nhạc: **Thông tin bài gọn**)
- [ ] Phát YouTube: Island giữ nguyên khung lời chào, hiện ảnh vuông bo góc + **"Tiêu đề · Kênh"** ở giữa + nút ⏯.
- [ ] Bấm ⏯ dừng/phát đúng; dừng 5 giây thì quay về lời chào.
