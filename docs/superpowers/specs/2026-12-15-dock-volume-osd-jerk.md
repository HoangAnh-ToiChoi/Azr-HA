# Dock bấm lần 3, âm lượng CC/HUD, thanh Windows trong game, giật khi mở app phóng to, cửa sổ bay trái

Ngày 15/12/2026. Gốc: nhánh `fix/hud-volume-smooth` (bản 8 đang cài). Điều tra bởi 5 agent Haiku, Opus tổng hợp.

## S1 — Dock: bấm lần 3 không gọi app lên (agent Sonnet "dock-stage")
**Người dùng:** bấm icon app đang ở hàng phải → app bay ra (đôi khi phải bấm 2 lần). Bấm lần 2 → thu nhỏ xuống Dock. Bấm lần 3 → app **không lên**, thay vào đó chạy thêm một hiệu ứng thu nhỏ. Bản 1.3, 1.7 và 1.8 không bị lỗi này.
**Bằng chứng:**
- Log pid 11740: `1797319269 klik VS Code -> MinimizeToDock` rồi `-> Open` trong cùng giây. Cả hai đều in `fx: animasi minimize (420 ms)`, tức cú bấm Open đã sinh ra một lần thu nhỏ.
- Lỗi chỉ có từ build 1.9 (c3c96ff). Commit này thêm `crate::stage::allow_next_minimize(target)` và `cancel_minimize_bypass` ở `crates/app/src/dock/mod.rs` khoảng dòng 1866–1880. Khe bypass của CBT hook (`stage_cbt_hook.rs:102`, `crates/minimize-hook`) cho lần thu nhỏ từ Dock đi thẳng, không qua Stage.
- Bản 1.8 để CBT hook bắt lần thu nhỏ, Stage hoàn tất nó (`queue_minimize` → `complete_minimize`).
- Nghi vấn kèm theo: bấm lần 3 rơi vào lúc hiệu ứng thu nhỏ 420 ms còn chạy. Lúc đó cửa sổ chưa ở trạng thái minimized, nên `activate_target` đi nhánh `focus::activate`, và nhánh này thu nhỏ cửa sổ nếu nó đang ở foreground (`platform/src/wins/focus.rs` khoảng 96–100).

**Phải làm:**
1. Đọc kỹ luồng bấm Dock → thu nhỏ → khôi phục ở `dock/mod.rs`, `fx.rs`, `stage.rs` (`allow_next_minimize`), `stage_minimize.rs` (`queue_minimize`, echo `min.own`) và `focus.rs`. So với `git show 32b6d7f:crates/app/src/dock/mod.rs`.
2. Chốt gốc. Sửa tối thiểu sao cho bấm lần 3, kể cả khi bấm ngay lúc hiệu ứng thu nhỏ đang chạy, **luôn đưa app lên**.
   - Ưu tiên trả luồng thu nhỏ từ Dock về cách của 1.8, nếu chứng minh được bypass là nguyên nhân.
   - Hoặc thêm vào `dock_click` một trạng thái "đang thu nhỏ", để cú bấm khi đó là khôi phục.
   - Luật đặt trong `core::stage::dock_click`, kèm test.
3. **Test tầng 1:** `third_dock_click_brings_the_app_back_even_during_the_minimize_animation`, `dock_click_after_dock_minimize_restores`.
4. Bấm lần 1 phải bấm 2 lần: nghi do build 1.9 bỏ `fly_spare` khi sửa lỗi bóng tối. **Không** khôi phục `fly_spare` nếu chưa có bằng chứng. Chỉ ghi nhận trong báo cáo.

