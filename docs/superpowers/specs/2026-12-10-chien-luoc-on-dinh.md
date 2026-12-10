# Chiến lược ổn định Azr-HA (10/12/2026)

Trạng thái: **chờ sếp duyệt**. Chưa sửa dòng code nào theo kế hoạch này.

## 1. Vì sao phải đổi chiến lược

Mấy ngày qua ghost vá từng lỗi bằng các "lớp chặn" dựa vào **đếm thời gian**, kiểu "trong 800 ms sau khi thu nhỏ thì bỏ qua". Đọc kỹ code thì thấy cả 3 nhóm lỗi đều có chung một gốc: **Azr đoán ý sếp từ các sự kiện của Windows**, mà Windows thì tự đổi cửa sổ, tự đổi màn hình liên tục. Đoán sai thì lớp chặn nào cũng thủng, nhất là khi máy chậm.

| Lỗi sếp gặp | Gốc thật (có bằng chứng trong code/log) |
|---|---|
| Thu nhỏ Chrome sang phải → một app khác tự nhảy ra | Sau khi thu nhỏ, Windows tự chuyển quyền điều khiển cho cửa sổ kế tiếp, mà đó lại là app đang nằm trong hàng phải. Stage tưởng sếp chọn app đó nên kéo nó ra màn hình. Năm lớp chặn đều dựa vào thời gian nên vẫn lọt. |
| Thu nhỏ có cảm giác như vòng lặp vô tận | Sau mỗi lần sắp xếp, Stage cố giành quyền điều khiển cho app được chọn, cứ 140 ms thử lại một lần trong suốt 2 giây. Mỗi lần thử lại sinh ra một sự kiện mới, và sự kiện đó lại khiến Stage xếp lại từ đầu. |
| Vào game hoặc alt-tab ra thì "3 cửa sổ nhảy ra" | Game đổi độ phân giải, Windows tự kéo các cửa sổ đang đỗ ngoài màn hình vào trong. Stage không phát hiện ra chuyện này nên không đỗ chúng lại. Ngoài ra, mỗi lần Azr khởi động lại, Stage **đưa hết** cửa sổ của phiên trước ra màn hình. |
| Xem video Chrome thì mất Dock và thanh menu cho tới khi thu nhỏ Chrome | Khi video bật toàn màn hình, Azr ghi nhận Chrome là "game", rồi **không bao giờ quên** cho tới khi có app khác được chọn trên 0,7 giây. |
| Trong trận LoL mất con trỏ chuột | Giả thuyết mạnh nhất: lúc vào game, Azr kéo Dock và thanh menu lên trên cùng trước khi kịp nhận ra đó là game. Thanh menu còn bị tạo lại 107 lần, mỗi lần làm Windows báo thay đổi vùng màn hình cho mọi cửa sổ, kể cả game. Azr không hề đụng trực tiếp vào con trỏ. |
| "Azr chết khi vào game" | Phần lớn các lần là **do ghost cài bản mới** (script tắt rồi bật lại Azr), trùng giờ sếp vào game. Riêng lần lúc 21:27 thì chưa rõ: Task Manager đang mở và Riot Vanguard vừa khởi động. Cần ghi log khi Azr bị tắt để biết chắc. |

## 2. Chiến lược mới: 3 nguyên tắc

### Nguyên tắc 1: Stage chỉ di chuyển cửa sổ khi sếp **chủ động yêu cầu**

Từ góc nhìn của sếp:
- Bấm thẻ ở hàng phải, bấm icon Dock, Alt+Tab, mở app mới, bấm "—" thì Stage làm đúng như hôm nay.
- Windows tự đổi cửa sổ (sau khi thu nhỏ, đóng app, thoát game, Azr khởi động lại) thì Stage **không làm gì**, chỉ ghi nhận.
- Kết quả: thu nhỏ Chrome xong thì màn hình chính trống, **không app nào tự nhảy ra**.

Kỹ thuật:
- Tách hàm `refresh()` hiện tại thành 2 hàm: `observe()` chỉ ghi nhận, không bao giờ di chuyển cửa sổ; và `process_intent()` xử lý **từng yêu cầu một** sau khi Windows đã yên.
- Cửa sổ trong hàng phải bị hạ xuống đáy thứ tự cửa sổ, để Windows không chọn nó làm "cửa sổ kế tiếp" khi trao quyền điều khiển.
- Azr chỉ giành quyền điều khiển **một lần** rồi đánh dấu lại, để không phản ứng với chính sự kiện mình vừa gây ra. Bỏ vòng thử lại 2 giây.
- Gỡ bỏ 5 lớp chặn dựa vào thời gian: `want_fg`, `min.guard`, `ignore_just_minimized`, `closed_foreground`, và phần canh giờ của `release_parked_foreground`.
- Khi game kết thúc, màn hình đổi, hoặc Azr khởi động: chạy `reconcile()` để **đỗ lại lặng lẽ** những cửa sổ bị Windows kéo vào. Khởi động thì **nhận lại** hàng đợi cũ thay vì đưa hết ra màn hình. File lưu hàng đợi được ghi thêm tên app để ghép lại.

### Nguyên tắc 2: Một trạng thái toàn màn hình duy nhất, rõ ràng

