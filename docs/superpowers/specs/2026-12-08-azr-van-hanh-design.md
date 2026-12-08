# Azr-HA: thêm tuỳ chọn vận hành cửa sổ — thiết kế

Ngày: 2026-12-08 · Nhánh: `fix/stage-park-on-minimize` · Trạng thái: chờ sếp duyệt

## Nguyên tắc chung (sếp chốt)

1. **Không thay cách cũ.** Mọi hành vi mới là **tuỳ chọn trong Cài đặt** của Azr; mặc định giữ đúng như Azr hiện tại. Người dùng bật thì mới đổi.
2. **Chỉ lỗi thật mới sửa thẳng**, không cần tuỳ chọn: cửa sổ lệch vị trí, văng khỏi màn hình, không kéo được.
3. Giao diện (màu, kính, chữ, hiệu ứng) giữ như Azr hiện tại; dòng cài đặt mới dùng đúng kiểu dòng sẵn có (`Toggle`, `Segments`). Seelen UI chỉ là mẫu về cách vận hành; không lấy giao diện, không chép code.
4. Hành vi áp cho **mọi app**, không có danh sách riêng theo tên app (trừ ngoại lệ sẵn có của Azr: cửa sổ của chính Azr, app trong danh sách loại trừ của Stage).

Gồm 3 việc độc lập A, B, C: code song song, **nghiệm thu theo thứ tự A → B → C**, việc nào đạt chốt việc đó.

---

## KẾT QUẢ CUỐI CÙNG — spec ĐẠT khi và chỉ khi

1. **Cả 3 việc A, B, C** tick đủ checklist nghiệm thu của mình, không bỏ dòng nào.
2. **Không đổi mặc định:** cài đặt mới tinh (xoá file cài đặt) hoặc file cài đặt cũ của sếp → Azr chạy **y như trước** cho tới khi bật tuỳ chọn mới (checklist N1–N3).
3. **Test tự động:** mọi test trong spec được viết **trước** code (có lần chạy đỏ), hiện **xanh**; `cargo fmt --all -- --check` sạch; `cargo test --locked --workspace` xanh 100%, kể cả test cũ.
4. **Build:** `.\build.ps1` chạy xong, ra `azr.exe` bản release.
5. **Sếp tự chạy bản build trên máy thật** và tick đủ checklist.
6. **Không hỏng cái cũ:** Dock, Launchpad, Alt+Tab của Azr, Island, widget, Stage chế độ cũ vẫn chạy như trước.
7. **Review:** mỗi việc qua review độc lập trong tối đa 3 vòng; quá 3 vòng → đổi hướng, báo sếp, việc đó chưa đạt.
8. **Quy ước:** không đụng file cấm trong CLAUDE.md; không thêm quá 30 dòng vào file đã > 1.700 dòng (trừ các dòng cài đặt ở `settings_win.rs`, tối đa 60 dòng cho cả 3 việc).

Thiếu bất kỳ dòng nào → spec **CHƯA ĐẠT**.

**Điều kiện tiên quyết:** Visual Studio C++ Build Tools + Windows SDK (đang cài vào `D:\data\VSBuildTools`).

### Nghiệm thu chung "không đổi mặc định"

- [ ] N1. Xoá file cài đặt, mở Azr: Stage, thanh trên, phím Win chạy y như bản gốc.
- [ ] N2. Dùng file cài đặt hiện tại của sếp: mọi lựa chọn cũ giữ nguyên sau khi cập nhật.
- [ ] N3. Mỗi tuỳ chọn mới bật → tắt lại → hành vi quay về đúng như cũ, không cần khởi động lại Azr.

---

## Việc A — Stage Manager: khi nào cửa sổ vào cột, giữ tiếng, sửa lệch

### Phát hiện khi đọc code

- **Mất tiếng không do kéo cửa sổ ra ngoài màn hình**, mà do tuỳ chọn có sẵn **"Pause media of background apps"** (`stage_media`): bật thì Azr chủ động bấm dừng nhạc của app vừa bị cất vào cột (`app/src/stage.rs`, gọi `media::pause_app`). Bộ cài đặt "kiểu Mac" của Azr bật sẵn tuỳ chọn này.
  → Giữ tiếng = **tắt tuỳ chọn có sẵn đó**, không cần cơ chế mới. Việc A chỉ cần kiểm chứng.
