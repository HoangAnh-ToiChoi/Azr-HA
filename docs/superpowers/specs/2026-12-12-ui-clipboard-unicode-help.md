# Spec: Làm mượt popup, clipboard, tương thích Unicode và trợ giúp cài đặt

Ngày 12/12/2026. Trạng thái: **đã duyệt; đang triển khai trên nhánh riêng**.

## Mục tiêu

Làm các phần Azr người dùng chạm tới thường xuyên dễ nhìn, dễ bấm và dễ hiểu hơn:

1. Đồng bộ popup Âm thanh và Wi‑Fi với giao diện Quick Settings (Win+A), đồng thời làm chúng rộng và dễ tiếp cận hơn.
2. Cho phép chọn mục trong lịch sử clipboard để dán ngay vào ứng dụng đang dùng.
3. Tìm nguyên nhân màn hình trắng được báo cáo trên một số máy có UniKey/bộ gõ Unicode và chỉ sửa sau khi có bằng chứng.
4. Thêm nút trợ giúp “?” cạnh các tùy chỉnh trong Azr.
5. Ngăn Mission Control phủ nền tối lên desktop khi không có cửa sổ ứng dụng để hiển thị.

## 1. Popup Âm thanh và Wi‑Fi

### Hiện trạng trong code

- Âm thanh đọc giao diện theo theme hiện hành và dùng lề popup chung. Kích thước hiện tại khoảng 346 × 270 dp; khi mở dùng hiệu ứng fade.
- Wi‑Fi dùng menu nổi dùng chung. Menu cũng lấy giao diện theo theme, nhưng hiệu ứng mở/đóng và một số chi tiết bố cục khác Âm thanh.
- Menu dùng chung còn phục vụ các popup gần họ, gồm Bluetooth. Cần rà lại các popup này khi thống nhất giao diện.

### Hành vi mong muốn

- Dùng chung một bộ quy tắc giao diện cho Âm thanh, Wi‑Fi và Bluetooth: theme sáng/tối theo cài đặt hiện tại, nền đủ đục và chữ đủ tương phản trên hình nền sáng, cùng bán kính góc, đổ bóng, khoảng cách mép và kiểu chuyển động.
- Vẻ ngoài tiệm cận Quick Settings của Windows (Win+A), nhưng vẫn dùng bảng màu và theme Azr hiện tại; không phụ thuộc vào việc thay đổi giao diện hệ thống Windows.
- Giữ chung hằng số lề popup đang dùng. Các popup phải có cùng khoảng cách tới mép vùng làm việc và không tràn khỏi màn hình ở DPI hoặc màn hình phụ khác nhau.
- Mở rộng popup về phía giữa màn hình để dễ rê tới hơn; tăng vùng bấm và khoảng cách giữa các hàng tương ứng. Mọi kích thước phải co lại hợp lý khi không gian màn hình thiếu.
- Đồng bộ chuyển động mở/đóng, có độ dịch chuyển và thu/phóng nhìn thấy rõ nhưng kết thúc nhanh, không làm thao tác có cảm giác chậm. Tôn trọng cài đặt giảm chuyển động của Windows nếu ứng dụng hiện đã hỗ trợ.

### Giả định cần duyệt

Cụm “xòe ra ngoài thêm” được hiểu là **popup rộng hơn về phía giữa màn hình, giữ nguyên điểm neo và lề cạnh màn hình**, không phải cho popup tràn ra ngoài màn hình. Đề xuất thử tăng bề ngang/vùng thao tác khoảng 15% so với hiện tại, sau đó điều chỉnh theo mật độ nội dung và kích thước màn hình. Nếu ý bạn khác, hãy sửa giả định này trước khi triển khai.

## 2. Chọn clipboard là dán ngay

### Hiện trạng trong code

Chọn mục clipboard hiện gọi thao tác sao chép văn bản hoặc ảnh vào clipboard Windows. Luồng hiện tại chưa gửi thao tác dán tới cửa sổ đang được dùng.

### Hành vi mong muốn

