# Hàng phải 2 chế độ (Tự ẩn / Giữ cửa sổ) và chống app văng khỏi màn hình

Ngày 15/12/2026. Gốc: `main` (bản vip pro). Nhánh: `feat/strip-pin-and-offscreen-guard`. Điều tra: Haiku h11, h12.

## T1 — Cài đặt mới "Dải cửa sổ bên phải"
Một dòng mới trong phần Stage của Cài đặt, kiểu chọn 2 nút như dòng "Vị trí danh sách cửa sổ". Lưu ở khoá `stage_strip_pinned` (bool, mặc định `false`).

**1. Tự ẩn (mặc định)**
- Giữ nguyên như hiện tại: hàng phải tự trượt ẩn khi cửa sổ đè lên mép phải, và hiện lại khi không đè.
- Riêng hiệu ứng cửa sổ bay vào hàng phải chậm hơn một chút:
  - `STAGE_SWAP_MS` (crates/app/src/motion.rs) từ 380 lên **460 ms**. Chuyển app tuần tự tổng khoảng 690 ms.
  - Hiệu ứng thu nhỏ vào hàng (`Kind::Minimize`, fx.rs) giữ 420 ms.
  - Vẫn nhân theo "Tốc độ hiệu ứng" (`stage_speed`) như cũ.

**2. Giữ cửa sổ**
- Hàng phải **luôn hiện**: không ẩn khi cửa sổ đè, không còn kiểu ló ra khi rê chuột (peek).
- Vẫn ẩn khi: video hoặc app toàn màn hình, game mode (Stage tắt, nhả hết cho Windows), màn hình đang bận đổi chế độ, hoặc Stage bị tắt.
- **Sếp chốt (15/12):** app **phóng to** thì thẻ vẽ **đè lên** mép phải. **Toàn màn hình thật** (video bấm nút toàn màn hình, F11, game) thì hàng phải **ẩn**, dùng sẵn `fullscreen::on_selected` mà nhánh ẩn cứng đang dùng. Không đăng ký appbar, không co cửa sổ.

**Code**
- Luật thuần ở core: `strip_wanted(pinned, overlapped, peek, blocked) -> bool`, nằm cạnh luật Stage trong `crates/core/src/stage.rs`.
- Áp dụng ở `check_overlap` (crates/app/src/stage.rs khoảng 2530–2569) và ở nhánh peek (WM_EDGE_IN/OUT, T_PEEK).
- Settings: `crates/core/src/settings.rs` (field, mặc định, đọc, ghi, test). `crates/app/src/settings_win.rs` (Action, dòng `RowDef::Segments`, handler). `crates/app/src/settings_help.rs`. `crates/core/src/i18n.rs`: "Right-hand window strip" = "Dải cửa sổ bên phải", "Auto-hide" = "Tự ẩn", "Keep windows" = "Giữ cửa sổ".

**Test**
- `pinned_strip_stays_visible_when_a_window_covers_it`
- `pinned_strip_still_hides_for_fullscreen_and_game`
- `auto_hide_strip_hides_when_a_window_covers_it`
- `strip_pinned_setting_round_trips`

## T2 — App văng khỏi màn hình bên trái
**Bằng chứng:** log `winmove: chrome.exe old=(-12,40,2572,1452) new=(-2348,52,240,1254)`.
- Chrome vừa mở từ Dock ở trạng thái phóng to, khoảng 9 s sau bị đưa về "cửa sổ thường" với x = -2348, chỉ lộ 240 px.
- Đây không phải chỗ cất của Azr (`is_parked` = false).
- Chưa xác định ai ghi vị trí đó (Chrome tự khôi phục, hay một nhánh unpark/restore của Azr).

**Sửa (2 lớp)**
1. **Lưới an toàn**, trong `crates/app/src/winmove_log.rs` (đổi thành watcher có hành động).
   - Khi phát hiện cửa sổ bị đẩy còn dưới 300 px trong màn hình (`pushed_off_screen` có sẵn), Azr đưa nó về giữa vùng làm việc của màn hình gần nhất, giữ kích thước. Tái dùng `park::rescue` hoặc `winrect::centered_in`.
   - Chỉ làm khi: chuột trái **không** đang giữ (người dùng không đang kéo), cửa sổ không bị Stage cất, không phải cửa sổ thu nhỏ, và không ở game mode.
   - Log `winmove: … rescued`.
   - Luật thuần ở core: `should_rescue_offscreen(pushed, mouse_down, parked, minimized, game) -> bool`, test `a_window_thrown_off_the_left_edge_is_brought_back`, `a_window_the_user_is_dragging_is_left_alone`.
2. **Log chi tiết hơn:** dòng `winmove` thêm hwnd và `showCmd` của `GetWindowPlacement`. `park::unpark`, `unpark_minimized` và `restore_minimize_for_queue` ghi rect mà chúng đặt (tag `park`). Lần sau sẽ biết chắc thủ phạm.

## Chia việc (Sonnet, worktree riêng, không chồng file)
- **A (setting + luật):** `crates/core/src/settings.rs`, `crates/core/src/stage.rs`, `crates/core/tests/stage_behaviour.rs`, `crates/app/src/settings_win.rs`, `crates/app/src/settings_help.rs`, `crates/core/src/i18n.rs`.
- **B (wiring hàng phải + thời gian):** `crates/app/src/stage.rs`, `crates/app/src/motion.rs`. Tên hàm core chốt sẵn: `azr_core::stage::strip_wanted(pinned: bool, overlapped: bool, peek: bool, blocked: bool) -> bool` (A viết), field `prefs::get().stage_strip_pinned` (A thêm).
- **C (chống văng):** `crates/app/src/winmove_log.rs`, `crates/core/src/winrect.rs`, `crates/platform/src/wins/park.rs`.

Sau đó: gộp, test, review, build, cài `-SkipChecks`, kiểm trên máy.
- Bật "Giữ cửa sổ" rồi mở app phóng to: hàng phải vẫn hiện.
- Mở và đóng app nhiều lần: log có `rescued` nếu lỗi văng xảy ra lại.
