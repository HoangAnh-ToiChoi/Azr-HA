# Trung tâm điều khiển (âm thanh, Wi-Fi) và game (thanh Windows, dính cửa sổ)

Ngày 15/12/2026. Nhánh gốc: `fix/hud-volume-smooth` (bản 7 đang cài trên máy sếp).
Sếp báo 5 lỗi, yêu cầu sửa hết trong một lượt, cài, rồi sếp khởi động lại máy để thử.

## Việc 1 — Trung tâm điều khiển (CC): âm thanh và Wi-Fi (agent A)

### 1a. Biểu tượng thiết bị phát
- **Người dùng thấy (trước):** trang Âm thanh (bấm vào ô Âm thanh trong CC) vẽ icon tai nghe cho mọi thiết bị, kể cả "Speakers (Realtek)" và "FxSound Speakers".
- **Sau:** thiết bị là loa thì vẽ icon loa, tai nghe thì vẽ icon tai nghe. Áp dụng cho dòng "Thiết bị đầu ra" và từng dòng trong danh sách.
- **Luật (core, hàm thuần):** đoán loại theo tên thiết bị. Tên chứa headphone, headset, earphone, earbud, tai nghe, airpods, buds, hands-free (không phân biệt hoa thường) → tai nghe. Còn lại → loa.
- **Code:** luật đặt trong `crates/core/src/controls.rs` (cạnh các luật CC), gọi từ `crates/app/src/soundmenu.rs` (2 chỗ `Sym::Headphones`, khoảng dòng 589 và 741). Dùng `Sym::SpeakerWave` hoặc `Sym::Speaker` có sẵn cho loa.
- **Test tầng 1:** `realtek_speakers_get_a_speaker_icon`, `bluetooth_headphones_get_a_headphone_icon`. **Tầng 2:** tên rỗng, tên tiếng Việt, tên hoa thường lẫn lộn.

### 1b. Thanh âm lượng trong CC không chạy theo
- **Trước:** sếp đổi âm lượng bằng phím hoặc touchpad, popup ngoài (HUD) chạy nhưng thanh Âm thanh trong CC đứng yên. Kéo thanh trong CC thì popup ngoài chạy, nhưng số % ở trang Âm thanh không đổi.
- **Gốc:**
  - `services::post_all` chỉ gửi `WM_VOLUME` / `WM_BRIGHT` cho HUD và đảo.
  - CC có handler `WM_VALUES` → `update_values()` nhưng **không ai gửi** message này.
  - `soundmenu.rs` chỉ vẽ lại khi bộ trộn gửi snapshot (`WM_SOUND_UPDATE`), không vẽ lại khi âm lượng chung đổi.
- **Sau:** mọi lần âm lượng hoặc độ sáng đổi (bất kể nguồn nào), thanh trong CC và số % trên trang Âm thanh cập nhật theo, kể cả khi kéo thanh trong CC.
- **Code:**
  - `services.rs`: thêm `listen(hwnd)` và `unlisten(hwnd)` (danh sách cửa sổ nhận thêm `WM_VOLUME` / `WM_BRIGHT`). `post_all` gửi cả cho danh sách này. Không đổi cách gửi cho HUD và đảo.
  - `controlcenter.rs`: đăng ký hwnd khi tạo (`init`), xử lý `services::WM_VOLUME | services::WM_BRIGHT` bằng `update_values()` (giữ chốt không kéo ngược khi đang kéo). Bỏ `WM_VALUES` chết nếu không còn ai dùng.
  - `soundmenu.rs`: đăng ký khi mở, hủy khi đóng. Khi nhận `WM_VOLUME`, đọc `audio::latest()`, nếu khác `s.master` thì cập nhật và vẽ lại (bỏ qua khi `s.active` đang kéo, như logic có sẵn ở `WM_SOUND_UPDATE`). Tái dùng đoạn so sánh và vẽ lại có sẵn, không copy.
- **Test:** luật danh sách listener nếu đưa ra core được (vd không đăng ký trùng, hủy đúng). Phần nối message là wiring nên ghi rõ "kiểm tay".

### 1c. Ô Wi-Fi trong CC
- **Trước:** bấm vào ô Wi-Fi trong CC thì CC đóng, và bảng Wi-Fi mở ở góc phải của CC (`netmenu::Anchor::Corner`).
- **Sau:** mở đúng bảng Wi-Fi như khi bấm biểu tượng Wi-Fi trên thanh menu (cùng chỗ, ngay dưới biểu tượng). Thanh menu bị tắt thì giữ cách cũ.
- **Code:** `menubar.rs` thêm `pub fn open_wifi_panel() -> bool` theo mẫu `open_system_menu()` (gọi đúng nhánh `WIFI` của `click`). `controlcenter.rs::open_picker`: với `Kind::Wifi`, đóng CC rồi gọi hàm này, trả false thì dùng `Anchor::Corner` như cũ. Bluetooth giữ nguyên.