- Cột hiện nhận cửa sổ **mỗi lần đổi app** (`core::stage::Stage::focus()` đẩy nhóm cũ vào cột, kèm tự nhét app đang chạy vào cột).

### Tuỳ chọn mới (Cài đặt → Stage)

**"Đưa cửa sổ vào cột khi"** — `Segments`:

- `Chuyển sang app khác` — **mặc định**, đúng như cũ.
- `Chỉ khi bấm thu nhỏ (—)` — mới.

Với `Chỉ khi bấm thu nhỏ (—)`:
| Thao tác | Kết quả |
|---|---|
| Alt+Tab / click / bấm Dock sang app khác | App cũ nằm yên phía sau, cửa sổ chồng nhau như Windows |
| Mở app mới | Không đẩy app nào vào cột |
| Bấm **—** | Cửa sổ vào **đầu** cột |
| Bấm □ / ❐ | Chỉ phóng to / thu về, không vào cột |
| Click ảnh trong cột | App quay lại đúng vị trí, kích thước, trạng thái phóng to cũ; app khác giữ nguyên |
| Cột đầy (6 nhóm) mà thu nhỏ thêm | Nhóm cũ nhất rời cột, quay lại màn hình |

Tiếng: khi "Pause media of background apps" tắt, app trong cột **vẫn phát tiếng** ở cả hai chế độ. Nếu nghiệm thu A2 cho thấy vẫn mất tiếng dù đã tắt → thêm lựa chọn thứ ba "Cất bằng thu nhỏ thật" (cửa sổ thu nhỏ như Windows, cột chỉ hiện ảnh chụp cuối) và báo sếp trước khi làm.

### Lỗi sửa thẳng (mọi chế độ)

- Cửa sổ phóng to → ❐ thu về văng lên trên, thanh tiêu đề khuất, không kéo được; cửa sổ trôi dần sau mỗi lần vào/ra cột.
  Nghi vấn: `park()` lưu `rcNormalPosition` (toạ độ **vùng làm việc**, tính từ dưới thanh menu) nhưng `unpark()` đưa vào `SetWindowPos` (toạ độ **màn hình**) → mỗi lần trôi lên đúng chiều cao thanh menu.

### Kỹ thuật

- `core/src/settings.rs`: trường `stage_trigger: StageTrigger { OnSwitch, OnMinimize }`, mặc định `OnSwitch`; đọc/ghi khoá `stage_trigger`, giá trị lạ → mặc định.
- `core/src/stage.rs`: `focus(app, running, trigger)` — `OnSwitch` giữ nguyên logic cũ từng dòng; `OnMinimize` không park, chỉ lấy app ra khỏi cột nếu đang ở đó. Thêm `minimize(app) -> Change`.
- `core/src/winrect.rs` (mới, thuần): `workspace_to_screen(...)`, `keep_title_bar_reachable(...)`.
- `platform/src/wins/park.rs`: lưu rect theo toạ độ màn hình; `unpark()` áp chốt thanh tiêu đề, khôi phục phóng to bằng `SetWindowPlacement`; thêm `park_minimized(hwnd)`.
- `app/src/stage.rs`: hook nghe thêm `EV_MINIMIZE_START` → khi `OnMinimize` thì `core.minimize()` → thực thi. Hàm xử lý tách riêng.

### Test viết trước

- Người dùng: `default_trigger_still_moves_the_previous_app_to_the_strip` (giữ hành vi cũ), `minimize_mode_alt_tab_keeps_previous_app_on_screen`, `minimize_mode_opening_a_new_app_moves_nothing`, `minimize_mode_pressing_minimize_sends_app_to_the_front_of_the_strip`, `minimize_mode_clicking_strip_item_leaves_other_apps_alone`, `minimize_mode_seventh_group_returns_oldest_to_screen`, `restoring_a_maximized_window_keeps_its_title_bar_below_the_menu_bar`, `parking_and_restoring_five_times_does_not_drift`.
- Kỹ thuật: workspace→screen với thanh menu 32 px, taskbar trái, màn hình phụ toạ độ âm; cửa sổ vượt đỉnh/trái/phải, to hơn vùng làm việc; `minimize` app lạ / đã ở cột / gọi 2 lần; `focus` app đã đóng; file cài đặt thiếu khoá hoặc giá trị lạ.
- Test cũ của `Stage` giữ nguyên và phải còn xanh (chứng minh chế độ cũ không đổi).