- Khi mở lịch sử clipboard bằng phím tắt, Azr ghi nhớ cửa sổ đang có focus trước khi panel xuất hiện.
- Nhấp một mục sẽ đóng panel, khôi phục focus về cửa sổ đó, đặt đúng nội dung vào clipboard Windows rồi gửi Ctrl+V để dán ngay.
- Phím Enter trên mục đang chọn thực hiện cùng hành vi.
- Hỗ trợ mục văn bản và ảnh; giữ các định dạng clipboard hiện có của từng mục.
- Chỉ gửi thao tác dán tới cửa sổ đã lưu. Nếu cửa sổ đó không còn tồn tại hoặc không thể nhận focus, giữ nội dung đã chọn trong clipboard và báo ngắn gọn rằng cần tự dán.
- Tránh để thao tác dán hoặc cập nhật clipboard làm Azr ghi lại mục vừa chọn thành một bản sao mới ngoài ý muốn.

## 3. Điều tra màn hình trắng khi có UniKey/bộ gõ Unicode

### Quan sát và giới hạn hiện tại

Ảnh người dùng gửi cho thấy cửa sổ **UniKey 4.6 RC1** màu trắng hoàn toàn, phủ lên trò chơi. Máy người dùng không gặp hiện tượng này. Ảnh hiện có chưa chứng minh cửa sổ trắng là của Azr hay của UniKey, và chưa xác định UniKey gây ra lỗi.

### Kế hoạch điều tra

Trước khi sửa, tái hiện hoặc thu đủ thông tin từ máy gặp lỗi:

- Phiên bản Windows, Azr, UniKey/EVKey hoặc bộ gõ đang dùng; DPI, GPU/driver, theme và chế độ hiển thị của trò chơi.
- Xác nhận chính xác cửa sổ nào bị trắng: cửa sổ Azr, cửa sổ UniKey, hay một lớp phủ do Azr tạo.
- Ghi log lúc mở cửa sổ và kiểm tra nhánh khởi tạo renderer, font fallback, IME composition/message và đường vẽ lớp phủ.
- So sánh có/không có Azr; có/không có UniKey; thử một bộ gõ khác hoặc bộ gõ tiếng Việt của Windows. Thay đổi từng yếu tố một để khoanh vùng.
- Nếu tái hiện được, lưu log và ảnh kèm điều kiện tái hiện. Chỉ chọn sửa đổi sau khi xác định thành phần và đường đi gây lỗi.

### Tiêu chí sửa

- Có bước tái hiện hoặc bằng chứng log chỉ ra nguyên nhân cụ thể trước khi đổi code.
- Cửa sổ liên quan hiển thị đầy đủ, không còn trắng sau khi mở/đóng bộ gõ và chuyển ứng dụng.
- Không làm hỏng nhập tiếng Việt có dấu, composition hoặc font fallback.
- Nếu lỗi nằm hoàn toàn trong giao diện riêng của UniKey và Azr không tác động tới nó, báo rõ kết quả thay vì thêm bản vá không liên quan.

## 4. Nút “?” giải thích tùy chỉnh

- Thêm nút trợ giúp “?” cạnh mỗi tùy chỉnh có thể thay đổi trong giao diện Cài đặt Azr.
- Nhấp hoặc kích hoạt bằng bàn phím sẽ hiện lời giải thích ngắn cạnh tùy chỉnh đó; đóng được bằng Escape hoặc nhấp ra ngoài.
- Lời giải thích nêu rõ tùy chọn ảnh hưởng tới phần nào, tác dụng khi bật/tắt, và điều kiện đáng chú ý nếu có. Không chỉ lặp lại tên tùy chọn.
- Có nội dung tiếng Việt và tiếng Anh theo ngôn ngữ giao diện. Với tùy chọn không có ảnh hưởng hoặc rủi ro đặc biệt, giữ lời giải thích một câu.
- Lập danh mục theo mã tùy chọn và đối chiếu toàn bộ các điều khiển cài đặt hiện có để không bỏ sót tùy chỉnh nào. Nút “?” có vùng bấm đủ rõ nhưng không làm hàng cài đặt chật hoặc khó đọc.

## 5. Không để nền Mission Control rỗng phủ desktop

