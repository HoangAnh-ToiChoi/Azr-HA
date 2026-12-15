# Hiệu năng theo từng bản

Mỗi bản cài lên máy sếp thì có thêm một dòng (`scripts/perf-snapshot.ps1 -Label "<tên bản>"`). Số đo trên máy thật, lúc đo không đụng chuột.
Ngưỡng của cổng kiểm: giao diện đứng ≤ 24 ms, RAM ≤ 80 MB (đang bật ảnh động trong hàng phải), CPU ≤ 0,3 %.
Bản mới tệ hơn bản trước: tìm gốc (dòng `stall`/`span` trong log) trước khi làm tiếp.

| Thời điểm | Bản | RAM riêng | CPU | Giao diện đứng > 24 ms | 3 bước chậm nhất (ms) | Azr đã chạy |
|---|---|---|---|---|---|---|
| 2026-12-15 13:00 | bản đầu (HUD, poll chậm lại) | 44,1 MB (đỉnh 91) | 0,61 % | 1 lần, lâu nhất 32 ms | live.release 31, sync_live 32 | — |
| 2026-12-15 17:55 | bản 11 (bậc thang, đổi app mượt) | 67,2 MB (đỉnh 67,3) | 0,54 % | 3 lần, lâu nhất 56 ms | menubar.render 245 (lúc khởi động), observe_now 140, apply 138 | 7 phút |
| 2026-12-15 22:10 | strip pin + chống văng | 72.8 MB (đỉnh 74.6) | 0.67 % | 5 lần, lâu nhất 74 ms | menubar.render 273, observe_now 128, apply.loop 124 | 1 phút |
