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
| HUD sáng/âm lượng trễ hoặc không kéo hết; Stage giữ bố cục theo độ phân giải game | So thao tác slider HUD với Control Center ở hai đầu/giữa; Alt+Tab khỏi game sau khi đổi độ phân giải rồi kiểm tra hàng phải trước lần thu nhỏ tiếp theo |
| Thu nhỏ → bấm thẻ hàng phải → thu nhỏ lại ngay thì cửa sổ biến mất | `minimizing_again_right_after_bringing_it_back_goes_to_the_queue` + cổng kiểm ca "quick re-minimize" (LOST = trượt) |
| Bấm app trong hàng phải khi lệnh park của nó chưa trả về làm cửa sổ thật ló dưới animation | `late_park_result_waits_only_for_the_app_flying_in`; kiểm tay: bấm khôi phục liên tiếp sau khi app vừa vào hàng |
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
| Thẻ Chrome trong hàng phải không tiếp tục cập nhật hoặc thẻ app khác thành nền đen | Giữ capture cho các app trong hàng và gắn ảnh live khi có frame; ảnh chụp riêng vẫn làm dự phòng nếu chưa có frame |
| Bảng Wi-Fi/âm thanh/menu sát mép phải, nền trong khó đọc khi có app phía dưới | `menus_and_clipboard_stay_readable_over_any_app`; kiểm tay: mở Wi-Fi trên nền app sáng |
| Alt+Tab trong trận LoL giật (nền kính mờ tính lại theo từng khung hình game) | kiểm tay trong trận: khung Alt+Tab nền tối đặc, hiện ngay |
| Tab ra khỏi trận LoL: Dock lơ lửng giữa màn hình, thanh menu nhỏ (bố cục theo độ phân giải game) | kiểm tay trong trận: Alt+Tab ra, Dock/thanh menu đúng chỗ |
| Alt+Tab lần đầu trong trận không ra, không Alt+Tab vào lại trận được | kiểm tay: Alt+Tab ra và vào lại trận bằng khung của Azr |
| Trung tâm điều khiển (Pha lê) nền trong khó đọc | `control_center_in_crystal_is_dark_but_lighter_than_the_sound_panel` |
| Thẻ Chrome trong hàng phải trắng trơn (ảnh chụp lúc Chrome không vẽ) | `a_white_chrome_card_shows_the_dark_card_instead` |
| Bấm Delta Force (game Garena) trên Dock báo "Please run the program as an administrator" | Dock mở qua lối tắt Start menu trước (giữ quyền admin, mở trình khởi chạy) | test `delta_force_dock_icon_opens_the_garena_launcher_not_the_game_exe` |
| Trong game chạy quyền admin (Delta Force): Alt+Tab hiện khung Windows, tab ra không vào lại được | Trợ lý quyền admin (Cài đặt: "Alt+Tab trong game chạy quyền admin") chuyển Alt+Tab cho Azr và kéo game lên | test `alt_tab_in_an_admin_game_opens_azr_switcher_not_windows` + **kiểm tay trong trận Delta Force** |
| LoL: đang trong trận bị văng ra ngoài liên tục (Focus Lost), thanh menu dựng lại 9 lần/20 s | Khi cửa sổ game đang ở trước, Azr không dựng lại thanh/Dock dù bộ dò toàn màn hình rơi về Normal (`display_guard::game_in_front`) | **kiểm tay trong trận LoL** + log không còn `menubar: dibuat` khi đang trong trận |
| LoL: Alt+Tab trong trận làm văng trận, vào lại bị đá ra liên tục (chỉ khi bật Azr) | Trong trận Alt+Tab trả cho Windows (`switcher::in_game`), Azr không giành cửa sổ | **kiểm tay trong trận LoL** |
| LoL văng trận liên tục khi không bấm gì: mỗi lần game đổi độ phân giải, thanh menu dựng lại và giành focus (log: `menubar: dibuat` khớp `X3D: Focus Lost`) | Chốt chặn tự nhận cửa sổ phủ kín màn hình không phải của Azr (`display_guard::game_in_front`), không cần bộ dò toàn màn hình | **kiểm tay trong trận LoL** + log không có `menubar: dibuat` khi đang trong trận |
| 4 widget nằm giữa màn hình sau khi chơi game (vị trí bị lưu lúc màn hình 1680x1050) | Widget chỉ lưu khi người dùng kéo; dựng lại luôn đọc vị trí đã lưu, không lưu vị trí bị dồn | kiểm tay: vào trận LoL, ra màn hình nền, widget về đúng chỗ |
| Alt+Tab trong trận LoL không thấy ô của trận đấu | Khung Alt+Tab liệt kê cả cửa sổ mà chống gian lận giấu file exe (`enumerate::list_for_switcher`) | **kiểm tay trong trận LoL** |
| Alt+Tab khung Azr trong trận: kẹt chuột ở một vùng, giật, phải tab nhiều lần mới vào lại game | Hướng lai: trong trận Alt+Tab của Windows (`switcher::in_match`); vào lại game không gắn luồng nhập, chạm Alt+Ctrl rồi chờ xác nhận (`focus::gentle_foreground`) | **kiểm tay trong trận LoL**: tab ra không kẹt chuột, vào lại 1 lần là được |
| Sau trận LoL (1680x1050) mọi cửa sổ bị thu nhỏ, dồn sang trái | Azr nhớ chỗ cửa sổ ở độ phân giải thật, về lại thì trả (`window_home`, luật `winrect::squeezed_back`) | test `windows_squeezed_by_a_game_go_back_to_their_place` + **kiểm tay sau trận** |
| Tab ra khỏi trận LoL phải bấm 3 lần mới vào lại được | Lúc game đổi độ phân giải, thanh menu không vẽ lại nữa, đợi game xong mới làm (`menubar::apply_prefs` dừng khi `display_guard::hold()`) | **kiểm tay trong trận LoL** |
| Thoát trận xong bấm Claude (Dock/Alt+Tab) không hiện, phải đóng mở lại | `window_home` không nhớ cửa sổ Stage đang cất, chỉ trả cửa sổ còn nằm trong màn hình nhỏ của game | test `claude_brought_back_by_stage_after_a_match_stays_on_screen` + **kiểm tay sau trận** |
| Cổng kiểm lúc qua lúc trượt: ảnh động hàng phải khựng ~50 ms lặp mãi, CPU tăng | Cửa sổ Windows không cho chụp (System Information) bị thử lại mỗi 30 ms; giờ bị từ chối một lần thì thôi (`stage::next_live_capture`) | test `a_window_windows_refuses_to_capture_is_not_retried_forever` + cổng kiểm |
| Cất cửa sổ vào hàng phải thì Azr khựng ~110 ms (mở luồng chụp ảnh động) | Mở luồng chụp trên luồng riêng, giao diện chỉ nhận kết quả (`capture::open_on_worker`, `Stage::sync_live`) | cổng kiểm (span `live.capture` không còn trên luồng giao diện) |
| Chơi xong thoát game, Stage không bật lại (Alt+Tab trong trận làm Explorer bị coi là game) | Chỉ cửa sổ toàn màn hình riêng + D3D mới là game, màn của Windows không bao giờ (`gamemode::starts_game`); bỏ cách chấm điểm | test `explorer_never_keeps_game_mode_on`, `alt_tab_view_during_a_match_is_never_taken_for_a_game` + **kiểm tay: Stage BẬT, Alt+Tab trong trận rồi thoát game** |
| Stage TẮT: thoát trận thì cửa sổ để nguyên, không bị Azr động vào | Chế độ game không đụng Stage khi Stage tắt (`stage_is_paused`) | test `stage_is_paused_in_game_mode` + **kiểm tay: Stage TẮT, chơi một trận** |
| Tab ra khỏi trận, Dock hiện ở cỡ của game rồi nhảy | Dock, thanh menu, island ẩn tới khi màn hình đứng yên 1 s và đã dựng lại (`policy::surfaces_hidden`, `display_guard::hides_surfaces`) | test `tabbing_out_shows_the_dock_only_after_the_mode_settles` + **kiểm tay trong trận** |
| Chrome 2 cửa sổ, bấm thu nhỏ một cái thì cả hai cùng vào hàng phải | Tuỳ chọn "Thu nhỏ một trong nhiều cửa sổ: Chỉ cửa sổ đó" (mặc định Cả app): thẻ riêng `<app>#<hwnd>` (`stage::minimize_key`, `card_owns`) | `crates/core/tests/stage_window_cards.rs` + **kiểm tay**: 2 cửa sổ Chrome, thu nhỏ một, cái kia ở yên; tắt tuỳ chọn thì như cũ |
| Hết trận LoL, mọi cửa sổ cùng bay vào hàng phải | Stage bật lại sau game giữ nguyên cửa sổ trên màn hình; cửa sổ tự lên trước (client LoL tự bung) được nhận vào màn hình, chỉ lần chuyển của người dùng mới dọn (`Stage::resume_quiet`, `quiet_observe`) | `crates/core/tests/stage_after_game.rs` + **kiểm tay**: hết trận, cửa sổ đứng yên |
| Hết trận bấm LoL trên Dock không hiện client (cửa sổ kẹt ngoài màn hình, Stage không có trong sổ) | Bấm Dock/thẻ/Alt+Tab vào cửa sổ kẹt thì kéo về giữa màn hình, log `stage: rescued` (`rescue_needed`, `park::rescue`) | `a_window_stuck_off_screen_without_a_record_is_brought_back` + **kiểm tay** |