### Nghiệm thu A — chạy với Chrome, Discord, VS Code, File Explorer (một app trượt là dòng đó trượt)

- [ ] A1. Chế độ mặc định: đổi app → app cũ vào cột **như trước** (so với bản gốc).
- [ ] A2. Tắt "Pause media of background apps", chế độ mặc định: YouTube trên Chrome → Alt+Tab sang Discord → Chrome vào cột **nhưng vẫn nghe tiếng**.
- [ ] A3. Chọn "Chỉ khi bấm thu nhỏ": Alt+Tab/click qua lại 10 lần → không app nào vào cột, cửa sổ chồng nhau.
- [ ] A4. Chế độ mới: mở Notepad → không app nào vào cột.
- [ ] A5. Chế độ mới: bấm — → app vào đầu cột; bấm □ rồi ❐ → không vào cột.
- [ ] A6. Chế độ mới: click ảnh trong cột → app về đúng chỗ, đúng cỡ; app khác giữ nguyên.
- [ ] A7. Cả hai chế độ: phóng to → vào cột → ra cột → ❐: thanh tiêu đề dưới thanh menu, kéo được; lặp 5 lần không trôi.
- [ ] A8. Chế độ mới: thu nhỏ 7 app liên tiếp → cột giữ 6, app sớm nhất quay về màn hình.

---

## Việc B — Thanh trên cùng: thêm chế độ "Ẩn khi phóng to"

### Hiện có

Cài đặt thanh trên cùng (`notch`, áp cho Island + thanh menu) có 3 chế độ: **Cố định** (giữ chỗ), **Đè lên**, **Thông minh** (ẩn khi bị cửa sổ bất kỳ đè lên).

### Tuỳ chọn mới

Thêm lựa chọn thứ tư **"Ẩn khi phóng to"** vào đúng dòng chế độ đó. Mặc định **giữ như cũ**.

| Tình huống (chế độ "Ẩn khi phóng to")     | Thanh trên cùng                                       |
| ----------------------------------------- | ----------------------------------------------------- |
| Không có cửa sổ phóng to trên màn hình đó | Hiện và giữ chỗ (cửa sổ phóng to không đè lên thanh)  |
| Bấm □ phóng to                            | Thanh trượt lên ẩn, cửa sổ lên sát mép trên           |
| Đang ẩn, chuột chạm mép trên              | Thanh trượt xuống đè lên cửa sổ; rời chuột thì ẩn lại |
| Đang mở menu/popup của thanh              | Không ẩn tới khi đóng                                 |
| ❐ / thu nhỏ / đóng cửa sổ phóng to        | Thanh hiện lại, giữ chỗ lại                           |
| Toàn màn hình thật (F11, game, video)     | Ẩn như hiện tại                                       |
| Nhiều màn hình                            | Chỉ ẩn ở màn hình có cửa sổ phóng to                  |

### Kỹ thuật

- `core/src/visibility/policy.rs`: `Mode::HideWhenMaximized`, input `maximized_on_monitor`; `should_hide()`.
- `core/src/settings.rs`: `Behavior::Maximized` (khoá `"maximized"`), `mode()` → `HideWhenMaximized`, `reserves()` = true khi không có cửa sổ phóng to (logic ở `core`).
- `platform/src/wins/maximized.rs` (mới): `maximized_on_monitor(monitor) -> bool`, tái dùng `enumerate`/`overlap`.
- `app/src/topbar_visibility.rs` (mới): gom input, gọi `core`, nhả/giữ chỗ (`appbar::release_top`/`reserve_top`). `notch/mod.rs`, `menubar.rs` chỉ thêm lời gọi (≤ 30 dòng mỗi file).

### Test viết trước

- Người dùng: `default_top_bar_behaviour_is_unchanged`, `maximizing_a_window_hides_the_top_bar`, `restoring_the_window_brings_the_top_bar_back`, `touching_the_top_edge_reveals_the_hidden_bar`, `open_bar_menu_keeps_the_bar_visible`, `maximized_window_on_second_monitor_does_not_hide_the_bar_on_the_first`.
- Kỹ thuật: bảng `should_hide`/`reserves` cho mọi chế độ × input; file cài đặt cũ không có giá trị mới; giá trị lạ → mặc định.