**File agent A được sửa:** `crates/core/src/controls.rs`, `crates/app/src/soundmenu.rs`, `crates/app/src/controlcenter.rs`, `crates/app/src/services.rs`, `crates/app/src/menubar.rs`, `docs/kiem-tra-hoi-quy.md` (thêm dòng cuối).

## Việc 2 — Trong game không thấy thanh âm lượng/độ sáng của Windows (agent B)
- **Trước:** khi game chạy (League, `ExclusiveGame d3d=true`), Azr nhường phím cho Windows nhưng sếp **không thấy thanh của Windows**. Sếp nói đây là lỗi cũ, có từ trước khi ghost sửa.
- **Sau:** đang chơi game, bấm phím âm lượng hoặc độ sáng thì thấy thanh của Windows.
- **Phải điều tra trước khi sửa (không đoán):**
  - `platform/src/osd.rs::hide_native` ẩn cửa sổ `NativeHWNDHost` bằng `SW_HIDE`. Nó có thể đã ẩn lần trước và không bao giờ hiện lại. Gọi ở `hud.rs` khi `!hud_custom`.
  - Có thể Azr nuốt phím ở chỗ khác khi game chạy (keyhook brightness, `win_combo_action`).
  - Có thể Windows 11 (build 26300) vốn không vẽ OSD lên game độc chiếm màn hình. Nếu đúng vậy thì báo rõ, không vá.
  - Đọc log `%APPDATA%\Azr\Azr.log` quanh `gamemode: on` (dòng `keyhook:`).
- **Nếu gốc là Azr ẩn OSD:** khi game mode bật hoặc khi nhường phím cho Windows, không được để OSD bị ẩn (khôi phục hoặc không ẩn). Luật đặt trong `core/src/hud/keys.rs`, test `game_running_never_leaves_windows_volume_bar_hidden`.
- **Không đổi:** game vẫn nhường phím cho Windows (sếp chốt 15/12). Video và nhạc toàn màn hình vẫn dùng popup Azr.

**File agent B được sửa:** `crates/core/src/hud/keys.rs`, `crates/app/src/hud.rs`, `crates/app/src/keyhook.rs`, `crates/platform/src/osd.rs`, `crates/app/src/fullscreen.rs`.

## Việc 3 — "Dính cửa sổ" khi chơi game (agent C)
- **Sếp báo:** khi chơi game và thoát game, cửa sổ bị gom và dính, thu nhỏ cũng không thoát được. Bản 6 đã gỡ thẻ cũ khỏi hàng phải sau game (`after_a_match_an_app_whose_window_is_on_screen_no_longer_has_a_queue_card`), nhưng sếp nói vẫn còn.
- **Phải điều tra:** đọc log quanh `gamemode: on/off`, `stage: nonaktif/aktif`, `after a game`, `menolak diparkir`, `rescued`, `window_home`. Xác định cửa sổ nào bị kẹt (bị cất `(-w+4,-h+4)` không trả lại, hay bị `window_home` dời, hay thẻ cũ).
- Tái hiện bằng test core (`crates/core/tests/stage_after_game.rs`) theo đúng chuỗi sự kiện tìm được, rồi sửa gốc.
- Không rõ gốc thì dừng và báo lại, kèm dòng log làm bằng chứng. Không vá mò.

**File agent C được sửa:** `crates/core/src/stage.rs`, `crates/core/tests/stage_after_game.rs`, `crates/app/src/stage_after_game.rs`, `crates/app/src/gamemode.rs`, `crates/app/src/window_home.rs`, `crates/app/src/stage.rs` (chỉ chỗ resync/activate/deactivate).

## Chung
- Theo CLAUDE.md: TDD (test đỏ trước), tái dùng hàm có sẵn, `cargo fmt --all -- --check` và `cargo test --locked --workspace` xanh.
- Mỗi lỗi một dòng trong `docs/kiem-tra-hoi-quy.md`. Chỉ agent A sửa file này; B và C ghi dòng cần thêm vào báo cáo.
- Phiên chính gộp nhánh, chạy lại toàn bộ test, cho agent khác review, build, rồi cài bằng `install-gate.ps1 -SkipChecks`. Sếp khởi động lại máy để thử.