## S2 — Giật khi mở app phóng to từ hàng phải (cùng agent "dock-stage", làm sau S1)
**Người dùng:** bấm thẻ ở hàng phải: app cửa sổ thường lên mượt, app phóng to toàn màn hình thì giật một cái lúc đáp xuống.
**Bằng chứng:**
- Log: `stage: bring claude.exe` rồi `stall: ms=45 msg=0x8075` (0x8075 là WM_FRONT), và một lần khác 51 ms.
- `finish_fly` (`stage.rs` khoảng 1540–1576) chỉ trả cửa sổ về sau khi ảnh bay hạ cánh, rồi `kill_dying` (khoảng 1578–1607) hủy popup ngay trong lượt xử lý WM_FRONT.
- App Chromium hoặc Electron chưa kịp vẽ lại ở kích thước phóng to, nên mắt thấy hụt một nhịp.
- `park::unpark` với cửa sổ phóng to chỉ gọi `SetWindowPlacement` một lần. Giả thuyết "đổi kích thước 2 lần" đã bị loại.

**Phải làm:**
- Với app phóng to, trả cửa sổ về trong lúc ảnh bay còn che màn hình (ví dụ ở `apply` khi `fly_in`, khoảng `stage.rs:1375`), để app vẽ lại phía sau ảnh bay.
- Hoặc giữ popup thêm 1–2 khung hình trước khi `kill_dying` với app phóng to.
- Đưa `DestroyWindow` ra khỏi lượt WM_FRONT để cắt cú đứng 45–51 ms.
- Luật "app phóng to thì trả sớm" đặt trong core, test `maximized_card_is_restored_under_the_flying_picture`.

**File được sửa (S1 và S2):** `crates/app/src/dock/mod.rs`, `crates/app/src/fx.rs`, `crates/app/src/stage.rs`, `crates/app/src/stage_minimize.rs`, `crates/app/src/stage_fx.rs`, `crates/platform/src/wins/focus.rs`, `crates/platform/src/wins/park.rs`, `crates/core/src/stage.rs`, `crates/core/tests/stage_behaviour.rs`.

## S3 — Âm lượng: thanh CC về 0 khi mở, thêm số %, thanh HUD chạy chậm (agent Sonnet "volume-ui")
- **Thanh HUD chậm hơn số %:**
  - Gốc đã chứng minh: `hud.rs` `show_level` (khoảng 528–542) gọi `self.spring(fill, "Size.X", …)` mỗi lần cập nhật. Spring khởi động lại từ đầu mỗi 16–30 ms nên không bao giờ đuổi kịp. Số % (`update_percent`) được đặt thẳng.
  - Sửa: khi cập nhật liên tục (WM_VOLUME / WM_BRIGHT), đặt fill trực tiếp như `controlcenter.rs` `place_slider`. Chỉ giữ spring cho lần hiện đầu tiên.
- **Thanh Âm thanh trong CC nằm ở 0 mỗi lần mở:**
  - Chưa chứng minh. Lúc build, `controlcenter.rs` (khoảng 1433–1439) đọc `audio::latest().level` đúng một lần. `update_values` không chạy khi mở.
  - Công thức vị trí núm lúc build (`kx = tx + tw*frac`) khác với `place_slider`.
  - Sửa: sau `build()` khi mở, gọi `update_values()` để đặt lại thanh bằng `place_slider` (một công thức duy nhất). Thêm một dòng log khi mở: `cc: sound frac=… available=…`.
- **Thêm số % bên phải thanh Âm thanh và thanh Màn hình trong CC:**
  - Đặt ở dòng tiêu đề, căn phải. Cập nhật trong `place_slider` / `update_values`, để chạy theo cả khi kéo lẫn khi bấm phím.
  - Tái dùng cách vẽ chữ có sẵn (`self.text`, hoặc mẫu `update_percent` của hud).
  - Công thức `round(level*100)`.
- **Test:** đưa công thức vị trí núm và chữ % thành hàm thuần ở `crates/core/src/hud/slider.rs` (nếu chưa có), test `cc_sound_slider_opens_at_the_current_volume`, `percent_label_rounds_like_the_hud`.

**File được sửa:** `crates/app/src/hud.rs`, `crates/app/src/controlcenter.rs`, `crates/core/src/hud/slider.rs`.

