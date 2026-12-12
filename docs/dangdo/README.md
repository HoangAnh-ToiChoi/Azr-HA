# Việc còn dở sau bản mốc 18:20

Bản mốc đang được giữ để khôi phục:

- Gói: `dist/build-52e7de186a1a4abcb381bb87bf7ed55f/Azr-0.1.14-portable.zip`
- `azr.exe` SHA-256: `673AE22C72D0CBBED438EF5268C58928AAC6AC2FD4139916FCD09C725261EFBD`
- Tạo ngày 12/12/2026 lúc khoảng 18:20.

> Các mục dưới đây là những yêu cầu phát sinh sau bản mốc nhưng chưa có bản mới nào vượt qua cổng đo để thay thế nó. Một số đã có thay đổi trong source và gói thử nghiệm; chúng chưa được xem là hoàn tất vì gói thử bị cổng đo đánh trượt hoặc chưa được kiểm chứng đủ theo các tình huống bên dưới.

## 1. Stage: hàng đợi bên phải và bấm liên tiếp

- Khi thêm app, các thẻ cũ trượt xuống nhưng vùng bấm phải luôn khớp với thẻ đang nhìn thấy.
- Thử bấm liên tiếp thẻ dưới cùng 3–5 lần, chỉ sau khi lần trượt trước kết thúc; luôn mở đúng app, không mở nhầm app bên cạnh hoặc app đã chọn trước đó.
- Thử hàng đợi đầy, bật/tắt tiêu đề, đặt hàng đợi trái/phải và màn hình nhỏ; thẻ cuối vẫn nhìn thấy và bấm được, không đè lên vùng làm việc.
- Giữ nguyên thứ tự hàng đợi, quy tắc đưa app ra trước và hành vi game.
- Trạng thái: đã có thay đổi thử nghiệm ở Stage, nhưng các gói thử mới chưa qua cổng độ mượt; chưa xác nhận đủ bằng thao tác thực tế các trường hợp trên.

## 2. Stage: chuyển app, thu nhỏ, đóng app và nền đen

- Làm mượt chuyển app từ hàng đợi vào màn hình chính; giảm khựng ở đoạn kết thúc chuyển động và bàn giao foreground.
- Không lặp chuyển động hoặc đưa app nhảy qua lại khi thu nhỏ/đóng cửa sổ, kể cả khi bật tiết kiệm pin.
- Dọn overlay sau khi app đóng, sau khi đóng app cuối cùng và khi tắt Stage; không để nền đen/ảnh ma trên desktop.
- Kiểm tra riêng lúc target đóng giữa animation và lúc Windows chậm gửi sự kiện foreground.
- Trạng thái: có thay đổi thử nghiệm trong Stage/GFX; gate vẫn ghi nhận khựng trên 24 ms nên chưa đạt.

## 3. Thanh âm lượng và độ sáng

- Khi kéo, nút trượt, phần tô nền và số phần trăm phải theo con trỏ tức thời, không trễ tới lúc thả chuột hoặc nhảy quá đoạn.
- Cập nhật từ Windows hay từ điều khiển khác không được kéo ngược vị trí trong lúc người dùng đang kéo; sau khi thả thì đồng bộ lại với giá trị hệ thống.
- Nếu phần cứng không hỗ trợ hoặc lệnh chỉnh độ sáng thất bại, báo trạng thái lỗi rõ ràng.
- Kiểm tra riêng âm lượng thiết bị, âm lượng từng app và độ sáng.
- Trạng thái: đã có thay đổi thử nghiệm và build được; chưa xác nhận đầy đủ trên phần cứng thực tế.

## 4. Thông báo cập nhật của Azr

- Thông báo riêng do Azr tạo xuất hiện ở góc trên bên phải, dùng theme popup chung, chữ dễ đọc và animation vào/ra mượt.
- Chỉ thay đường thông báo cập nhật của Azr; không can thiệp vị trí thông báo Windows hay app khác.
- Trạng thái: đã có popup thử nghiệm; chưa xác nhận bằng một thông báo cập nhật thực tế trên máy.