Từ góc nhìn của sếp:
- Xem video toàn màn hình thì Dock và thanh menu ẩn. Thoát toàn màn hình là chúng **hiện lại ngay**, không cần thu nhỏ Chrome.
- Trong game toàn màn hình độc quyền (LoL), Azr **không hiện, không tạo lại, không kéo lên trên** bất cứ thứ gì, kể cả khi game đổi độ phân giải hay đổi tiến trình. Rời game thì Azr hiện lại một lần.
- Phím âm lượng và các phím tắt vẫn chạy khi xem video, chỉ nhường hết cho Windows khi đang chơi game.

Kỹ thuật:
- Thêm một máy trạng thái thuần trong `core`, gồm 3 trạng thái **Bình thường / Video toàn màn hình / Game độc quyền**, có độ trễ chống nhấp nháy.
- Video không còn bị ghi nhớ là "game". Muốn được coi là game phải đủ tín hiệu D3D thật trong nhiều lần đo liên tiếp.
- Mọi bề mặt của Azr (Dock, thanh menu, đảo, HUD, widget, góc màn hình) chỉ phản ứng khi trạng thái **chuyển**, không có bộ đếm giờ riêng.
- Khi ở trạng thái game: chặn việc kéo cửa sổ lên trên cùng, chặn tạo lại thanh menu, chặn đăng ký lại vùng màn hình. Kiểm tra toàn màn hình **ngay lập tức** mỗi khi đổi cửa sổ, thay vì chờ chu kỳ 120 ms.

### Nguyên tắc 3: Đo trước, sửa sau

- Thêm ghi log khi Azr chết:
  - Bắt lỗi ở tầng thấp, ghi file dump khi crash.
  - Guard ghi lại mã thoát của Azr: phân biệt bị tiến trình khác tắt, crash, hay thoát bình thường.
  - Lúc khởi động ghi lại ai đã bật Azr.
- Cài bản mới cho sếp chỉ khi **sếp không đang chơi game**. Ghost sẽ hỏi trước.

## 2b. Nguyên tắc 4 (sếp duyệt 10/12): Tối ưu RAM/CPU có mục tiêu
- Mục tiêu: chạy nền **≤ 50 MB RAM**, **< 0,3% CPU**. Có script đo; vượt mục tiêu thì không cài.
- Tạo khi cần, huỷ khi đóng: Control Center, Cài đặt, Launchpad/Tìm kiếm, Widget gallery.
- Gộp bớt luồng chỉ ngồi chờ (hiện 54 luồng). Hạ trần bộ đệm (ảnh copy 24 MB, dọn khi lâu không dùng).

## 3. Thứ tự làm (mỗi bước đều có test trước, review độc lập, rồi mới cài)

1. **Nguyên tắc 3 (log)**: nhỏ, làm trước để có bằng chứng cho mọi bước sau.
2. **Nguyên tắc 2 (toàn màn hình)**: sửa lỗi video Chrome và lỗi mất chuột trong game.
3. **Nguyên tắc 1 (Stage)**: lớn nhất, chia 2 phần:
   - 3a: ghi nhận và xử lý từng yêu cầu, bỏ các lớp chặn thời gian.
   - 3b: đỗ lại lặng lẽ, nhận lại hàng đợi khi khởi động.
4. **Việc còn dở** (sau khi 1–3 ổn):
   - Thanh tiêu đề bảng nhớ tạm đang nuốt cú bấm vào ô lọc.
   - Thanh trượt "độ mờ kính" của Dock chưa có tác dụng.
   - `above_fullscreen` là cài đặt ma (lưu được nhưng không dùng ở đâu).
   - Tuỳ chọn ẩn bảng chia màn hình bị mất sau khi Explorer khởi động lại.
   - Danh sách `no_shot` không bao giờ được dọn.
   - Chữ "hình ảnh" đang viết cứng, chưa qua bộ dịch.
   - Chạy hết checklist nghiệm thu ngày 9/12 trên máy thật.

Test viết trước, đặt tên theo tình huống người dùng, ví dụ:
- `minimizing_chrome_never_brings_a_queued_app_on_screen`
- `foreground_change_not_caused_by_azr_changes_nothing`
- `game_exit_with_displaced_parked_windows_reparks_them`
- `startup_with_parked_windows_keeps_them_parked`
- `chrome_leaving_video_fullscreen_shows_dock_again`
- `lol_pid_flip_during_mode_switch_stays_exclusive`
- `exclusive_game_blocks_raise_and_menubar_create`

## 4. Giữ lại và tái sử dụng

- Luật trong `core::Stage`: `focus_ex`, `minimize`, `add_to_stage`, `prune`, cùng toàn bộ test hiện có.
- `park::park`, `unpark`, `is_parked`.
- Phần di chuyển và hiệu ứng trong `apply()`: `start_fly`, `focus_app`, `bring_app`.
- `dock_click`, `is_double_click`, `minimize_route`, `display_guard`, `reconfigure_now`.
- Mọi cài đặt hiện có giữ nguyên tên và ý nghĩa.

## 5. Rủi ro

- Bước 3 đụng vào phần lõi của Stage. Ghost sẽ làm trên nhánh riêng và chỉ gộp khi đủ test kèm review.
- Trong lúc làm, máy sếp vẫn chạy bản hiện tại.
- Giả thuyết mất chuột chưa chắc chắn 100%. Sau bước 2, sếp vào trận thử lại. Log ở bước 1 sẽ cho biết thêm.
