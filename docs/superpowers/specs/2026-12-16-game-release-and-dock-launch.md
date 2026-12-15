# Game release + Dock launch (16/12/2026)

Sếp báo 4 lỗi trên bản vip pro 2. Bằng chứng lấy từ log `%APPDATA%\Azr\Azr.log*`, code và máy thật.

## 1. Sau khi chơi game, Stage phải trở lại như trước trận

**Người dùng thấy:** vào game, Stage tắt (đúng). Thoát game, Stage bật lại nhưng để **mọi app nằm trên màn hình** (log: `stage: after a game: 4 apps stay on screen`). Sếp phải tự tắt Stage trong Cài đặt (log: `stage: nonaktif` ngay sau `notch: pengaturan` lúc 1797349536, bật lại tay lúc 1797354174).

**Muốn:** thoát game là Stage về **đúng như trước trận**: app đang ở giữa vẫn ở giữa, app đã nằm ở hàng phải quay lại hàng phải theo thứ tự cũ. Trong trận không đụng gì (giữ như bây giờ).

**Gốc:** `app/src/stage.rs` `activate()` khi `QUIET_RESUME` gọi `core::stage::Stage::resume_quiet(on_screen)` — luật hiện tại cố ý "không di chuyển gì", gỡ thẻ của mọi app đang trên màn hình.

**Làm:**
- Lúc game mode tắt Stage (`deactivate` qua `resync`), chụp lại bố cục: `current` (app giữa) và `strip` (các nhóm hàng phải, đúng thứ tự). Lưu trong `app/src/stage.rs`, không ghi đĩa.
- Luật thuần mới trong `crates/core/src/stage.rs`: `Stage::resume_after_game(before_current, before_strip, on_screen, front) -> Change`. App trong `before_strip` còn trên màn hình → về lại hàng phải đúng nhóm, đúng thứ tự (`park`). App giữa trước trận còn sống → ở giữa. App mới mở trong trận → hàng phải, trừ app đang ở trước (`front`). App đã đóng thì bỏ qua. Không có ảnh chụp (Azr khởi động giữa trận) → giữ hành vi cũ `resume_quiet`.
- Thực thi: cất cửa sổ **không hiệu ứng bay**, sau khi màn hình đã về độ phân giải gốc (tái dùng chỗ đang hoãn `reconfigure`/`window_home` — không cất khi còn 1680×1050). Việc cất chạy qua `winops` như đường cất sẵn có, không làm trên luồng giao diện.
- Test (tầng 1, `crates/core/tests/stage_after_game.rs`):
  - `after_a_game_queued_apps_go_back_to_the_strip_in_order`
  - `after_a_game_the_app_on_stage_stays_on_stage`
  - `an_app_opened_during_the_game_goes_to_the_strip`
  - `an_app_closed_during_the_game_is_dropped`
  - `without_a_snapshot_after_a_game_nothing_moves` (giữ test cũ của `resume_quiet` xanh)
- Sửa phụ: `gamemode.rs` không ghi log `game pid=0` khi `mark()` bỏ qua pid 0.

## 2. Vào game: Dock và thanh menu không được giành màn hình với game

**Người dùng thấy:** vào trận, thanh điều hướng và Dock hiện lại / giành màn hình như lỗi lớn đã sửa ở bản 1.8.

**Gốc (log + code):** bản vip pro thêm `taskbar::pause_for_game()` (`platform/src/shell/taskbar.rs:337`). Nó gọi `restore_window` → `ShowWindow(SW_SHOW)` trên taskbar Windows, kích hoạt taskbar, cướp foreground khỏi game. Vòng `fullscreen::poll` thấy shell ở trước → `Normal (was ExclusiveGame)` → `reconfigure applied`, `menubar: dibuat`, `dock: tampil`, re-raise topmost (log 1797351350 → 1797351358 → 1797351369). Bản 1.8 không có hàm này. Nó cũng không giúp gì cho thanh âm lượng (xem mục 3).

**Làm:** gỡ hẳn `pause_for_game`/`resume_after_game` và nhánh gọi trong `app/src/gamemode.rs` (`taskbar_mode` + `TaskbarMode` trong `core/src/gamemode.rs` và test của chúng), trả taskbar về đúng hành vi bản 1.8 (vẫn ẩn suốt trận). Test tầng 1 ở core: `a_game_starting_never_touches_the_taskbar` (thay test `taskbar_mode`).

## 3. Thanh âm lượng/độ sáng Windows không hiện trong game

**Gốc (máy thật):** `D:\Riot Games\League of Legends\Config\game.cfg` có `WindowMode=0` (toàn màn hình độc chiếm) ở 1680×1050. Ở chế độ này game chiếm thẳng màn hình, Windows không vẽ OSD lên trên; muốn vẽ đè phải chèn vào game (Vanguard chặn). Không sửa trong Azr.
**Hướng dẫn sếp:** trong LoL chọn Video → Chế độ cửa sổ → **Không viền (Borderless)**. Khi đó Azr vẫn nhả phím cho Windows, OSD Windows hiện được, và màn hình không đổi độ phân giải nên cửa sổ không bị dồn.

## 4. Docker Desktop mở từ Dock không lên

**Người dùng thấy:** bấm Docker trên Dock, chỉ nháy cửa sổ Terminal. Mở từ tìm kiếm thì được.
**Gốc (log):** `dock: launch candidate C:\Program Files\Docker\Docker\resources\bin\docker.exe`. `crates/core/src/launch_target.rs` `launch_order` xếp mọi app trong danh sách quét (kể cả exe tự dò `listed: false`, tên "docker") lên trước nếu `installed_under` thấy thư mục `Docker` trong đường dẫn. Windows chạy được `docker.exe` (CLI) nên không thử tiếp.
**Làm:** thêm `listed: bool` vào `Installed`; lượt ưu tiên đầu (và khớp tên ở fallback) chỉ nhận mục có trong menu Start (`listed`). `platform/src/launch.rs` điền từ `app.listed`. Test: `docker_cli_under_bin_does_not_outrank_docker_desktop`, `start_menu_shortcut_still_outranks_raw_exe`; mọi test cũ (Delta Force, League, Discord, Steam, VS Code…) phải xanh.

## Ngân sách hiệu năng
- Không thêm việc định kỳ. Ảnh chụp bố cục chỉ là 2 danh sách chuỗi lúc vào game.
- Cất cửa sổ sau game: 1 lần, ngoài luồng giao diện; giao diện đứng ≤ 24 ms; RAM +0.

## Phạm vi file
- Agent **game**: `crates/core/src/gamemode.rs`, `crates/core/src/stage.rs`, `crates/core/tests/stage_after_game.rs`, `crates/app/src/gamemode.rs`, `crates/app/src/stage.rs`, `crates/platform/src/shell/taskbar.rs`.
- Agent **launch**: `crates/core/src/launch_target.rs`, `crates/platform/src/launch.rs`.
- Phiên chính: `docs/kiem-tra-hoi-quy.md`, spec này.
