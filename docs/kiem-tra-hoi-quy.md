# Danh sách kiểm hồi quy (lỗi đã sửa không được quay lại)

Mỗi lỗi sếp từng báo có một dòng ở đây, kèm **cái gì chứng minh nó không quay lại**.
Sửa lỗi mới → thêm một dòng (test tên theo tình huống, hoặc phép đo của cổng kiểm).
Trước khi cài: `cargo test --locked --workspace` xanh **và** `scripts/install-gate.ps1` PASS.

## Tự động (chạy mỗi lần)

| Lỗi sếp từng gặp | Bằng chứng |
|---|---|
| Đóng Claude thì Chrome trong hàng phải tự nhảy ra | `closing_claude_never_brings_queued_chrome_even_right_after_a_click` (core/tests/stage_behaviour.rs) |
| Bấm X / thu nhỏ app khác thì app trong hàng tự nhảy vào | `stage_behaviour.rs`: các test `observe_decision` (parked → GiveFocusBack) |
| Thu nhỏ bay sang phải bị khựng, thẻ biến mất rồi tự hiện | cổng kiểm: `measure-smooth -Populate` ca "minimize to queue", 0 stall > 24 ms |
| Di chuột hàng phải bị khựng | cổng kiểm: ca "queue hover", 0 stall |
| Dynamic Island mở/đóng bị giật | cổng kiểm: ca "island open/close", 0 stall |
| Azr ăn RAM / CPU (mục tiêu ≤ 50 MB, < 0,3 %) | cổng kiểm: `measure-ram.ps1` |
| Ảnh động hàng phải nạp driver GPU (~40 MB) | `queue_cards_are_still_pictures_unless_live_preview_is_turned_on` |
| Cài bản mới khi đang chơi game làm Azr chết giữa trận | cổng kiểm từ chối khi có tiến trình game |
| Thu nhỏ → bấm thẻ hàng phải → thu nhỏ lại ngay thì cửa sổ biến mất | `minimizing_again_right_after_bringing_it_back_goes_to_the_queue` + cổng kiểm ca "quick re-minimize" (LOST = trượt) |
| Client LoL bận tải làm bật chế độ game (Stage tắt suốt lúc mở client) | `lol_client_busy_loading_fullscreen_is_not_a_game` |
| Cứ 4 giây giao diện đứng 65–140 ms (hỏi Wi-Fi trên luồng giao diện) | log `stall` không còn dòng `AzrMenuBar wp=5` |

## Kiểm tay trên máy thật (ghost làm được thì tự làm, không thì ghi rõ "chưa kiểm")

| Lỗi sếp từng gặp | Cách kiểm |
|---|---|
| Vào LoL mất chuột / cửa sổ nhảy loạn | vào trận, Alt+Tab ra vào; log có `gamemode: on`, Stage `nonaktif` |
| Hết trận màn hình trống chỉ còn widget, Alt+Tab không hình | thoát trận; log `gamemode: off`, Stage bật lại không dồn app |
| Alt+Tab trong game không thấy gì | trong trận bấm Alt+Tab: khung Alt+Tab của Azr hiện trên game (nó tự giành focus) |
| Bộ nhớ tạm mờ, không đọc được chữ; bấm ra ngoài không tắt | Win+V trên nền sáng và tối; bấm ra ngoài → đóng |
| Island tải xuống / video lệch, chấm xanh vàng sát nút | xem island khi tải file và khi phát TikTok |
| Chơi game đôi khi tự nhảy ra màn hình nền | đọc log quanh lúc nhảy: `fullscreen: Normal ... pid=<explorer>` và dòng ngay trước |
| Trang Cài đặt lộn xộn | mỗi nhóm: công tắc bật/tắt trước, thông số của nó ngay dưới |
| Bấm thẻ hàng phải mà cửa sổ không lên trước (lệnh đưa lên trước chạy sai luồng) | cổng kiểm ca "quick re-minimize": bấm thẻ phải làm cửa sổ đứng trước |
