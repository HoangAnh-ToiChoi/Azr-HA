# Mọi thẻ hàng phải chạy realtime, Dock không bật app bên cạnh, đổi app mượt hơn

Ngày 15/12/2026. Gốc: bản 10 (`fix/hud-volume-smooth`, chưa commit). Điều tra: Haiku h8, h9. Opus thử thật trên máy.

## P — Thẻ không ở ô 1 thì đứng hình (agent Sonnet "park")
**Bằng chứng thật trên máy (Opus, 2 cửa sổ Edge có hình chạy liên tục):**
- Cất chồng cùng một góc như Azr đang làm: cửa sổ dưới **0 khung hình/6 s**, cửa sổ trên 1015.
- Xếp bậc thang, mỗi cửa sổ giữ một điểm ảnh riêng: **1000 và 990**.

**Vì sao:** Chromium/Electron (Discord, Chrome, Zalo, Riot) dừng vẽ khi toàn bộ phần nằm trong màn hình bị cửa sổ khác che.
- `parked_spot` (`crates/platform/src/wins/park.rs`) đặt mọi cửa sổ ở `(4-w, 4-h)`, nên cửa sổ cất sau che góc 4×4 của cửa sổ cất trước.
- `AzrMenuBar` có `WS_EX_TOOLWINDOW` nên Chromium bỏ qua, không phải thủ phạm (đã đo kiểu cửa sổ thật: ex=0x08200088).

**Sửa:**
- Mỗi cửa sổ cất có một góc riêng theo bậc thang trong dải dưới thanh menu (y < 52, vùng thanh menu che mắt người nhưng Chromium không tính).
- Bậc k: cạnh phải = `4 + 4k`, cạnh dưới = `48 - 4k`, với k = 0..10. Không cửa sổ nào phủ cả hai chiều lên góc của cửa sổ khác, nên ai cũng còn một điểm ảnh của riêng mình.
- Chọn k: k nhỏ nhất chưa có cửa sổ cất nào dùng. Quét các cửa sổ đang cất bằng `rect_is_parked` có sẵn. Hết bậc thì dùng k = 0 như cũ.
- `rect_is_parked` phải nhận mọi bậc: `right <= 52 && bottom <= 52 && left < -100 && top < -50`. Vị trí cũ `(…,4,4)` (file `parked.txt` từ bản trước) vẫn được nhận.
- Luật thuần đặt ở file mới `crates/core/src/park_spot.rs`. Phiên chính thêm `pub mod park_spot;` vào `crates/core/src/lib.rs`.
- **Test:** `every_parked_window_keeps_a_pixel_of_its_own`, `the_lowest_free_step_is_used`, `old_parked_spot_is_still_recognised`, `more_parked_windows_than_steps_fall_back_to_step_zero`.

**File được sửa:** `crates/platform/src/wins/park.rs`, `crates/core/src/park_spot.rs` (mới).

## S — Dock bật app bên cạnh, đổi app bằng hàng phải khựng (agent Sonnet "switch")
### S1. Bấm Dock để thu nhỏ thì app bên cạnh tự bật lên
**Gốc (h9):**
- Thu nhỏ từ Dock không cập nhật model Stage.
- Windows chuyển foreground sang app bên cạnh. `observe_now` (`crates/app/src/stage.rs` khoảng 1040–1091) coi đó là sếp chuyển app, chạy `focus_ex` đẩy app cũ vào hàng chờ và hiện app bên cạnh.
- Chốt `AUTO_FOCUS_GUARD_MS` bị bỏ qua vì có cú bấm mới hơn (`input_is_intent`).

**Sửa:** trong khoảng 800 ms sau khi Dock thu nhỏ một app (`minimize_source::from_dock` hoặc dấu thời gian riêng), đổi foreground sang app khác **không** được coi là ý của người dùng. Bỏ qua (Ignore), không đẩy app nào vào hàng chờ. Luật thuần trong `crates/core/src/stage.rs`, test `dock_minimize_does_not_bring_up_the_neighbour_app`.

### S2. Đổi app bằng hàng phải khựng
**Gốc (h9):**
- Thu nhỏ app cũ (0–400 ms) rồi mới bay app mới (400–800 ms), tức **chạy nối tiếp**, tổng 800 ms (`stage_sequential = true`, `winrect.rs` khoảng 115–124, `stage_fx.rs` 17–37).
- Hàng phải tự ẩn khi app mới đè lên (`check_overlap`, `stage.rs` khoảng 2508–2545; ẩn ở 240 ms + 20).

**Sửa:**
- (a) Giữ kiểu nối tiếp nhưng cho bay app mới bắt đầu ở **50%** thời gian thu nhỏ thay vì 80%, và `STAGE_SWAP_MS` từ 500 xuống **380**. Tổng khoảng 570 ms thay vì 800.
- (b) Khi `self.fly` đang bay, không ẩn hàng phải. Kiểm lại chồng lấn sau khi hạ cánh.
- (c) `LIVE_AFTER_FLY_MS` từ 400 xuống **150**.
- (d) `STRIP_SLIDE_MS` từ 240 xuống **180**.
- Luật thời gian là hàm thuần có sẵn, sửa ở đó. Test `switching_apps_overlaps_the_shrink_and_the_fly_in` và test thời lượng.
- **Không** đổi giá trị `T_FLYEND` (chống bóng tối).

**File được sửa:** `crates/app/src/stage.rs`, `crates/core/src/stage.rs`, `crates/core/src/winrect.rs`, `crates/app/src/motion.rs`, `crates/app/src/stage_fx.rs`, `crates/core/tests/stage_behaviour.rs`.

## Chung
- TDD, tái dùng, `cargo fmt --check` và `cargo test --locked --workspace` xanh.
- Mỗi agent trả dòng cho `docs/kiem-tra-hoi-quy.md`.
- Cài `-SkipChecks` rồi **kiểm trên máy thật**: Discord ở ô 2–3 phải chạy (log `live health`), bấm Dock liên tục, đổi app bằng hàng phải (log `fly:`).