- Khi không có cửa sổ ứng dụng đủ điều kiện để hiển thị, thao tác mở Mission Control phải không tạo cửa sổ phủ toàn màn hình.
- Nguyên nhân đã xác nhận trong code: `mission::create` chỉ bỏ qua danh sách rỗng ở chế độ switcher; chế độ Mission Control thường vẫn tạo panel nền toàn màn hình. Panel không có thẻ cửa sổ khiến desktop trông như bị phủ nền tối và biến mất sau lần kích hoạt cửa sổ tiếp theo.
- Giữ nguyên hành vi Mission Control khi có cửa sổ hợp lệ.

## Tách phần trợ giúp khỏi cửa sổ Cài đặt

- Nội dung giải thích và thông số bố trí popover trợ giúp nằm trong module `settings_help` riêng.
- `settings_win` chỉ nối sự kiện và vẽ qua renderer hiện có. Không tách rộng các cửa sổ đã ổn định trong phạm vi này.
- Số dòng trong file không làm tăng thời gian chạy của app; việc tách module giúp định vị và bảo trì code.

## Phạm vi và thứ tự

1. Lập danh sách tùy chọn cài đặt và popup cùng họ; xác định nơi dùng chung theme, lề và animation.
2. Thống nhất giao diện/chuyển động popup, sau đó bổ sung phần mở rộng và vùng bấm.
3. Sửa luồng clipboard để chọn mục là dán ngay, có xử lý trường hợp không khôi phục được focus.
4. Thêm nội dung trợ giúp cho các tùy chỉnh.
5. Điều tra lỗi màn hình trắng; chỉ triển khai bản sửa nguyên nhân sau khi tái hiện/thu được bằng chứng. Báo cáo độc lập nếu thiếu máy gặp lỗi để xác nhận.

Không bao gồm thay đổi chức năng không liên quan, đổi mặc định các tùy chọn, hoặc sửa lỗi UniKey theo phỏng đoán.

## Kiểm tra nghiệm thu bằng mắt và thao tác

- Popup: mở Âm thanh, Wi‑Fi, Bluetooth và Control Center; so sánh theme sáng/tối, độ rõ chữ trên nền desktop sáng, góc/đổ bóng, lề phải và chuyển động.
- Popup: rê chuột từ mép phải tới các điều khiển; xác nhận vùng bấm dễ tới hơn, popup không bị cắt ở màn hình nhỏ, DPI cao và màn hình phụ.
- Clipboard: chọn mục văn bản ngắn/dài và ảnh bằng chuột lẫn Enter; xác nhận chúng được dán vào đúng cửa sổ đang soạn thảo, không dán nhầm vào Azr hoặc ứng dụng khác.
- Trợ giúp: mở từng loại “?” bằng chuột và bàn phím, đọc nội dung tiếng Việt/Anh, đóng bằng Escape và nhấp ngoài.
- Mission Control: mở khi không còn cửa sổ hiển thị; desktop không xuất hiện lớp nền tối rỗng. Mở lại khi có cửa sổ để xác nhận giao diện vẫn hiện đúng.
- Unicode: chạy ma trận điều tra trên máy gặp lỗi; nhập tiếng Việt có dấu trong các trường nhập của Azr và xác nhận cửa sổ được xác định là nguyên nhân không còn trắng.
- Chưa có kết quả kiểm tra nào được tuyên bố trong bản spec này. Việc build và kiểm tra sẽ thực hiện sau khi spec được duyệt và phần sửa được triển khai.

## Chờ người dùng duyệt

1. Xác nhận “xòe rộng hơn” là mở rộng về phía giữa màn hình, đề xuất khoảng 15%.
2. Xác nhận chọn clipboard bằng một lần nhấp/Enter sẽ tự dán vào cửa sổ vừa dùng.
3. Xác nhận phạm vi nút “?” là mọi tùy chỉnh có thể thay đổi trong Cài đặt.
4. Với màn hình trắng, spec yêu cầu điều tra bằng chứng trước khi chọn bản sửa; cần log/điều kiện từ máy gặp lỗi nếu không thể tái hiện trên máy phát triển.

