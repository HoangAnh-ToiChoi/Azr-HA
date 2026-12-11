# Thu nhỏ từng cửa sổ vào hàng phải (Stage)

Ngày: 11/12/2026 · Trạng thái: **chờ sếp duyệt** · Chưa sửa code.

## 1. Người dùng thấy gì

### Bây giờ
Lan mở 2 cửa sổ Chrome là A và B, rồi bấm nút thu nhỏ (—) ở A. **Cả A và B cùng bay vào hàng phải** thành một thẻ "Chrome". Bấm thẻ thì cả hai cùng quay lại.

Lý do: Stage quản lý theo **app**, không theo từng cửa sổ. "Thu nhỏ A" bị hiểu thành "cất app Chrome".

### Sau khi sửa
| Lan làm gì | Lan thấy gì |
|---|---|
| Bấm — ở A, B vẫn đang mở trên màn hình | Chỉ A bay vào hàng phải, thành thẻ riêng có ảnh của A. B nằm yên tại chỗ. |
| Bấm vào thẻ A | A quay lại, B vẫn ở yên. |
| Chrome chỉ có một cửa sổ, bấm — | Như cũ: cửa sổ bay vào hàng phải thành thẻ "Chrome". |
| A đang là thẻ, Lan bấm — tiếp ở B (cửa sổ cuối cùng còn trên màn hình) | Xem **quyết định Q1**. |
| Đóng A (nút X, hoặc đóng ngay trong thẻ) | Chỉ A đóng, thẻ A biến mất. B không bị gì. Phần này vốn đã đúng. |
| Bấm icon Chrome trên Dock | Như cũ: thu nhỏ hoặc mở **cả app**. Thẻ A riêng thì xem **Q2**. |
| Alt+Tab hoặc taskbar chọn A trong lúc A đang là thẻ | A quay lại, B không bị gì. |
| Tắt Azr rồi mở lại trong lúc A đang là thẻ | A vẫn nằm trong hàng phải thành thẻ riêng. |

**Không đổi:** đóng cửa sổ, Dock (trừ Q2), Alt+Tab, chế độ game, Stage TẮT, ảnh động, kéo thả thẻ, số app trên màn hình.

**Tuỳ chọn:** theo luật dự án, đây là hành vi mới nên phải có tuỳ chọn trong Cài đặt → Stage: "Thu nhỏ từng cửa sổ riêng". **Mặc định TẮT**, nên Stage chạy y như hiện tại cho tới khi sếp bật (xem **Q3**).

## 2. Kỹ thuật

### Ý chính: một "khoá thẻ" cho từng cửa sổ, không viết lại Stage
Mọi thứ trong Stage đều tra theo một chuỗi: thẻ, ảnh chụp (`shots`), ảnh động (`live`), cửa sổ đã cất (`parked`), danh sách trên màn hình (`current`), hàng phải (`strip`). Hiện chuỗi đó là đường dẫn exe, vd `c:\...\chrome.exe`.

Ghost thêm một dạng khoá thứ hai: `c:\...\chrome.exe#<hwnd>`, nghĩa là "chỉ cửa sổ này". Vì toàn bộ máy móc chỉ coi khoá là một chuỗi, phần lớn code giữ nguyên. Chỗ cần đổi là những chỗ hỏi "cửa sổ này thuộc thẻ nào", hiện viết là `key_of(&w.path) == *app`.

Giống React: list đang dùng `key={app.name}` thì 2 cửa sổ trùng key, nên bị gộp. Thêm `key={name#id}` cho cửa sổ tách riêng là đủ, không phải viết lại component.

### Luật (crates/core, hàm thuần, test được)
Đặt trong `crates/core/src/stage.rs`, cạnh `minimize` và `key_of` cùng chủ đề:
- `window_key(app, hwnd) -> String` và `split_key(key) -> (app, Option<hwnd>)`.
- `card_owns(key, win_app, win_hwnd, split_off: &[isize]) -> bool`:
  - Khoá cửa sổ thì chỉ khớp đúng hwnd của nó.
  - Khoá app thì khớp mọi cửa sổ của app, **trừ** cửa sổ đã tách thành thẻ riêng.
- `minimize_target(app, hwnd, others_on_screen, per_window_pref) -> Key`: trả khoá cửa sổ khi tuỳ chọn bật **và** app còn cửa sổ khác đang hiện trên màn hình. Ngoài ra trả khoá app, tức hành vi cũ.
- `Stage::minimize(key)` giữ nguyên: nó vốn nhận một chuỗi. `prune` và `focus` cũng không đổi luật.