| Bấm liên tiếp thẻ Stage lúc cửa sổ vừa trượt vào | test named repeated_stage_clicks_are_ignored_until_the_restore_handoff_finishes; kiểm tay: đợi cửa sổ vào màn hình rồi bấm thẻ cuối 3–5 lần, không app khác nhảy lên |
| Kéo thanh sáng/âm lượng bị trễ hoặc thumb vượt vị trí click | kiểm tay: click gần hai đầu và kéo nhanh; thanh dừng đúng vị trí, giá trị cuối không bị lệnh cũ ghi đè |
| Fill thanh trượt đứng ở vị trí ban đầu khi kéo vượt mốc đó | Clip bo góc được resize cùng visual; kiểm tay cả Control Center và menu Âm thanh: kéo 0→50→100 rồi 100→50→0 |
| Fill Win+A lệch khỏi núm sau mốc 50% | Cập nhật lại offset, kích thước fill và clip theo cùng track mỗi lần kéo; kiểm tay 0→50→100 và 100→50→0 ở nhiều mức DPI |
| Thẻ Stage cập nhật ảnh dù chọn ảnh tĩnh/không ảnh | `No image` không capture; `Static image` chụp lúc thu nhỏ; `Live` giữ capture cho app ở mặt trước mỗi slot và cập nhật 5 fps. Đổi mode và xác nhận không có timer chụp lại ảnh tĩnh |
| Cửa sổ đóng khi Stage đang bay vào, hoặc game đổi độ phân giải | Đợi flight kết thúc rồi mới dựng lại hàng; trong game không refresh ảnh động; kiểm tay đóng app lúc bay và Alt+Tab khỏi game sau khi đổi độ phân giải |
| Nhiều cửa sổ Chrome/profile bị gộp hoặc không vào hàng Stage khi minimize gần nhau | Giữ khóa thẻ theo HWND từ lúc bắt đầu minimize; burst cùng app vẫn đưa từng HWND vào Stage, burst nhiều app vẫn giữ hành vi show-desktop; kiểm tay mở 3 profile Chrome rồi minimize từng cửa sổ và khôi phục từng thẻ |
| Stage live preview dùng CPU/RAM cao khi chỉ để hàng chờ mở | `Live` giữ capture session nền cho app ở mặt trước mỗi slot, cập nhật 5 fps; các app bị che phía sau không mở session dư. Xác nhận Chrome và các app khác hiển thị đúng nội dung, rồi đo cổng RAM/CPU |
