# Azr-HA đợt 2 — plan (chờ sếp duyệt)

Ngày: 2026-12-09 · Thay cho phần chưa làm của spec `2026-12-08-azr-van-hanh-design.md`.
Nguyên tắc giữ nguyên: hành vi mới là **tuỳ chọn trong Cài đặt**, mặc định như cũ; lỗi thật sửa thẳng; agent dùng **Sonnet**.

## Tình trạng hiện tại
- **Việc C (menu phím Win): đã hoàn tác** theo lệnh sếp. Launchpad gốc của Azr giữ nguyên.
- **Việc B (thanh trên ẩn khi phóng to): xong, đã qua review**, đang nằm ở worktree agent B, chưa gộp.
- **Việc A (Stage): sẽ làm lại theo ý sếp đã nói rõ (mục E)**. Phần sửa lỗi toạ độ của A được giữ lại để dùng.
- Chưa có gì của ghost được cài lên máy sếp. Azr sếp đang chạy là **bản gốc**.

---

## Việc D — Vào LoL bị mất con trỏ chuột (lỗi, sửa thẳng)

**Nghi vấn (từ code + log của Azr trên máy sếp):**
1. Azr nhận diện "game toàn màn hình" bị **bật/tắt liên tục** trong lúc chơi (log có nhiều cặp `fullscreen: entered` → `left` cách nhau vài giây). Mỗi lần nó tưởng đã hết toàn màn hình, các lớp của Azr (dải cảm ứng mép dưới của Dock, Island, góc nóng) **bật lại và nằm đè lên game**.
2. `topmost.rs` cứ mỗi lần đổi cửa sổ là **đẩy mọi cửa sổ trong suốt của Azr lên trên cùng**, kể cả khi đang chơi game.
3. Các dải cảm ứng (`AzrEdgeStrip`) **không khai báo con trỏ chuột**. Chuột đi vào vùng đó (LoL kéo camera bằng cách đưa chuột ra mép) thì game mất quyền vẽ con trỏ, và Windows không vẽ con trỏ nào thay → con trỏ biến mất.

**Bước kiểm chứng (sếp làm, ~3 phút):**
- [ ] D0a. Tắt Azr (chuột phải icon → Thoát), vào LoL: còn mất chuột không?
- [ ] D0b. Bật Azr, Cài đặt → Dock "Cố định" + tắt Góc màn hình, vào LoL: còn mất chuột không?
Kết quả D0a/D0b cho biết chắc thủ phạm trước khi sửa.

**Sửa:**
- Nhận diện game ổn định: đã vào toàn màn hình thì **giữ trạng thái** cho tới khi **một app khác** lên trước (không nhả chỉ vì game chớp mất foreground vài trăm ms). Luật đặt ở `core` (hàm thuần, có test).
- Đang toàn màn hình thì **không đẩy lớp Azr lên trên** (`topmost::raise_all` bỏ qua).
- Dải cảm ứng khai báo con trỏ mũi tên chuẩn.

**Nghiệm thu D:** chơi 1 trận LoL 10 phút, chuột không mất lần nào, đưa chuột ra 4 mép kéo camera bình thường; Alt+Tab ra Windows rồi vào lại vẫn có chuột; Dock/Island không hiện đè lên game.

---

## Việc E — Stage Manager kiểu hàng đợi (làm lại theo ý sếp)

**Ý sếp (ghost hiểu lại):** giữ cơ chế 1 app trên màn hình chính, các app khác **xếp hàng bên phải**, và app trong hàng **vẫn chạy** (Chrome vẫn phát nhạc).

| Tình huống | Hành vi mới |
|---|---|
| Chuyển sang app khác | App cũ vào hàng bên phải (như hiện tại) |
| App trong hàng đang phát nhạc/video | **Vẫn phát** — đây là tuỳ chọn có sẵn của Azr "Tạm dừng nội dung của ứng dụng nền": **tắt** nó là xong, không cần code |
| Bấm **—** (thu nhỏ) | Vào **hàng bên phải**, không xuống Dock |
| Hàng bên phải đã đầy | App cũ nhất trong hàng **xuống Dock** (thu nhỏ), không quay lại màn hình chính |
| Màn hình chính, app ở **dạng cửa sổ** | Cho **tối đa 3 app** cùng hiện; app thứ 4 vào thì app dùng lâu nhất vào hàng |
| App **phóng to / toàn màn hình** | Chỉ **1 app** đó trên màn hình chính, các app kia vào hàng |
| App từ hàng trượt vào màn hình chính | Trượt **mượt, thẳng** vào đúng chỗ cũ, không nhảy lên trên rồi mới vào |

**Tuỳ chọn trong Cài đặt → Quản lý cửa sổ** (mặc định giữ như cũ):
- "Số app trên màn hình chính khi ở dạng cửa sổ": 1 (mặc định) / 2 / 3.
- "Bấm thu nhỏ (—) thì": Xuống Dock (mặc định) / Vào hàng bên phải.
- "Khi hàng bên phải đầy": Đưa lại màn hình (mặc định) / Xuống Dock.
- Bỏ tuỳ chọn "Đưa cửa sổ vào cột khi: Chỉ khi bấm thu nhỏ" của đợt trước (sếp không cần kiểu đó).

**Lỗi trượt khựng / nhảy lên trên (sửa thẳng):** cùng gốc với lỗi văng lên khi bấm ❐ — vị trí lưu bị lệch đúng chiều cao thanh menu, nên hiệu ứng bắt đầu sai chỗ rồi giật về. Dùng lại bản sửa toạ độ của agent A (đã có test, đã review), kiểm thêm điểm bắt đầu/kết thúc hiệu ứng.

