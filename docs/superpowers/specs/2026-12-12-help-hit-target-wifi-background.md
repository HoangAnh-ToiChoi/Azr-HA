# Task: sửa hit-test trợ giúp và nền popup mạng

## Phạm vi

Chỉ sửa hai lỗi giao diện đã xác nhận:

1. Bấm dấu `?` trong Cài đặt phải mở phần giải thích, không kích hoạt công tắc của cả hàng.
2. Popup Wi‑Fi và Bluetooth dùng cùng nền than đậm, chữ sáng như bảng clipboard Win+V.

Không đổi hành vi công tắc Wi‑Fi, cách chụp Stage, hay các tối ưu hiệu năng khác.

## Nguyên nhân đã xác định

- Vùng click của hàng bật/tắt phủ qua dấu `?` và được đăng ký sau vùng trợ giúp. Hit-test ưu tiên vùng hàng nên dấu `?` đổi trạng thái công tắc.
- Popup mạng dùng nền kính theo theme sáng; clipboard áp một màu than đậm cố định. Hai bề mặt đang lấy style từ hai nơi khác nhau.

## Cách sửa

- Khi không có popover mở, ưu tiên hit-test vùng `?` trên vùng hàng. Khi popover mở, giữ ưu tiên vùng đóng/nhấn ngoài.
- Đưa màu nền và chữ của clipboard vào helper dùng chung, rồi áp helper đó cho menu mạng; giữ nguyên giao diện menu khác.

## Kiểm tra bằng mắt

- Mở Cài đặt, bấm `?` cạnh một công tắc: giải thích hiện ra và trạng thái công tắc không đổi.
- Đóng giải thích bằng nút đóng và bằng cách bấm ngoài.
- Mở Wi‑Fi và Bluetooth: nền, độ mờ và chữ sáng giống bảng Win+V.