## 5. Đo hiệu năng và phát hành

- Tối ưu CPU/RAM mà vẫn giữ live preview và chuyển động Stage dùng được.
- Đo lại sau khi kịch bản thao tác hoàn tất; phân biệt RAM riêng với working set và đo tổng các tiến trình Azr, không chỉ tiến trình UI.
- Chỉ tạo tên gói `main` sau khi bản mới qua kiểm tra độ mượt, CPU/RAM và hồi quy.
- Kết quả gần nhất của gói thử: RAM riêng khoảng 57 MiB (đỉnh khoảng 76 MiB), CPU 0,47%; 4 khựng 28–39 ms. Cổng kiểm tra yêu cầu CPU không quá 0,30% và không có khựng trên 24 ms, nên gói đó bị đánh trượt.

## 6. Hồi quy game

- Xác nhận game fullscreen vẫn giữ nguyên routing/Alt+Tab và không bị Stage hoặc menubar làm mất focus.
- Chạy kiểm tra game riêng trước khi đánh dấu bản thay thế ổn định; chưa có kết quả xác nhận trên LoL cho các gói thử mới.

## Nguyên tắc tiếp tục

- Dùng bản mốc 18:20 làm đường lui; không ghi đè bản này.
- Giữ phạm vi sửa trong các mục trên, không refactor chức năng khác.
- Chỉ gọi bản mới là bản chính sau khi cổng đo đạt và các kiểm tra hồi quy cần thiết đã có kết quả.

## Mốc hiệu năng bản đang cài

- Gói tham chiếu: `build-52e7de186a1a4abcb381bb87bf7ed55f` (12/12/2026, khoảng 18:20); SHA-256 `673AE22C72D0CBBED438EF5268C58928AAC6AC2FD4139916FCD09C725261EFBD`.
- Đo trên tiến trình UI bằng `scripts/measure-ram.ps1 -Seconds 20 -MaxMb 100 -MaxCpu 100`: RAM riêng hiện tại 42.5 MB, đỉnh 56.3 MB; CPU 0.27%; 31 luồng. Lệnh báo OK. Đây là mốc theo trạng thái sử dụng lúc đo, không phải mức idle tuyệt đối.
- So build mới bằng cùng máy, cùng script/thời lượng và cùng trạng thái sử dụng. Chỉ dừng và hỏi có rollback khi cả RAM riêng/đỉnh lẫn CPU cùng tăng hơn 5% so với mốc tương ứng; nếu chưa đồng thời vượt ngưỡng thì giữ bản mới.
- Tên gói build mới dùng tuần tự `build-1`, `build-2`, ...; không ghi đè hoặc xóa gói mốc.

## Kết quả `build-1`

- Gói: `dist/build-1/Azr-0.1.14-portable.zip`; SHA-256 `02C9689A737FE837C0833E60C260ECAD48B4916106FF1C00901B5EE4090B3AE6`. Đã cài qua `scripts/install-gate.ps1`; hash file đang cài khớp gói này.
- Cổng tự động: `SMOOTH`, 0 khựng trên 24 ms; kiểm tra minimize, quick re-minimize, rê hàng đợi và mở/đóng Island đều chạy. Đo RAM riêng 59.6 MB, đỉnh 60.2 MB, CPU 0.12%, 47 luồng; cổng báo `OK` và `GATE: PASS` (cho phép RAM 80 MB khi live preview đang bật).
- So mốc: RAM hiện tại +40.2%, đỉnh +6.9%; CPU giảm từ 0.27% xuống 0.12%. Chỉ RAM tăng quá 5%, CPU giảm nên theo quy tắc đã thống nhất giữ build-1, không hỏi rollback.
- File đang chạy `D:\DATA\Azr-HA\azr.exe` có cùng SHA-256 với build-1. Kiểm tra bằng mắt thao tác kéo từng thanh, bấm Stage liên tiếp, công tắc thông báo và vào game vẫn cần người dùng xác nhận.