### Nghiệm thu B — chạy với Chrome, Discord, VS Code, File Explorer

- [ ] B1. Chế độ cũ (Cố định/Đè lên/Thông minh) chạy y như trước.
- [ ] B2. "Ẩn khi phóng to", chưa phóng to → thanh hiện và giữ chỗ.
- [ ] B3. Bấm □ → thanh ẩn trong ≤ 0,5 giây, cửa sổ lên sát mép trên.
- [ ] B4. Chạm mép trên → thanh hiện; rời chuột → ẩn lại.
- [ ] B5. Mở menu âm thanh lúc thanh đang hiện do chạm mép → không ẩn tới khi đóng menu.
- [ ] B6. ❐ / thu nhỏ / đóng → thanh hiện lại và giữ chỗ.
- [ ] B7. F11 / video toàn màn hình → như hiện tại.
- [ ] B8. 2 màn hình: phóng to ở màn phụ → thanh màn chính không ẩn.
- [ ] B9. Khởi động lại Azr → vẫn giữ chế độ đã chọn.

---

## Việc C — Phím Windows mở menu gọn

### Hiện có

Cài đặt → Launchpad → "Launchpad shortcut" có lựa chọn **Windows key**: nhấn-thả Win mở Launchpad toàn màn hình.

### Tuỳ chọn mới

Nhóm cài đặt mới **"Menu Windows"**, dòng `Toggle` **"Phím Windows mở menu gọn"** — mặc định **tắt**.

- Bật → nhấn-thả Win mở menu gọn. Nếu Launchpad đang dùng phím Windows thì Launchpad tự chuyển về `Ctrl+Shift+Space` và dòng cài đặt Launchpad hiển thị đúng lựa chọn đó.
- Chọn lại "Windows key" cho Launchpad → tuỳ chọn menu gọn tự tắt. Không bao giờ có hai thứ cùng giành phím Win.

Hành vi khi bật:
| Thao tác | Kết quả |
|---|---|
| Nhấn-thả Win (không kèm phím khác) | Mở menu gọn phía trên Dock, căn theo nút Windows trên Dock |
| Nhấn lại Win / Esc / click ra ngoài | Đóng |
| Win + phím khác (Win+E, Win+D, Win+Tab…) | Windows xử lý như cũ |
| Bấm nút Windows trên Dock | Mở menu gọn (khi tuỳ chọn bật); tắt thì như cũ |

Nội dung menu (giao diện kính Azr hiện tại):

1. Ô tìm kiếm — gõ ngay, xếp hạng như ô tìm kiếm Alt+Space; Enter mở kết quả đầu.
2. **Đã ghim** — lưới app ghim riêng cho menu (chuột phải → Ghim/Bỏ ghim).
3. **Tất cả ứng dụng** — A→Z, cuộn được.
4. Hàng dưới — tên người dùng; Ngủ / Khởi động lại / Tắt máy (hộp xác nhận nguồn có sẵn của Azr).
   Bàn phím: mũi tên di chuyển, Enter mở, Esc đóng.

### Kỹ thuật

- `core/src/settings.rs`: `start_menu: bool` (mặc định `false`), luật loại trừ với `launchpad_key == 1` viết thành hàm thuần.
- `core/src/startmenu.rs` (mới, thuần): trạng thái, lọc + xếp hạng (tái dùng `core::search`), nhóm A→Z, điều hướng phím, bố cục, vị trí neo.
- `app/src/startmenu.rs` (mới): popup dùng `popup`/`ui::glass` có sẵn; `platform::apps::snapshot()`, `platform::launch`, `power::request`.
- `app/src/launchpad.rs`: `WM_WINDOWS_TAP` → `startmenu::toggle()` khi `start_menu` bật, ngược lại như cũ.
- Ghim: file riêng trong thư mục cài đặt, tái dùng định dạng `dock/pins.rs`. **Không** sửa `spotlight.rs`.

### Test viết trước

- Người dùng: `windows_key_still_opens_launchpad_by_default`, `enabling_compact_menu_moves_launchpad_off_the_windows_key`, `choosing_windows_key_for_launchpad_turns_compact_menu_off`, `windows_key_combo_does_not_open_the_menu`, `typing_chrome_puts_chrome_first`, `pressing_enter_launches_the_top_result`, `pinned_apps_show_before_all_apps`, `all_apps_are_sorted_a_to_z_with_vietnamese_names`, `escape_closes_the_menu`.
- Kỹ thuật: danh sách app rỗng, tên trùng, tên có dấu, ghim app đã gỡ, menu không tràn màn hình (Dock trái/phải/dưới, DPI 100/125/150%, màn phụ toạ độ âm).

