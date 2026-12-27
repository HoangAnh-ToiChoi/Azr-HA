# Bảng lịch và thông báo kiểu Azr (bấm đồng hồ)

Trạng thái: **chờ sếp duyệt**, chưa viết code.

## Người dùng thấy gì

| | Trước | Sau (khi bật tuỳ chọn) |
|---|---|---|
| Bấm đồng hồ | Azr gõ hộ Win+N, Windows mở hai khung của nó | Mở một bảng của Azr, cùng nền kính với Win+A |
| Win+N | Bảng Windows | Giữ nguyên, làm đường lui |

Từ trên xuống, trong **một** tấm kính:

1. **Thông báo:** gom theo app, mới nhất trước. Rê chuột vào có nút X để xoá một cái; có "Xoá tất cả". Bật Không làm phiền thì hiện một dòng nhỏ kèm công tắc.
2. **Lịch tháng:** tên tháng, ngày theo ngôn ngữ đang chọn, hôm nay là vòng tròn màu nhấn. Mũi tên hoặc lăn chuột để đổi tháng, bấm tên tháng để về hôm nay.
3. **Sự kiện của ngày đang chọn**, lấy từ Lịch Windows. Không có quyền hoặc không có sự kiện thì ẩn phần này.
4. **Tập trung:** nút mở trang Tập trung sẵn có của Win+A.

Esc, bấm ra ngoài, hoặc bấm lại đồng hồ thì đóng.

## Giới hạn đã biết

- Bấm một thông báo chỉ **mở được app**, không nhảy đúng cuộc trò chuyện như bảng Windows: API đọc thông báo không cho kích hoạt lại nội dung gốc. Nút trả lời trong thông báo cũng không có. Cần thì dùng Win+N.
- Đọc thông báo cần quyền của Windows. Máy sếp: chương trình thường đọc được (đã thử 27/12, chỉ đếm số lượng). Bản thân `azr.exe` chưa thử. Bị từ chối thì phần thông báo hiện một dòng dẫn tới Cài đặt Windows, lịch vẫn chạy.
- Không ghi nội dung thông báo vào log hay ổ đĩa.

## Kỹ thuật

- `core/src/notice_center.rs` (mới): gom nhóm, sắp thứ tự, giới hạn số dòng, chọn ngày, đổi tháng. Dùng lại `island::calendar::{grid, shift_month, weekday_labels}`.
- `platform/src/notices.rs` (mới): `UserNotificationListener`: đọc, xoá một, xoá hết. Chạy trên luồng phụ.
- `app/src/clock_page.rs` (mới): vẽ bằng `page_draw`, nền `page_look`, sự kiện từ `platform::agenda`.
- `app/src/menubar.rs`: nhánh `CLOCK` hỏi tuỳ chọn; tắt thì vẫn `Win+N`.
- Cài đặt: `clock_panel_azr`, **mặc định tắt**, cùng kiểu dòng với `win_p_azr`.

## Test viết trước

- `clicking_the_clock_opens_windows_panel_unless_the_option_is_on`
- `notifications_group_by_app_newest_first`
- `removing_the_last_notification_of_an_app_removes_its_group`
- `next_month_from_december_goes_to_january_next_year`
- `selected_day_stays_valid_in_a_shorter_month`
- `denied_access_still_shows_the_calendar`

## Ngân sách

- Mở bảng: giao diện đứng ≤ 24 ms. Các bảng con hiện đang vượt mức này, nên đọc thông báo và sự kiện phải ở luồng phụ, bảng hiện trước rồi dữ liệu điền sau.
- RAM thêm ≤ 3 MB khi mở, trả lại khi đóng. Đóng thì không đọc gì (CPU 0).
- Tối đa 30 thông báo được vẽ.

## Ngoài phạm vi

Nâng cấp kính (bóng đổ, khúc xạ) là việc riêng.
