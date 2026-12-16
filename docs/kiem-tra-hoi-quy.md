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
| Thanh âm lượng của Azr giật so với Windows: mỗi lần bấm phím vẽ lại mức cũ rồi mới sang mức mới | `popup_shows_the_level_just_pressed_before_windows_confirms_it` + **kiểm tay**: ở màn hình thường, giữ phím tăng/giảm âm lượng |
| Xem video fullscreen (F11, YouTube, Discord) bấm âm lượng thì hiện thanh Windows thay vì của Azr | `fullscreen_youtube_or_discord_keeps_azr_volume_popup`, `any_game_still_leaves_volume_keys_to_windows` + **kiểm tay**: YouTube fullscreen, rồi vào một trận game |
| Hàng phải hỏi khung hình 10 lần/giây cả khi mọi thẻ đứng yên (tốn CPU) | `still_cards_are_polled_slowly_until_something_moves_or_is_hovered`, `a_playing_video_card_keeps_its_frame_rate` + cổng kiểm `measure-ram` |
| Thẻ động hàng phải đóng mở lại ~285 lần/giờ (mỗi lần tốn CPU, RAM vọt, UI đứng ~30 ms) | `hiding_the_strip_briefly_does_not_close_the_live_previews` + đếm dòng `live capture started` trong log sau vài giờ dùng |
| Cổng cài chép hỏng khi DLL hook đang bị Chrome/Claude giữ (cả lúc trả bản cũ) | `install-gate.ps1` bỏ qua file giống hệt, đổi tên file khoá bị đổi; kiểm: cài khi Chrome đang mở |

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
| Một lần cất Chrome thất bại (cửa sổ nhảy lại đúng lúc) làm mọi lần thu nhỏ Chrome sau đó đi xuống Dock đến hết phiên | Lệnh "từ chối cất" hết hạn sau 20 giây (`chrome_that_would_not_park_is_managed_again_after_a_while`); kiểm tay: thu nhỏ Chrome liên tiếp, vẫn bay sang hàng phải |
| Chỉnh âm lượng khi đang chơi game hiện popup của Windows và làm game văng ra | Phím âm lượng luôn thuộc Azr khi popup tùy chỉnh bật (`volume_keys_stay_with_azr_while_a_game_is_running`); chưa kiểm trong game thật |
| Thoát game xong, hàng phải còn thẻ của cửa sổ đang nằm trên màn hình, thẻ trống và không đóng được | Cửa sổ đã lên màn hình thì rút khỏi hàng chờ (`after_a_match_an_app_whose_window_is_on_screen_no_longer_has_a_queue_card`); kiểm tay: chơi một ván rồi thoát |
| Chơi game: popup âm lượng của Azr không hiện được trên game và mất luôn thanh của Windows | Game nhường phím và popup cho Windows, chỉ video/nhạc toàn màn hình dùng popup Azr (`any_game_leaves_volume_keys_and_popup_to_windows`) |
| Trang Âm thanh trong CC vẽ icon tai nghe cho cả loa (Speakers Realtek, FxSound) | Icon theo tên thiết bị: tai nghe/headset/buds/airpods/tai nghe/hands-free thì icon tai nghe, còn lại icon loa (`realtek_speakers_get_a_speaker_icon`, `bluetooth_headphones_get_a_headphone_icon`, `output_icon_edge_cases`); kiểm tay: mở trang Âm thanh với loa và tai nghe |
| Đổi âm lượng bằng phím/touchpad thì thanh âm lượng trong CC và số % trang Âm thanh đứng yên | CC và trang Âm thanh đăng ký nhận `WM_VOLUME`/`WM_BRIGHT` qua `services::listen`, không kéo ngược thanh khi đang kéo; wiring, kiểm tay: mở CC rồi bấm phím âm lượng, và mở trang Âm thanh rồi đổi âm lượng |
| Bấm ô Wi-Fi trong CC mở bảng Wi-Fi ở góc CC thay vì dưới biểu tượng Wi-Fi trên thanh menu | `menubar::open_wifi_panel` chạy đúng nhánh click Wi-Fi của thanh menu, thanh menu tắt thì giữ `Anchor::Corner`; wiring, kiểm tay: bấm ô Wi-Fi trong CC |
| Sau game (LoL thu màn hình nhỏ): cửa sổ đang trong hàng phải hoặc đã thu nhỏ lúc vào game bị dồn góc trái-trên, không về chỗ cũ | window_home giữ chỗ cũ của cửa sổ vắng mặt (`a_window_that_was_queued_when_the_snapshot_ran_still_goes_home_after_a_match`) và chụp lại chỗ khi Stage trả cửa sổ lúc vào game; chưa kiểm bằng game thật |
| Game độc chiếm màn hình: bấm phím âm lượng/độ sáng không thấy thanh Windows | Azr không nuốt phím, không ẩn OSD (đã điều tra 15/12); Windows thường không vẽ OSD lên game độc chiếm, không phải lỗi Azr |
| Dock: bấm lần 3 (sau khi thu nhỏ xuống Dock) không gọi app lên, còn chạy thêm hiệu ứng thu nhỏ (từ build 1.9) | Cú bấm trong 1,5 s sau khi Dock thu nhỏ luôn là mở lại, chỉ cú bấm thu nhỏ mới được thu nhỏ (`third_dock_click_brings_the_app_back_even_during_the_minimize_animation`, `dock_click_after_dock_minimize_restores`); chưa kiểm trên máy thật |
| Mở app phóng to từ hàng phải bị giật một nhịp lúc đáp (đứng 45–51 ms ở WM_FRONT) | Trả cửa sổ phóng to về sớm 160 ms dưới ảnh bay, hủy popup ngoài lượt WM_FRONT (`maximized_card_is_restored_under_the_flying_picture`); chưa đo trên máy thật |
| Thanh HUD trễ so với số %; thanh Âm thanh trong CC mở ra ở 0, không có số % | Phím liên tục đặt thẳng thanh, CC dùng một công thức núm và cập nhật khi mở, thêm số % (`cc_sound_slider_opens_at_the_current_volume`, `percent_label_rounds_like_the_hud`); chưa kiểm bằng mắt |
| Trong game bấm phím âm lượng/độ sáng không thấy thanh Windows | Trong game mode taskbar chỉ để tự ẩn của Windows, hết game ẩn lại (`during_a_game_the_taskbar_is_left_to_windows_so_its_volume_bar_shows`); chưa kiểm bằng game thật |
| Cửa sổ (Chrome) bị đẩy bay ra mép trái không rõ ai làm | Chỉ chẩn đoán: log `winmove:` khi cửa sổ còn dưới 300 px trong màn hình (`a_window_pushed_mostly_off_the_left_edge_is_reported`); chưa bắt được lần nào |
| Sau game Chrome, Riot Client, VS Code bị gom thành một chồng thẻ ở hàng phải | 1 app/màn hình: app tự vào màn hình sau game rời đi thì mỗi app một thẻ, nhóm do "thêm vào Stage" vẫn gom (`four_apps_left_on_screen_after_a_match_become_four_queue_cards`, `three_shared_screen_apps_still_leave_as_one_group`); chưa kiểm bằng trận thật |
| Mở app từ hàng phải khựng (4 phiên ảnh động mở lúc app đang bay, thả cả loạt sau 30 s) | Không mở ảnh động khi đang bay và 400 ms sau hạ cánh, thả mỗi tick một phiên, log `fly:` (`live_previews_wait_until_the_card_has_landed`); chưa đo trên máy |
| Thẻ Discord/Chrome ở ô 2–5 đứng hình hoặc đen, chỉ ô 1 chạy | Cửa sổ cất chồng cùng góc nên cửa sổ dưới bị Chromium coi là bị che; nay mỗi cửa sổ cất ở một bậc thang riêng dưới thanh menu (`every_parked_window_keeps_a_pixel_of_its_own`, `no_step_is_visible_below_a_26px_menu_bar`); đã thử thật bằng 2 cửa sổ Edge (chồng: 0 khung, bậc thang: ~1000 khung/6 s) |
| Bấm Dock thu nhỏ thì app bên cạnh tự bật lên | Trong 800 ms sau Dock thu nhỏ, đổi foreground không có thao tác của người dùng bị bỏ qua (`dock_minimize_does_not_bring_up_the_neighbour_app`, `a_real_click_on_another_app_right_after_a_dock_minimize_is_honoured`); chưa kiểm trên máy |
| Đổi app bằng hàng phải khựng | App mới bay vào ở 50% lúc app cũ thu nhỏ, 380 ms/slide (~570 ms), hàng phải không ẩn khi đang bay (`switching_apps_overlaps_the_shrink_and_the_fly_in`); chưa đo trên máy |
| Hiệu ứng Dock mất "flow" như bản 1.3 (bấm lúc đang thu nhỏ không bật ngược, mở lại không có hiệu ứng) | Gỡ cơ chế hoãn click; `fx::restore` không còn bị chặn bởi cài đặt "hiệu ứng thu nhỏ = không" khi Dock đã chạy hiệu ứng thu nhỏ, có log từng lý do bỏ qua; kiểm tay: log phải có `fx: animasi restore` sau mỗi lần bấm app đang thu nhỏ |
| Hàng phải "Giữ cửa sổ": bật rồi mở app phóng to thì hàng phải vẫn hiện; video/F11/game thì ẩn; "Tự động ẩn" như cũ | `pinned_strip_stays_visible_when_a_window_covers_it`, `pinned_strip_still_hides_for_fullscreen_and_game`, `auto_hide_strip_hides_when_a_window_covers_it`, `strip_pinned_setting_round_trips`; chưa kiểm trên máy |
| Mở app thì app văng sang trái gần hết khỏi màn hình (log `winmove: chrome.exe old=(-12,40,2572,1452) new=(-2348,52,240,1254)`) | Tự đưa về giữa vùng làm việc, giữ kích thước; đang kéo chuột, đã cất, thu nhỏ hoặc game thì để yên (`a_window_thrown_off_the_left_edge_is_brought_back`, `a_window_the_user_is_dragging_is_left_alone`); thủ phạm chưa rõ, log `park:` và `winmove … showCmd` để bắt lần sau |
| Thoát game tự cất (thu nhỏ) cửa sổ vào hàng phải | Đã gỡ phần "xếp lại bố cục trước trận" (hiểu sai ý sếp 16/12): sau trận Stage bật lại, cửa sổ nằm yên như lúc trong trận (`resume_quiet`, log `after a game: N apps stay on screen`); không được có log `restored N to the strip` |
| Vào game: taskbar Windows bật lên giành focus, Dock/thanh menu vẽ lại đè game (bản vip pro thêm `pause_for_game`) | Gỡ `pause_for_game`, `taskbar.rs` trùng bản 1.8 (943f086); kiểm: log trong trận không có `taskbar: game on` và không có `menubar: dibuat`/`dock: tampil` |
| Thanh âm lượng: ngoài game chỉ thanh Azr; có game (kể cả màn hình chờ dạng cửa sổ) chỉ thanh Windows, không hiện cả hai | `during_a_game_the_volume_popup_stays_with_windows_even_in_a_window`, `without_a_game_a_normal_window_keeps_azrs_popup` |
| Thanh âm lượng/độ sáng Windows không hiện trong LoL | Không phải lỗi Azr: LoL `WindowMode=0` (toàn màn hình độc chiếm). Đổi sang Không viền (Borderless) |
| Docker Desktop mở từ Dock chỉ nháy Terminal (chạy nhầm `resources\bin\docker.exe`) | Chỉ mục có trong menu Start được ưu tiên (`docker_cli_under_bin_does_not_outrank_docker_desktop`, `start_menu_shortcut_still_outranks_raw_exe`) |
| Docker đang chạy ngầm (khởi động cùng Windows), bấm Dock không hiện cửa sổ | Mở bằng link riêng `docker-desktop://dashboard/open` trước (`docker_desktop_running_in_the_background_opens_its_dashboard`); đã thử link trên máy: cửa sổ "Containers - Docker Desktop" hiện ra |
| Thoát game (đổi độ phân giải) thì cửa sổ tự thu nhỏ theo: LoL Client tự thu nhỏ kéo cả Chrome, Claude vào hàng phải (log `fly: start n=3` lúc 1797358327) | App còn trên màn hình sau trận (`loose`) không phải nhóm sếp tạo: một app thu nhỏ chỉ mình nó đi (`after_a_game_an_app_minimizing_itself_does_not_take_the_others_along`, `minimizing_after_a_match_queues_only_that_app_as_its_own_card`, `after_a_game_windows_handing_focus_to_chrome_keeps_claude_on_screen`); nhóm thường vẫn đi cùng nhau (`a_normal_stage_group_still_minimizes_together`); chưa kiểm bằng trận thật |
