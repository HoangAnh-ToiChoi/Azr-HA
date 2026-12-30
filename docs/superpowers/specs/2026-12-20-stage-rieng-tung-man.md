# Stage riêng từng màn hình

Ngày: 20/12/2026 · Trạng thái: **sếp duyệt 30/12/2026** · Đã viết code, chưa thử trên hai màn thật.

## 1. Người dùng thấy gì

### Bây giờ
Sếp dùng spacedesk: màn 1 là laptop, màn 2 là điện thoại, Discord đang mở ở màn 2. Sếp mở Chrome ở màn 1. **Discord ở màn 2 cũng bị cất vào hàng phải**, dù sếp không động gì tới màn 2.

Lý do: luật Stage (`core::stage::Stage::focus`) không biết có nhiều màn. Mọi cửa sổ trên mọi màn là chung một "sân khấu", nên mở app ở đâu thì dọn hết chỗ khác.

(Lỗi Discord quay về nhỏ dần đã sửa riêng ở `fix/park-dpi-size`. Spec này chỉ bàn chuyện có nên động tới màn kia hay không.)

### Sau khi làm (tuỳ chọn BẬT)
| Sếp làm gì | Sếp thấy gì |
|---|---|
| Mở Chrome ở màn 1, Discord đang ở màn 2 | Chỉ app ở màn 1 bị cất. Discord đứng yên ở màn 2. |
| Bấm vào Discord ở màn 2 | Chỉ app khác ở màn 2 bị cất. Màn 1 đứng yên. |
| Thu nhỏ Discord ở màn 2 | Như cũ: bay vào hàng phải, thành một thẻ. |
| Bấm thẻ Discord trong hàng phải | Discord quay về **màn 2** (chỗ cũ). Chỉ app ở màn 2 bị cất nhường chỗ. |
| Kéo Discord từ màn 2 sang màn 1 | Discord tính là app của màn 1 từ lúc thả chuột. |
| Rút điện thoại (spacedesk ngắt) | Windows tự dồn cửa sổ về màn 1. Từ đó tính là app của màn 1. |
| Chỉ có một màn | Y như bây giờ. |

**Tuỳ chọn:** Cài đặt → Stage: "Mỗi màn hình một sân khấu riêng". **Mặc định TẮT**, tức Stage chạy y như hiện tại.

**Không đổi:** hàng phải vẫn nằm ở màn chính, thu nhỏ, đóng, Dock, Alt+Tab, chế độ game, Stage TẮT, ảnh động.

## 2. Kỹ thuật

### Ý chính: lọc danh sách "phải cất", không viết lại Stage
`Stage::focus` trả về `Change { park, show, minimize }`. Tuỳ chọn bật thì chỉ giữ trong `park` những app đang ở **cùng màn** với app vừa được mở. App ở màn khác ở lại trong `current` (vẫn tính là đang trên màn hình).

Giống React: không sửa reducer mà thêm một `.filter()` lên danh sách nó trả ra, chỉ chạy khi tuỳ chọn bật.

### Luật (crates/core, hàm thuần)
Trong `crates/core/src/stage.rs`, cạnh `focus_ex`:
- `Stage::focus_on_screen(app, running, maximized, screen_of: &dyn Fn(&str) -> Option<u32>) -> Change`:
  - Tuỳ chọn tắt, hoặc chỉ có một màn: gọi `focus_ex` y như cũ.
  - Bật: chạy `focus_ex`, rồi app nào trong `park` có `screen_of(a) != screen_of(app)` thì bỏ khỏi `park` và trả lại `current`.
  - Không biết màn (`None`, cửa sổ vừa đóng): xử như cùng màn, tức hành vi cũ.
- `screen_apps` (số app chung màn) tính **theo từng màn**: đếm `current` của cùng màn.

### Chỗ đổi ở crates/app
| Chỗ | Đổi gì |
|---|---|
| `stage.rs` nơi gọi `focus_ex` | Gọi `focus_on_screen`, truyền hàm tra màn: `MonitorFromWindow` của cửa sổ chính của app (platform, đã có `areas`). |
| `settings_win.rs` | Thêm một dòng bật/tắt theo kiểu dòng sẵn có (mục Stage), code dòng mới đặt ở module riêng. |
| `core` settings | Thêm `stage_per_screen: bool`, mặc định `false`. |

### Test viết trước
- `opening_chrome_on_the_laptop_leaves_discord_on_the_phone_screen`
- `clicking_discord_on_the_phone_only_clears_the_phone_screen`
- `a_strip_card_comes_back_to_its_own_screen_and_clears_only_that_one`
- `with_the_option_off_opening_an_app_clears_every_screen` (giữ hành vi cũ)
- `a_window_whose_screen_is_unknown_is_treated_as_the_same_screen`
- `one_monitor_behaves_exactly_as_before`

### Hiệu năng
Mỗi lần focus tra thêm `MonitorFromWindow` cho vài cửa sổ (micro giây). Không hỏi định kỳ, không luồng mới, RAM không tăng. Giao diện đứng ≤ 24 ms như cũ.

### Rủi ro / hồi quy cần đọc lại
`docs/kiem-tra-hoi-quy.md` các dòng về `focus`, "1 app/màn hình" (dòng 91), Stage sau game (`resume_quiet`). Sau game, luật mới không được làm cửa sổ màn 2 bị dọn.

## 3. Sếp chốt
- **Q1.** App có cửa sổ ở cả hai màn (Chrome mở 2 cửa sổ, mỗi màn một cái): sếp mở app khác ở màn 1 thì Chrome có bị cất không? Ghost đề xuất: **chỉ cất cửa sổ Chrome ở màn 1** nếu "Thu nhỏ từng cửa sổ" đang bật. Tắt thì Chrome ở yên (để không kéo mất cửa sổ ở màn 2).
- **Q2.** Hàng phải chỉ ở màn chính (như bây giờ), hay mỗi màn một hàng? Ghost đề xuất: **chỉ màn chính**, làm mỗi màn một hàng là việc lớn hơn nhiều.

## 4. Khi làm (30/12/2026)
- Q1, Q2 theo đề xuất ở trên.
- Luật nằm ở `crates/core/src/stage_screens.rs`: tạm nhấc app màn khác ra khỏi `current`, chạy luật cũ, rồi đặt lại (thay cho `focus_on_screen`).
- Thêm so với bản đầu: **thu nhỏ** và **bấm nền desktop** cũng chỉ dọn màn đang thao tác. Luật cũ cất cả nhóm trên mọi màn.
- Màn của app trong hàng phải là màn nó sẽ quay về (`Parked.rect`). Bấm nền desktop thì lấy màn có con trỏ.
