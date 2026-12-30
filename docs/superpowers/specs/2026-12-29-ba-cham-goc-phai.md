# Ba chấm kiểu Mac thay ba nút cửa sổ (bản thử)

Ngày 29/12/2026. Sếp đã xem mẫu và chốt: góc phải. Cùng ngày sếp đổi: bố cục, màu và chức năng theo macOS mới nhất, tức đỏ, vàng, xanh từ trái sang. Có lúc thử vàng, xanh, đỏ, rồi sếp gửi ảnh chốt lại đỏ, vàng, xanh.

## Người dùng thấy
- Cài đặt → Hệ thống → "Ba chấm kiểu Mac trên cửa sổ", mặc định **tắt**.
- Bật: cửa sổ đang dùng có ba chấm che ba nút Windows. Đỏ đóng, vàng thu nhỏ, xanh phóng to hoặc trả lại cỡ cũ như nút Windows (khác Mac, theo ý sếp), giữ Alt (Option) rồi bấm xanh là toàn màn hình. Rê chuột vào thì hiện ×, – và hai tam giác.
- Các cửa sổ phía sau đang nhìn thấy cũng có ba chấm, màu xám như Mac, rê chuột vào thì lên màu, bấm là tác động đúng cửa sổ đó (từ 30/12).
- Đang toàn màn hình: chạm chuột vào góc trên bên phải thì ba chấm hiện (bản gọn, không che nút của trang), rời ra là ẩn; xanh để ra, vàng vẫn thu nhỏ (khác Mac, theo ý sếp).
- App chỉ có hai nút (Riot, Delta Force): chấm xanh màu xám, không bấm được. Trong game thì không vẽ.
- Bấm lệch ra ngoài chấm một chút vẫn ăn, bấm sát góc phải là chấm xanh. Khoảng trống bên trái chấm đỏ không làm gì.
- Tắt: nút Windows hiện lại ngay.

## Giới hạn của bản thử
- Chỉ vẽ khi app trả lời Windows được cả ba nút nằm ở đâu. App không trả lời (Zed, Discord, Zalo): Azr tìm bộ "– □ ×" hoặc "– ×" trong hình góc phải của cửa sổ; không chắc thì giữ nút cũ.
- Game không vẽ.
- Bảng chia màn hình khi rê nút phóng to không hiện nữa, dùng Win+Z.

## Kỹ thuật
- Luật và cách vẽ: `core::window_dots` (hàm thuần). Gọi Windows: `platform::wins::caption`. Điều phối: `app::window_dots`, luồng riêng, một cửa sổ nhỏ nằm ngay trên cửa sổ đang dùng.
- Cửa sổ phía sau: `app::window_dots_behind`, mỗi cửa sổ một miếng che dùng lại được. App chưa trả lời thì hỏi lại mỗi giây, tối đa 4 lần (`asks_behind`).
- Xếp lớp: lấy cửa sổ **nhìn thấy được** gần nhất phía trên làm mốc, vì Windows lờ lệnh khi mốc là cửa sổ ẩn (bộ gõ của Chrome). Cửa sổ phía trước mà vẫn bị che thì nhấc chấm lên (`keep_above`).
- Phóng to, thu lại, quay về từ hàng phải: che ngay ở chỗ đã nhớ, 120 ms sau mới hỏi lại app. Ảnh bay sang hàng phải và thẻ sống trong hàng được vẽ sẵn ba chấm.
- Cửa sổ từ hàng phải hoặc Dock về: ba chấm đặt sẵn dưới hình đang bay, trước khi cửa sổ lên trước (`waits_for`); cửa sổ đi thì giữ ba chấm tới khi khuất (`stays`).
- Toàn màn hình: trình duyệt, VS Code, Explorer, Terminal dùng F11 của chính nó; app khác thì Azr bỏ khung và cho cửa sổ phủ màn hình (`platform::wins::full_screen`), nhớ chỗ cũ để trả lại, kể cả khi tắt Azr.
- Nền miếng che: chép một cột điểm ảnh ngay bên trái cụm nút rồi kéo ngang, nên giữ được đường kẻ và chuyển màu dọc.
- Ngân sách: giao diện đứng ≤ 24 ms (việc hỏi app không chạy trên luồng giao diện), RAM thêm ≤ 1 MB, lúc rảnh chỉ một lần so vị trí mỗi giây (app đang mở hộp thoại bên trong: một lần hỏi lại mỗi giây), tắt thì không chạy gì.
