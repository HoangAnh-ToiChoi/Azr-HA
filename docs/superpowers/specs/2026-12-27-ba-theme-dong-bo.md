# Ba theme kính dùng chung

Sếp duyệt ý tưởng 27/12/2026. Chưa cài khi sếp đang chơi game: xong thì báo, sếp bảo mới cài.

## Người dùng thấy gì

Cài đặt → Giao diện có dòng **Theme Azr**: Tự chỉnh (mặc định, như bây giờ) · Mờ tối · Kính nổi · Pha lê.
Chọn một theme thì **cùng đổi**: Dock (gồm menu, nhãn, ảnh xem trước của nó), Win+A và các trang con, bảng Wi-Fi/Bluetooth, Win+P, Win+V.

| Theme | Trông như |
|---|---|
| Mờ tối | Tối, mờ đều, viền mảnh, không bóng |
| Kính nổi | Màu nền lọt qua, viền sáng, bóng đổ |
| Pha lê | Ít mờ hơn nên trong hơn, bóng đổ, viền đỏ chuyển sang xanh như Dock đang có |

- **Dynamic Island:** thêm lựa chọn "Theo theme" cạnh ba kiểu cũ. Kiểu sếp đang dùng ("Làm mờ") giữ nguyên tới khi sếp đổi.
- **Thanh menu và menu của nó:** không đụng.
- Nền sau bảng sáng (trang web, Zalo) thì kính tự đậm lên để chữ trắng đọc được.
- Chọn theme thì các thanh chỉnh riêng của Dock và nền Win+A được thay bằng dòng nhắc; về "Tự chỉnh" là có lại, giá trị cũ còn nguyên.

Chưa có trong bản này: mép bẻ cong hình phía sau (phải thử và đo trên máy trước).

## Kỹ thuật

- `core/glass_theme.rs`: `GlassTheme`, `look(theme, part, luma)`, `shadow(theme)`.
- `settings`: `glass_theme`, `island_theme`, `Settings::control_center_style()`.
- `app/prefs.rs`: `Role::Panel`; `Role::Dock`/`Role::Notch` hỏi theme trước.
- `app/panel_shadow.rs`: một cửa sổ bóng dùng chung (lớp bóng sẵn có của island), nằm ngay sau bảng đang mở, tự ẩn khi bảng biến mất.
- `ui/glass/panel.rs`: bóng của Dock đi theo khung kính.

## Ngân sách

Mở bảng không khựng thêm quá 2 ms, RAM thêm ≤ 3 MB, không có bộ đếm nào chạy khi mọi bảng đã đóng.

## Bổ sung cho Dock (sếp thêm 27/12)

Ba công tắc trong Cài đặt → Dock, mặc định tắt:

- **Biểu tượng Dock đều nhau:** cắt viền trống trong file icon rồi mới đặt vào ô (`iconplate::plate_even`).
- **Nảy tới khi ứng dụng mở xong:** nảy tới khi có cửa sổ, tối đa 12 giây (`dock/bounce.rs`).
- **Số đỏ báo tin chưa đọc:** đếm thông báo Windows tới sau lần cuối app ở trước mặt. App tắt hẳn thì không hiện, chạy ngầm (Zalo dưới khay) thì có (`dock/badge.rs`, `platform/notices.rs`). Chỉ đọc tên app và giờ, không đọc nội dung. Mỗi 4 giây chỉ xem bộ đếm thay đổi của kho thông báo (dưới 1 ms); bộ đếm đổi mới đọc danh sách (khoảng 70 ms CPU, luồng riêng). Dừng khi đang toàn màn hình.

Giới hạn: số đếm theo thông báo Windows nên có thể khác số trong app; app tắt thông báo thì không có số.