## S4 — Thanh âm lượng/độ sáng của Windows không hiện trong game (agent Sonnet "game-osd")
**Người dùng:** trong game, phím âm lượng và độ sáng vẫn chỉnh được nhưng không thấy thanh của Windows. Sếp muốn thấy thanh Windows khi chơi game.

**Bằng chứng:**
- Azr ẩn taskbar mọi lúc: `crates/platform/src/shell/taskbar.rs:263-311` đặt `ABS_AUTOHIDE`, `park()` bằng `SW_HIDE`, rồi dời tới x=-10000. Có bộ canh WinEvent ép lại.
- Trên Windows 11, thanh âm lượng do Explorer/taskbar quản lý. Ngoài game, popup Azr thay thế nên không ai để ý. Vào game, Azr nhường phím cho Windows nhưng Windows không hiện được thanh.
- Chưa chứng minh trực tiếp.

**Phải làm:**
- Khi game mode bật (`crates/app/src/gamemode.rs`, đổi `ACTIVE`), đưa taskbar về trạng thái tự ẩn **bình thường của Windows**: giữ `ABS_AUTOHIDE`, bỏ `SW_HIDE` và bỏ dời ra -10000, và tạm dừng bộ ép. Hết game mode thì ẩn lại như cũ.
- Tái dùng `taskbar::restore` và `taskbar::hide` nếu được. Nếu `restore` bỏ cả `ABS_AUTOHIDE` thì thêm một hàm mỏng giữ tự ẩn.
- Taskbar tự ẩn không chen lên game toàn màn hình.
- Luật thuần trong core: `taskbar_mode(takeover, game_active) -> Hidden|AutoHideOnly`, test `during_a_game_the_taskbar_is_left_to_windows_so_its_volume_bar_shows`.
- Ghi rõ trong báo cáo: chưa kiểm được trong game thật. Đây vừa là bản sửa vừa là phép thử giả thuyết.

**File được sửa:** `crates/platform/src/shell/taskbar.rs`, `crates/app/src/gamemode.rs`, `crates/core/src/gamemode.rs`.

## S5 — Cửa sổ bay ra mép trái: chỉ thêm log, chưa sửa (agent Sonnet "winmove-log")
- **Không tìm được thủ phạm trong log.** Đã loại: trả cửa sổ về chỗ cũ sau game (không có dòng `windows: put back`), Stage cất hoặc trả Chrome, game mode.
- Còn nghi: Chrome tự khôi phục vị trí, hoặc đợt `reconfigure applied` lúc 1797319715.
- Thêm module mới `crates/app/src/winmove_log.rs`: mỗi 1 s so rect các cửa sổ top-level nhìn thấy (tái dùng `enumerate::list`). Cửa sổ nào nằm **ít hơn 300 px trong màn hình theo chiều ngang** mà lần trước còn trong màn hình thì log `winmove: <exe> old=… new=…` một lần. Bỏ qua cửa sổ đang bị Stage cất (`park::is_parked`).
- Gọi từ timer có sẵn ở `crates/app/src/mainwin.rs`, cạnh `window_home::poll()`.
- Luật "lệch khỏi màn hình" là hàm thuần trong `crates/core/src/winrect.rs`, test `a_window_pushed_mostly_off_the_left_edge_is_reported`.
- Chi phí: chỉ một lần `EnumWindows` mỗi giây. Không chạy khi game mode bật.

**File được sửa:** `crates/app/src/winmove_log.rs` (mới), `crates/app/src/mainwin.rs`, `crates/core/src/winrect.rs`. Đăng ký `mod winmove_log;` trong `main.rs` do phiên chính làm.

## Chung
- TDD, tái dùng, `cargo fmt --all -- --check` và `cargo test --locked --workspace` xanh.
- Mỗi agent trả **dòng cần thêm** vào `docs/kiem-tra-hoi-quy.md`. Phiên chính ghi vào.
- Phiên chính gộp, chạy lại test, cho agent khác review, rồi build và cài bằng `install-gate.ps1 -SkipChecks`.