### Nghiệm thu C

- [ ] C1. Mặc định: nhấn-thả Win → như trước (Launchpad nếu đang chọn Windows key).
- [ ] C2. Bật "Phím Windows mở menu gọn" → nhấn-thả Win mở menu trong ≤ 0,3 giây, kiểu kính giống popup khác của Azr; Launchpad chuyển sang Ctrl+Shift+Space.
- [ ] C3. Win+E, Win+D chạy như Windows; menu không mở.
- [ ] C4. Gõ "chr" → Chrome đầu tiên; Enter mở Chrome, menu đóng.
- [ ] C5. Ghim Discord → nằm ở Đã ghim; khởi động lại Azr vẫn còn.
- [ ] C6. Tất cả ứng dụng A→Z, cuộn được, click mở đúng app.
- [ ] C7. Tắt máy → hộp xác nhận; Huỷ thì không tắt.
- [ ] C8. Esc / click ra ngoài / Win lần nữa → đóng.
- [ ] C9. Không tràn màn hình ở 100%, 125%, 150%.
- [ ] C10. Chọn lại "Windows key" cho Launchpad → menu gọn tự tắt, Win mở Launchpad.

---

## Cách triển khai (multi-agent, phiên chính làm đầu não)

**Phiên chính làm trước khi giao việc** (vì file dùng chung):

- Thêm toàn bộ trường cài đặt mới vào `core/src/settings.rs` (`stage_trigger`, `Behavior::Maximized`, `start_menu`) kèm test đọc/ghi + mặc định.
- Thêm các dòng cài đặt mới vào `app/src/settings_win.rs` và chữ hiển thị (`i18n`) cho cả 3 việc.
- Khai báo module mới trong `core/src/lib.rs`, `app/src/main.rs`, `platform/src/wins/mod.rs` (stub rỗng).

| Agent        | Việc              | Được sửa                                                                                                                                                      | Không được sửa                               |
| ------------ | ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------- |
| Agent A      | Stage             | `core/src/stage.rs`, `core/src/winrect.rs`, `core/tests/stage_behaviour.rs`, `platform/src/wins/park.rs`, `app/src/stage.rs`                                  | mọi file khác                                |
| Agent B      | Thanh trên        | `core/src/visibility/**`, `platform/src/wins/maximized.rs`, `app/src/topbar_visibility.rs`, `app/src/notch/mod.rs`, `app/src/menubar.rs` (≤ 30 dòng mỗi file) | file của A, C, `settings.rs`                 |
| Agent C      | Menu Win          | `core/src/startmenu.rs`, `app/src/startmenu.rs`, `app/src/launchpad.rs` (vài dòng), `app/src/dock/` (chỉ chỗ bấm nút Windows)                                 | `spotlight.rs`, file của A, B, `settings.rs` |
| Agent review | Review từng nhánh | không sửa, chỉ báo lỗi                                                                                                                                        | —                                            |

Mỗi agent: worktree riêng, luật chống treo trong CLAUDE.md, vòng: test đỏ → code → `cargo fmt` + `cargo test` → trả nhánh + output test. Phiên chính chạy lại test, giao agent review; không đạt thì trả về sửa (tối đa 3 vòng), quá 3 vòng đổi hướng.

## Rủi ro

- **A, mất tiếng:** kết luận dựa trên code (`stage_media`), cần sếp xác nhận bằng A2. Nếu vẫn mất tiếng → đề xuất "Cất bằng thu nhỏ thật", hỏi sếp trước.
- **A, lỗi văng lên:** nguyên nhân là nghi vấn, cần log rect trên máy thật; chốt thanh tiêu đề vẫn chặn triệu chứng.
- **B, nhận biết phóng to:** app tự vẽ thanh tiêu đề (Discord, VS Code) có thể báo trạng thái lạ; nghiệm thu đủ 4 app.
- **C, phím Win:** chỉ đổi đích đến của phím đã bắt sẵn, không đổi cách bắt phím.
