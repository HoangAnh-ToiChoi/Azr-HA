# Chế độ game: Azr đứng ngoài trận, giữ giao diện Mac khi tab ra

Ngày 11/12/2026. Sếp chốt ở phiên hỏi phụ "Tab ra ngoài giao diện window". Đây là **sửa thẳng, mặc định bật cho mọi người, không thêm dòng Cài đặt**. Sếp tự đè luật "hành vi mới là tùy chọn".

## Lỗi gốc

Thoát game xong, Stage không bật lại.

- Chế độ game chỉ tắt khi mọi PID trong danh sách "game" đã thoát.
- Đường chấm điểm (phủ màn hình + con trỏ ẩn hoặc bị nhốt ≥ 2 điểm) đã cho `explorer.exe` lọt vào danh sách: lúc Alt+Tab trong trận, màn Alt+Tab của Windows phủ kín màn hình trong khi game vẫn đang ẩn và nhốt con trỏ.
- Explorer không bao giờ thoát, nên chế độ game kẹt luôn.
- Log: từ khi Alt+Tab trong trận chuyển sang của Windows, không còn dòng `gamemode: off` nào. PID game 27776 đã thoát hẳn.

## Người dùng thấy gì (sau khi sửa)

| Lúc | Thấy gì |
|---|---|
| Đang trong trận (game ở trên cùng) | Chỉ có game. Azr không vẽ gì, không giành focus. |
| Tab ra màn hình chính, game vẫn chạy | Giao diện Mac **mờ dần hiện ra** sau khoảng 1 s, đúng kích thước, không nháy sai cỡ. Stage chạy lại sau 1 s đó. |
| Tab vào lại trận | Giao diện Mac ẩn ngay, game lên, không văng. |
| Thoát game | Chế độ game tắt, Stage bật lại (nếu đang bật), cửa sổ bị ép nhỏ trở về chỗ cũ. |

Hai trường hợp đều phải đúng: **Stage BẬT** và **Stage TẮT**. Trường hợp Stage tắt trong trận chưa ai thử.

## Kỹ thuật

1. **Nhận diện game** (`core::gamemode`, `app::gamemode`):
   - Chỉ đánh dấu PID của cửa sổ đang ở chế độ toàn màn hình riêng (exclusive) và vẽ bằng D3D (tín hiệu S4).
   - Bỏ đường chấm điểm `covers + score`.
   - Không bao giờ tính các màn của Windows: `XamlExplorerHostIslandWindow`, `MultitaskingViewFrame`, `Windows.UI.Core.CoreWindow`, `TaskManagerWindow`, `Shell_TrayWnd`, `Progman`, `WorkerW`. Tái dùng danh sách màn Windows đã có trong `gamemode.rs` (`users_own_surface`).
   - Ghi log mỗi PID bị đánh dấu là game.
2. **Trong trận** (cửa sổ trên cùng thuộc PID game): mọi việc vẽ lại hoặc hiện lại đều hoãn (`display_guard`), không gọi đẩy focus.
3. **Tab ra:** ẩn trước, đợi độ phân giải đứng yên 1 s, dựng lại đúng kích thước khi còn ẩn, rồi hiện kèm hiệu ứng mờ dần.
   - Sửa thứ tự hiện có: log cho thấy `dock: tampil` xảy ra **trước** `reconfigure applied`.
   - Stage cũng đợi xong 1 s đó mới chạy lại.
4. **Tùy chọn "Giữ game ở trên khi cửa sổ khác tự bật lên":** sếp chưa chốt giữ hay bỏ. Giữ nguyên cho tới khi sếp chốt.

## Test (viết trước, phải chạy đỏ)

- `alt_tab_view_during_a_match_is_never_taken_for_a_game`
- `explorer_never_keeps_game_mode_on`
- `game_mode_ends_when_the_game_process_exits`
- `only_an_exclusive_d3d_window_starts_game_mode`
- `stage_comes_back_after_alt_tab_in_a_match_then_quitting` (Stage bật)
- `with_stage_off_quitting_a_match_leaves_windows_alone` (Stage tắt)
- `tabbing_out_shows_the_dock_only_after_the_mode_settles`

Mỗi test có một dòng riêng trong `docs/kiem-tra-hoi-quy.md`.

## File dự kiến sửa

`crates/core/src/gamemode.rs`, `crates/core/src/visibility/policy.rs` (nếu cần luật "đợi 1 s"), `crates/app/src/gamemode.rs`, `crates/app/src/display_guard.rs`, `crates/app/src/fullscreen.rs`, `crates/app/src/dock/mod.rs` (thứ tự ẩn, dựng, hiện).

## Chưa kiểm được bằng máy

Văng trận, tab ra vào, Stage bật lại sau trận: phải kiểm tay trong trận LoL thật.
