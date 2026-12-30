# Thấy lỗi gì thì mở file nào

Bản đồ bấm được: `node floorplan/serve.mjs`, mục **Flows**. File này là bản tra nhanh.
Đường đi chung: Windows báo sự kiện → `app` → hỏi luật ở `core` → `platform` gọi Windows.
Sai **quyết định** (đáng lẽ phải cất, phải hiện) thì sửa `core`. Đúng quyết định mà **không xảy ra trên máy** thì xem `platform`.

Viết tắt: `app/` = `crates/app/src/`, `core/` = `crates/core/src/`, `platform/` = `crates/platform/src/`.

| Thấy trên màn hình | Mở đầu tiên | Rồi tới | Tìm trong log |
|---|---|---|---|
| Lòi nút Windows ở app phía trước | `app/window_dots.rs`: `front`, `look` | `platform/wins/caption.rs`: `button_at` | `dots:` |
| Lòi nút Windows ở app phía sau | `app/window_dots_behind.rs`: `sync`, `dress` | `core/window_dots.rs`: `behind`, `asks_behind` | `dots:` |
| Ba chấm mất dù log vẫn chạy | `platform/wins/caption.rs`: `keep_above`, `seen_above` | `core/window_dots.rs`: `neighbour` | không có, phải xem thứ tự xếp lớp |
| Ba chấm lệch chỗ | `core/window_buttons.rs` | `core/window_dots.rs`: `Place` | `dots:` |
| Đổi màu, thứ tự, khoảng cách, việc của từng chấm | `core/window_dots.rs`: `ORDER`, `PITCH`, `act`, `paint` | | |
| Thu nhỏ không vào hàng phải | `app/stage_minimize.rs`: `on_minimize`, `queue_minimize` | `core/stage.rs`: `minimize_route` | `stage:` |
| Bấm thẻ mà app không ra, hoặc giật lúc đáp | `app/stage.rs`: `activate_strip_at`, `apply`, `finish_fly` | `platform/wins/park.rs`: `unpark` | `fly:`, `stage:` |
| Gõ không ăn, focus nhảy về màn hình nền | `app/stage.rs`: `observe_now` | `app/stage_minimize.rs`: `give_focus_back` | `stage:` |
| Mục trên thanh menu bấm không ăn, thừa hoặc thiếu mục | `app/menubar.rs`: `pick`, `app_rows` | `core/app_menu.rs`: `kind`, `keys` | `menubar:` |
| Thông báo Zalo sai chỗ | `app/app_notices.rs` | `core/notice_spot.rs`: `KNOWN` | `notices:` |
| Thao tác ở màn này mà app màn kia bị cất | `app/stage_screens.rs` | `core/stage_screens.rs`: `elsewhere`, `beside` | `stage:` |
| App tự nhảy ra khỏi hàng phải | `core/stage.rs` | `core/tests/stage_behaviour.rs` | `stage:` |
| Cửa sổ văng ra ngoài màn hình | `app/winmove_log.rs` | `platform/wins/park.rs`: `rescue` | `winmove:` |
| Bấm Dock sai việc | `core/stage.rs`: `dock_click` | `app/dock/mod.rs`: `on_click` | `dock: klik` |
| Dock mở nhầm chương trình | `core/launch_target.rs` | `app/dock_launch.rs` | `dock:` |
| Mục Tải về trên Dock | `core/downloads_list.rs` | `app/dock/downloads.rs` | |
| Biểu tượng Wi-Fi sai | `app/menubar.rs`: `draw_wifi`, `T_SIG` | `platform/radio.rs`, `platform/wifi.rs` | |
| Win+V: dán, xóa dòng | `app/clip_panel.rs` | `platform/clipboard.rs` | |
| Alt+Tab | `app/switcher.rs` | `app/mission.rs` | |
| Phím âm lượng, thanh HUD | `core/hud/keys.rs` | `app/hud.rs` | |
| Azr đè lên game, văng trận | `core/visibility/fullscreen_state.rs` | `app/gamemode.rs`, `app/display_guard.rs` | `fullscreen:`, `gamemode:` |
| UniKey sai V hoặc E | `core/game_typing.rs` | `app/game_typing.rs` | `typing:` |
| Cửa sổ lệch chỗ sau trận | `app/window_home.rs` | `core/winrect.rs` | |
| Thêm dòng Cài đặt | tìm chữ `window_dots` trong `core/settings.rs` | `app/settings_win.rs`, `app/settings_help.rs`, `core/i18n.rs` | |
| Khựng | dòng `stall` và `span` trong log | `app/stall.rs` | `stall`, `span` |

Log: `%APPDATA%\Azr\Azr.log`, bản trước là `Azr.log.1`. Lỗi cũ đã sửa: `docs/kiem-tra-hoi-quy.md`.