### Chỗ đổi ở crates/app (có đọc lại từng chỗ)
| Chỗ | Đổi gì |
|---|---|
| `stage_minimize.rs::on_minimize` | Hỏi `minimize_target` thay vì luôn lấy `key_of(path)`. |
| `stage.rs::apply` (cất/đưa ra cửa sổ, chụp ảnh) | Lọc bằng `card_owns` thay vì so path. |
| `stage.rs::focus_app`, `observe_now` | Cửa sổ đang cất được bấm hoặc Alt+Tab tới thì dùng khoá của chính thẻ chứa nó. |
| `stage.rs::running_apps` | Thêm khoá cửa sổ còn sống, để `prune` không xoá thẻ riêng. Cửa sổ đóng thì khoá tự rơi. |
| `stage_minimize.rs` (các dòng 128, 151, 193, 219, 448) | Thay so path bằng `card_owns`. |
| Icon, tiêu đề thẻ, `excluded`, `refused` | Dùng phần app của khoá (`split_key`). Tiêu đề thẻ riêng là tiêu đề cửa sổ. |
| Tạm dừng nhạc/video khi cất | **Bỏ qua** với thẻ riêng: `pause_app` dừng cả app, sẽ dừng luôn video ở B. |
| Lưu/khôi phục (`park::save_apps` / `load_apps`) | Ghi khoá thay vì path. Mở lại thì `adoptable` thấy hwnd còn sống thì nhận lại, như hiện nay. |
| Cài đặt (`prefs`, `settings_win.rs`, i18n) | Một dòng bật/tắt kiểu dòng sẵn có. Code mới đặt trong module mới `stage_window_cards.rs`, không phình `stage.rs`. |

**Không đụng:** `crates/ui`, `fullscreen`, `gamemode`, `display_guard`, `window_home`, Alt+Tab của Azr, `platform::park`. Chỉ đổi định dạng chuỗi ghi xuống file, hàm giữ nguyên.

### Rủi ro: lỗi cũ có thể quay lại (danh sách hồi quy)
- Dòng 11–12 (đóng hoặc thu nhỏ app khác thì app trong hàng tự nhảy ra): `observe_now` đổi cách tra khoá. Phải giữ xanh toàn bộ test `observe_decision` trong `stage_behaviour.rs`.
- Dòng 19, 34 (thu nhỏ, bấm thẻ, thu nhỏ lại ngay thì cửa sổ mất; thẻ không đưa cửa sổ lên): `min.own` hiện lọc theo hwnd nên không bị ảnh hưởng. Vẫn phải chạy cổng kiểm ca "quick re-minimize".
- Dòng 35, 41 (thẻ Chrome trắng): ảnh của thẻ riêng tra theo khoá mới. Luật chống trắng giữ nguyên.
- Dòng 52 (sau trận Claude không hiện): `window_home` lọc theo `park::is_parked(hwnd)`, không theo khoá, nên không ảnh hưởng.
- Khi tuỳ chọn TẮT, `minimize_target` luôn trả khoá app, tức đúng đường cũ. Test chứng minh: `with_the_setting_off_minimizing_one_chrome_window_still_hides_the_whole_app`.

### Test viết trước (đỏ trước khi code)
Tầng 1, hành vi (`crates/core/tests/stage_behaviour.rs`):
- `minimizing_one_of_two_chrome_windows_leaves_the_other_on_screen`
- `clicking_the_window_card_brings_back_only_that_window`
- `a_single_window_app_still_goes_to_the_queue_as_the_app`
- `closing_a_window_card_removes_only_that_card`
- `with_the_setting_off_minimizing_one_chrome_window_still_hides_the_whole_app`
- `a_window_card_survives_a_restart_while_its_window_lives`

Tầng 2, biên:
- Hwnd đã chết.
- Khoá có `#` nhưng hwnd hỏng.
- Path có sẵn ký tự `#`: tách ở `#` **cuối cùng**, chỉ nhận khi phần sau là số.
- Đạt giới hạn số app trên màn hình.
- Thẻ riêng của app nằm trong `excluded`.

## 3. Cần sếp chốt
- **Q1.** A đang là thẻ, Lan thu nhỏ nốt B. Gộp thành **một thẻ Chrome** chứa cả A và B (bấm là ra cả hai), hay để **hai thẻ riêng** A và B? Ghost đề xuất: hai thẻ riêng. Đơn giản, đúng điều Lan vừa làm, và không phải trộn khoá.
- **Q2.** Bấm icon Chrome trên Dock trong lúc chỉ có thẻ riêng A nằm trong hàng. Đưa A ra, hay làm như cũ (B đang trên màn hình thì thu nhỏ cả app)? Ghost đề xuất: làm như cũ, Dock vẫn theo app. A lấy lại bằng thẻ hoặc Alt+Tab.
- **Q3.** Có tuỳ chọn trong Cài đặt, mặc định TẮT, đúng luật dự án? Hay bật thẳng cho mọi người như lần sửa chế độ game?

## 4. Kiểm tra
- `cargo fmt --check` và `cargo test --locked --workspace` xanh.
- Review độc lập trên diff.
- Cài qua cổng kiểm. Hiện cổng đang trượt vì chỗ khựng cũ `force_foreground` ở Stage, nên có thể phải sửa chỗ đó trước, hoặc sếp cho cài không đo.
- Kiểm tay:
  - 2 cửa sổ Chrome, thu nhỏ một: cửa sổ kia ở yên.
  - Bấm thẻ: đúng cửa sổ đó quay lại.
  - Đóng thẻ.
  - Tắt rồi mở lại Azr: thẻ còn.
  - Tuỳ chọn TẮT: hành vi y như cũ.