**Kỹ thuật:** luật hàng đợi trong `core/src/stage.rs` (thêm "số app hiện tối đa", "đang phóng to", "tràn hàng → Dock"), tái dùng `minimize()` + chống Win+M và `winrect` từ worktree A; `app/src/stage.rs` chỉ nối dây (≤ 30 dòng), phần mới vào `stage_minimize.rs`.

**Test viết trước (tầng người dùng):** `switching_app_queues_the_previous_one_on_the_right`, `three_windowed_apps_share_the_main_screen`, `fourth_windowed_app_queues_the_least_recent`, `maximized_app_stands_alone_on_the_main_screen`, `minimize_sends_the_app_to_the_queue_not_the_dock`, `full_queue_sends_the_oldest_to_the_dock`, `default_settings_keep_one_app_and_original_overflow`, `slide_in_starts_at_the_queue_card_and_ends_at_the_saved_rect`.

**Nghiệm thu E** (Chrome, Discord, VS Code, File Explorer):
- [ ] E1. Mặc định: y như bản gốc.
- [ ] E2. Tắt "Tạm dừng nội dung của ứng dụng nền": YouTube vào hàng vẫn nghe tiếng.
- [ ] E3. Chọn 3 app: mở 3 app dạng cửa sổ cùng nằm trên màn hình chính, chồng nhau được; mở app thứ 4 → app dùng lâu nhất vào hàng.
- [ ] E4. Phóng to 1 app → chỉ còn nó trên màn hình chính; thu về → các app vừa vào hàng **không** tự quay lại (chọn lại từ hàng).
- [ ] E5. Bấm — → vào hàng bên phải.
- [ ] E6. Hàng đầy + chọn "Xuống Dock" → app cũ nhất xuống Dock, bấm icon Dock thì mở lại bình thường.
- [ ] E7. Trượt từ hàng vào: mượt, không nhảy lên trên, lặp 10 lần không trôi.

---

## Việc F — Dynamic Island: lời chào + thông tin nhạc/video gọn

**Hiện tại (đọc code `core::notch::state::activity`):** chế độ "Lời chào và thông tin" chỉ hiện chữ lời chào/giờ/pin; khi có nhạc nó đổi sang ô nhạc nhỏ; chế độ "Nhạc và lời bài hát" thì **nở rộng** thành trình phát to (ảnh bìa + tên + nút).

**Ý sếp:** giữ chế độ lời chào. Khi đang phát nhạc/video thì hiện **thông tin như chế độ "Nhạc và lời bài hát"** (ảnh bìa nhỏ, tên bài, nút phát/dừng) **nhưng giữ đúng khung lời chào, không nở rộng**.

| Tình huống (chế độ "Lời chào và thông tin") | Island hiện |
|---|---|
| Không phát gì | Lời chào / giờ / ngày / pin xoay vòng như cũ |
| Đang phát nhạc/video | Khung **giữ nguyên kích thước lời chào**: ảnh bìa tròn nhỏ bên trái, tên bài chạy chữ ở giữa, nút ⏯ bên phải |
| Dừng phát > 5 giây | Quay lại lời chào |
| Rê chuột / bấm vào Island | Mở bảng đầy đủ như hiện tại |

**Tuỳ chọn:** thêm dòng "Khi phát nhạc ở chế độ lời chào": Ô nhạc nhỏ (mặc định, như cũ) / Thông tin bài gọn.

**Cần sếp gửi thêm:** ảnh chụp lúc "chế độ 1 hiện nền xấu" để ghost biết đúng chỗ nền bị xấu (nền đen trống? viền? độ mờ?) và sửa luôn trong việc F.

**Kỹ thuật:** `core/src/notch/state.rs` thêm `Activity::GlanceMedia` (luật thuần + test); `app/src/notch/views.rs` thêm `compact_glance_media()` vẽ trong khung kích thước của `compact_glance`, tái dùng phần vẽ ảnh bìa/nút của `compact_player`.

**Test viết trước:** `greeting_mode_shows_compact_track_info_while_playing`, `greeting_mode_keeps_its_size_while_playing`, `greeting_returns_after_playback_stops`, `default_greeting_mode_is_unchanged`, `music_mode_still_expands`.

**Nghiệm thu F:**
- [ ] F1. Mặc định như cũ.
- [ ] F2. Bật "Thông tin bài gọn", phát YouTube → Island hiện ảnh bìa + tên + ⏯, **kích thước không đổi** so với lúc hiện lời chào.
- [ ] F3. Bấm ⏯ trên Island → dừng/phát đúng.
- [ ] F4. Dừng phát 5 giây → quay lại lời chào.

---

## Thứ tự và cách chạy
1. **D** trước (lỗi đang làm khó chịu nhất) — cần kết quả D0a/D0b của sếp.
2. Gộp **B** (đã xong) + sửa nốt lỗi nhỏ bảng wifi.
3. **E** và **F** song song: 2 agent Sonnet, mỗi agent 1 worktree, file không chồng nhau; ghost điều phối, tự chạy test, agent khác review (tối đa 3 vòng).
4. Gộp tất cả → test toàn bộ → `build.ps1` → sếp cài bản build và nghiệm thu D, E, F, B.

## Kết quả cuối — đạt khi
Tất cả checklist D, E, F (và B1–B9) tick đủ trên máy thật; mặc định không đổi gì; test viết trước, toàn bộ xanh; build release thành công; mỗi việc qua review ≤ 3 vòng.
