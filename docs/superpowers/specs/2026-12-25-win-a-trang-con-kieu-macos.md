# Win+A: bấm ô nào cũng ở lại trong Azr

Ngày: 25/12/2026 · Trạng thái: **đợt 1 đã duyệt, đang làm**; đợt 2 và 3 chờ sếp duyệt.

## 1. Người dùng thấy gì

### Bây giờ
Sếp mở Win+A, bấm "Tập trung" hoặc "Chia sẻ lân cận": bảng Azr đóng lại, cửa sổ Cài đặt của Windows bật lên. Cảm giác như đang dùng hai hệ điều hành.

Lý do: các ô đó chưa từng có giao diện riêng, code gọi thẳng trang của Windows (`controlcenter.rs`, hàm `click`).

| Ô (đang có trên máy sếp) | Bấm vào hiện giờ ra gì |
|---|---|
| Tập trung | Cài đặt Windows (Thông báo) |
| Chia sẻ lân cận | Cài đặt Windows |
| Chụp màn hình | Công cụ cắt ảnh của Windows |
| Màn hình | Kéo thanh được, bấm ra ngoài thanh không có gì. Ô cỡ nhỏ thì ra Cài đặt Windows |
| Wi-Fi | Bảng của Azr, nhưng mạng mới có mật khẩu lại nhảy sang bảng Windows |
| Bluetooth | Bảng của Azr, nhưng thiết bị không phải âm thanh thì ra Cài đặt Windows |
| Đang phát, Quản lý cửa sổ, Tổng quan, Chế độ tối, Âm thanh, Tiết kiệm pin | Đã làm ngay trong Azr, giữ nguyên |

Các ô chưa bày trên máy sếp cũng ra Windows: Điểm phát sóng, Máy bay, Phản chiếu màn hình, Pin, Hẹn giờ.

### macOS làm thế nào
Theo trang hướng dẫn của Apple: bấm **biểu tượng** để bật/tắt, bấm **tên ô** (hoặc mũi tên) để xem thêm lựa chọn. Ví dụ bấm Tập trung thì hiện danh sách chế độ. Trang Màn hình có độ sáng và công tắc Night Shift. Thanh chụp màn hình có: toàn màn, một cửa sổ, một vùng, quay phim, hẹn giờ, nơi lưu.

### Sau khi làm
| Sếp làm gì | Sếp thấy gì |
|---|---|
| Bấm biểu tượng mặt trăng ở ô Tập trung | Bật/tắt Không làm phiền ngay, ô đổi màu, bảng không đóng |
| Bấm chữ "Tập trung" | Bảng Win+A đổi thành trang Tập trung: Không làm phiền, Trong 1 giờ, Đến tối nay, Đến sáng mai. Có nút ‹ quay lại |
| Bấm "Chia sẻ lân cận" | Trang Chia sẻ: nút "Chọn tệp…", chọn xong hiện mã QR để điện thoại cùng Wi-Fi quét và tải |
| Bấm tên ô "Màn hình" | Trang Màn hình: độ sáng, Chế độ tối, Ánh sáng đêm |
| Bấm "Chụp màn hình" | Thanh công cụ nhỏ ở cạnh dưới: Toàn màn, Cửa sổ, Vùng, Hẹn giờ |
| Muốn trang Windows | Mỗi trang có dòng cuối "Cài đặt … trong Windows" |

**Tùy chọn:** Cài đặt → Trung tâm điều khiển: "Mở trang con trong Azr". Theo luật của fork, mặc định TẮT; máy sếp thì ghost bật sẵn khi cài.

## 2. Chia đợt

1. **Đợt 1: Tập trung, Chia sẻ, Màn hình.** Ba ô khó chịu nhất, dùng chung một khung trang con.
2. **Đợt 2: thanh Chụp màn hình.** Cửa sổ phủ màn hình riêng nên tách ra. Không làm quay phim.
3. **Đợt 3: các ô còn lại.** Nhập mật khẩu Wi-Fi, Điểm phát sóng, Pin. Máy bay và Phản chiếu màn hình chưa chắc làm được.

## 3. Kỹ thuật (đợt 1)

- `crates/core/src/controls.rs`: hàm thuần `tap(kind, vùng bấm, tùy chọn)` trả về Bật/tắt, Mở trang, hoặc Mở Windows. `click` hỏi hàm này thay vì tự quyết.
- `crates/core/src/focus_until.rs` (mới): tính giờ hết hạn cho "1 giờ", "đến tối nay", "đến sáng mai".
- `crates/app/src/cc_page.rs` (mới): khung trang con, theo mẫu `soundmenu.rs` (nút ‹, dòng danh sách, đóng khi bấm ngoài). Không phình `controlcenter.rs`.
- `crates/platform/src/quiet.rs` (mới): đọc và bật/tắt Không làm phiền.
- Chia sẻ dùng lại `sendsrv` và `qr` đang chạy cho Dynamic Island.

**Test viết trước:** `tapping_the_focus_moon_toggles_without_leaving_the_panel`, `tapping_the_focus_name_opens_its_page`, `with_the_option_off_every_tile_acts_as_before`, `until_tonight_asked_at_night_means_tomorrow_evening`, `do_not_disturb_ends_even_if_the_pc_slept_past_the_time`.

**Ngân sách:** mở trang ≤ 24 ms trên luồng giao diện, RAM thêm ≤ 3 MB khi mở và trả lại khi đóng, lúc rảnh không hỏi định kỳ (hẹn giờ chỉ chạy khi có hạn).

## 4. Điều chưa chắc

- **Bật/tắt Không làm phiền:** ghost đã đọc được trạng thái trên máy sếp, **chưa thử ghi**. Microsoft không công bố cách bật/tắt chính thức. Bước đầu của đợt 1 là thử ghi; không được thì báo sếp trước khi làm tiếp. → **Đã thử 25/12: ghi được**, Windows đổi trạng thái thật (`platform/src/quiet.rs`).
- **Ánh sáng đêm:** cũng không có cách chính thức. Không ổn định thì bỏ công tắc này. → **Đã bỏ** ở đợt 1: chỉ có cách sửa thẳng dữ liệu nhị phân trong registry; trang Màn hình có dòng mở cài đặt này trong Windows.
- Các mốc "1 giờ / tối nay / sáng mai" là ghost đề xuất, trang Apple đã đọc không ghi thời lượng.

## Nguồn

- https://support.apple.com/guide/mac-help/mchl50f94f8f/mac
- https://support.apple.com/guide/mac-help/mchlc9d0e1f2/mac
- https://support.apple.com/guide/mac-help/mh26782/mac
