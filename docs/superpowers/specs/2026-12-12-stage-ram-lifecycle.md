# Task: giảm RAM cho Stage live preview

## Mục tiêu

Giảm bộ nhớ riêng của Azr khi Stage đang bật, nhất là khi hàng đợi đang ẩn hoặc rỗng, nhưng giữ nguyên ảnh tĩnh và khả năng xem live khi hàng đợi hiện.

## Thay đổi

- Giới hạn tối đa ba cửa sổ live preview trên toàn hàng đợi, thay vì ba cửa sổ cho từng nhóm app.
- Khi thanh Stage ẩn xong, queue rỗng hoặc live preview bị tắt, đóng capture session, thả live GPU device và khôi phục brush về ảnh tĩnh.
- Khi thanh hiện lại, khởi động capture lại.

## Kiểm tra

- Không chạy test theo yêu cầu người dùng.
- Kiểm tra build release; sau đó người dùng có thể đối chiếu RAM khi Stage hiện, ẩn và rỗng, đồng thời kiểm tra ba thẻ đầu live và các thẻ còn lại dùng ảnh tĩnh.
