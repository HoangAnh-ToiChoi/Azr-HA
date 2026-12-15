# Thẻ bị dính sau game, Dock khựng khi bấm liên tiếp, mở app từ hàng phải khựng

Ngày 15/12/2026. Gốc: nhánh `fix/hud-volume-smooth` (bản 9 đang cài). Điều tra: Haiku h6, h7. Opus chốt.

## G1 — Sau game nhiều app dính vào một thẻ (agent Sonnet "stage")
**Người dùng:** chơi game xong, chuyển app thì Chrome, Riot Client và VS Code bị gom thành một chồng thẻ ở hàng phải.
**Gốc (đã chứng minh bằng code và log):**
- Vào game, `deactivate()` (app/src/stage.rs, khoảng 875–911) trả mọi app đang cất ra màn hình.
- Thoát game, `resume_quiet` đưa cả N app đang hiện vào `model.current` (log: "after a game: 4 apps stay on screen").
- Lần chuyển app hoặc thu nhỏ kế tiếp, `focus_ex` (core/src/stage.rs khoảng 694–696), `minimize` (khoảng 769) và `desktop` (khoảng 833) đẩy cả `current` vào hàng chờ bằng `queue_front(prev)`, tức **một nhóm**.
- Code này giống hệt bản 1.8. Bản 1.8 chỉ là chưa gặp N>1 lúc thoát game.

**Sửa:** khi cài đặt số app trên màn hình `screen_apps <= 1` (máy sếp đang là 1), một `current` có nhiều app rời màn hình thì **mỗi app một thẻ**, giữ thứ tự (app vừa dùng nằm trên cùng). `screen_apps > 1` giữ nguyên cách gom nhóm như cũ.
- Đặt một helper trong core (ví dụ `queue_each_front`), tái dùng `queue_front`.
- **Test (crates/core/tests/stage_after_game.rs):** `four_apps_left_on_screen_after_a_match_become_four_queue_cards`, `switching_after_a_match_queues_each_app_alone`, và một test kiểm `screen_apps = 3` vẫn gom nhóm như cũ.

## G2 — Mở app từ hàng phải vẫn khựng (agent "stage", làm sau G1)
**Bằng chứng (h7):**
- Lúc app bay ra, 4 phiên WGC mở gần như cùng lúc (t+260, t+308), giành GPU với hiệu ứng bay.
- Hết 30 giây giữ ảnh động thì `live.release` đứng 25 ms trên luồng UI.
- Log không có dòng nào đo thời gian bay.

**Sửa:**
- (a) Không mở phiên chụp ảnh động nào khi `self.fly` còn đang bay. Hạ cánh xong, sau `T_FLYEND`, mới cho `sync_live` chạy lại.
- (b) Khi hết thời gian giữ, mỗi tick timer chỉ thả một phiên, không thả cả loạt.
- (c) Thêm log `fly: start n=… total=…ms popup=…ms` trong `start_fly` và `fly: end …ms` trong `finish_fly`.
- Luật "đang bay thì hoãn" đặt trong core, test `live_previews_wait_until_the_card_has_landed`.
- **Không** khôi phục `fly_spare` ở bản này.

**File agent "stage" được sửa:** `crates/core/src/stage.rs`, `crates/core/tests/stage_after_game.rs`, `crates/core/tests/stage_behaviour.rs`, `crates/app/src/stage.rs`.

## D1 — Bấm Dock liên tiếp bị khựng (agent Sonnet "dock")
**Bằng chứng (h7):** log có 8 lần lật qua lật lại MinimizeToDock/Open. Bấm trong lúc hiệu ứng thu nhỏ 420 ms còn chạy thì cửa sổ chưa ở trạng thái minimized, nên cú bấm bị coi là bấm lên app đang ở trước, rồi lại thu nhỏ hoặc mở. `settling` (dock/mod.rs khoảng 1862) chỉ xét `stage::is_sliding`, không xét hiệu ứng thu nhỏ của `fx`.

**Sửa:**
- Bấm vào app đang chạy hiệu ứng thu nhỏ → không làm gì ngay. Ghi nhớ một "mở lại chờ". Khi `fx` thu nhỏ xong thì mở app lên.
- Bấm thêm lần nữa trong lúc chờ thì hủy "mở lại chờ" (đếm chẵn lẻ: bấm lần 2 khi đang chờ là thôi mở).
- `fx` cần hàm hỏi "hwnd này đang chạy hiệu ứng thu nhỏ không", và một cách báo khi hiệu ứng xong (callback hoặc message tới Dock).
- Luật đặt trong core: file mới `crates/core/src/dock/click.rs`, hoặc file có sẵn đúng chủ đề trong `crates/core/src/dock/`. Test: `clicking_during_the_minimize_animation_brings_the_app_back_after_it`, `a_second_click_during_the_animation_cancels_the_reopen`.

**File agent "dock" được sửa:** `crates/app/src/dock/mod.rs`, `crates/app/src/fx.rs`, `crates/core/src/dock/` (file mới hoặc có sẵn, cộng `mod` trong `crates/core/src/dock/mod.rs`).

## Chung
- TDD, tái dùng, `cargo fmt --all -- --check` và `cargo test --locked --workspace` xanh.
- Mỗi agent trả dòng cho `docs/kiem-tra-hoi-quy.md`.
- Cài bằng `-SkipChecks`, sau đó **kiểm trên máy thật** theo CLAUDE.md. Thứ chưa thao tác được thì ghi "chưa kiểm".
