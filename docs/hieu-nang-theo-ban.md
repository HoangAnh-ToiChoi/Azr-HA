# Hiệu năng theo từng bản

Mỗi bản cài lên máy sếp thì có thêm một dòng (`scripts/perf-snapshot.ps1 -Label "<tên bản>"`). Số đo trên máy thật, lúc đo không đụng chuột.
Ngưỡng của cổng kiểm: giao diện đứng ≤ 24 ms, RAM ≤ 80 MB (đang bật ảnh động trong hàng phải), CPU ≤ 0,3 %.
Bản mới tệ hơn bản trước: tìm gốc (dòng `stall`/`span` trong log) trước khi làm tiếp.

| Thời điểm | Bản | RAM riêng | CPU | Giao diện đứng > 24 ms | 3 bước chậm nhất (ms) | Azr đã chạy |
|---|---|---|---|---|---|---|
| 2026-12-15 13:00 | bản đầu (HUD, poll chậm lại) | 44,1 MB (đỉnh 91) | 0,61 % | 1 lần, lâu nhất 32 ms | live.release 31, sync_live 32 | — |
| 2026-12-15 17:55 | bản 11 (bậc thang, đổi app mượt) | 67,2 MB (đỉnh 67,3) | 0,54 % | 3 lần, lâu nhất 56 ms | menubar.render 245 (lúc khởi động), observe_now 140, apply 138 | 7 phút |
| 2026-12-15 22:10 | strip pin + chống văng | 72.8 MB (đỉnh 74.6) | 0.67 % | 5 lần, lâu nhất 74 ms | menubar.render 273, observe_now 128, apply.loop 124 | 1 phút |
| 2026-12-16 00:34 | game release + docker | 65.2 MB (đỉnh 67.0) | 0.77 % | 4 lần, lâu nhất 62 ms | menubar.render 303, observe_now 155, apply 153 | 1 phút |
| 2026-12-16 00:49 | docker dashboard link | 65.9 MB (đỉnh 67.4) | 0.88 % | 7 lần, lâu nhất 81 ms | menubar.render 407, observe_now 338, apply 335 | 1 phút |
| 2026-12-16 01:04 | hud theo game, bo xep lai sau tran | 66.4 MB (đỉnh 66.6) | 0.72 % | 1 lần, lâu nhất 72 ms | menubar.render 385, observe_now 205, apply 203 | 1 phút |
| 2026-12-16 01:09 | readme-vip-pro-2 + docker | 65.6 MB (đỉnh 104.9) | 3.96 % | 2 lần, lâu nhất 68 ms | menubar.render 289, observe_now 155, apply.loop 153 | 1 phút |
| 2026-12-16 01:11 | readme-vip-pro-2 + docker (lan 2) | 65.8 MB (đỉnh 66.5) | 0.85 % | 9 lần, lâu nhất 106 ms | menubar.render 289, observe_now 155, apply 153 | 2 phút |
| 2026-12-16 01:22 | fix/game-release-and-dock-launch | 64.0 MB (đỉnh 64.1) | 0.52 % | 2 lần, lâu nhất 63 ms | menubar.render 308, observe_now 153, apply 151 | 1 phút |
| 2026-12-16 01:28 | sau tran khong keo cua so khac | 66.7 MB (đỉnh 66.8) | 0.45 % | 1 lần, lâu nhất 53 ms | menubar.render 269, observe_now 133, apply.loop 131 | 1 phút |
| 2026-12-16 21:04 | fix/downloads-known-folder | 63.8 MB (đỉnh 84.3) | 0.54 % | 2 lần, lâu nhất 83 ms | menubar.render 319, observe_now 234, apply 232 | 0 phút |
| 2026-12-16 21:09 | fix/downloads-known-folder (lan 2; 177/191 lần đứng rơi vào đúng phút ghost điều khiển màn hình bằng computer-use, ngoài phút đó 2–4 lần/phút như bản cũ) | 67.7 MB (đỉnh 70.4) | 0.50 % | 191 lần, lâu nhất 2721 ms | menubar.render 319, observe_now 234, apply 232 | 6 phút |
| 2026-12-16 21:33 | fix minimize loop (nhieu app cung luc) | 82.4 MB (đỉnh 83.9) | 0.58 % | 18 lần, lâu nhất 140 ms | menubar.render 566, observe_now 389, apply.loop 385 | 3 phút |
| 2026-12-16 21:34 | fix minimize loop (lan 2, may yen) | 69.6 MB (đỉnh 81.9) | 0.55 % | 20 lần, lâu nhất 140 ms | menubar.render 566, observe_now 389, apply.loop 385 | 4 phút |
| 2026-12-16 22:12 | vip pro 3 | 65.3 MB (đỉnh 65.3) | 0.71 % | 4 lần, lâu nhất 88 ms | menubar.render 313, observe_now 309, apply.loop 307 | 1 phút |
| 2026-12-17 00:43 | fix/force-quit-brain-recents5 (Win+Tab, buoc dong dau nao) | 67.8 MB (đỉnh 67.8) | 0.66 % | 6 lần, lâu nhất 82 ms | menubar.render 262, observe_now 144, apply.loop 142 | 1 phút |
| 2026-12-17 19:18 | fix/force-quit-brain-recents5 (mau do, % keo am luong) | 72.6 MB (đỉnh 72.7) | 0.84 % | 7 lần, lâu nhất 352 ms | menubar.render 239, observe_now 217, apply 216 | 1 phút |
| 2026-12-18 16:10 | CS2 lech chuot (nha dai thanh menu) | 35.8 MB (đỉnh 66.3) | 0.67 % | 12 lần, lâu nhất 324 ms | menubar.render 232, observe_now 174, apply 172 | 1 phút |
| 2026-12-18 16:24 | Dock het ket sau keo icon, nhan game som | 77.1 MB (đỉnh 79.5) | 3.87 % | 1 lần, lâu nhất 82 ms | menubar.render 247, observe_now 87, apply 85 | 1 phút |
| 2026-12-18 16:33 | CS2 chinh cua so ve khit man hinh | 66.9 MB (đỉnh 76.8) | 0.61 % | 3 lần, lâu nhất 93 ms | menubar.render 252, observe_now 246, apply.loop 243 | 2 phút |
| 2026-12-18 17:04 | Buoc thoat tat sach app chay ngam | 68.7 MB (đỉnh 69.5) | 0.41 % | 2 lần, lâu nhất 81 ms | menubar.render 233, observe_now 190, apply 188 | 1 phút |
| 2026-12-23 08:56 | Mot thanh am luong, do UniKey nhe, Dock het khung khi mo app | 73.3 MB (đỉnh 73.3) | 0.38 % | 3 lần, lâu nhất 79 ms | menubar.render 272, observe_now 232, apply.loop 227 | 3 phút |
| 2026-12-25 15:59 | Nut X xoa tat ca, het khung khi mo app moi | 70.0 MB (đỉnh 70.1) | 0.26 % | 3 lần, lâu nhất 91 ms | observe_now 268, apply.loop 266, apply 266 | 5 phút |
| 2026-12-25 16:16 | Win+A trang con: Tap trung, Chia se, Man hinh | 64.6 MB (đỉnh 64.6) | 0.13 % | 2 lần, lâu nhất 67 ms | observe_now 253, apply 251, apply.loop 250 | 2 phút |
| 2026-12-25 16:59 | Win+P bam duoc 4 dong, o nhac chung nguon voi island | 63.6 MB (đỉnh 75.3) | 0.21 % | 4 lần, lâu nhất 88 ms | menubar.render 210, observe_now 207, apply 205 | 3 phút |
| 2026-12-25 17:06 | Trang con va Win+P cung nen voi Win+A | 68.5 MB (đỉnh 69.2) | 0.11 % | 10 lần, lâu nhất 85 ms | observe_now 255, apply 253, apply.loop 252 | 2 phút |
| 2026-12-25 17:25 | Wi-Fi cung nen Win+A, nhap mat khau trong Azr | 66.6 MB (đỉnh 94.1) | 0.23 % | 5 lần, lâu nhất 78 ms | observe_now 298, apply 296, apply.loop 295 | 5 phút |
| 2026-12-25 17:48 | Nut Ket noi Wi-Fi moi | 67.8 MB (đỉnh 67.8) | 0.12 % | 6 lần, lâu nhất 66 ms | observe_now 233, apply.loop 231, apply 231 | 3 phút |
| 2026-12-26 01:59 | ban phu admin trong Program Files | 65.9 MB (đỉnh 66.0) | 0.23 % | 2 lần, lâu nhất 84 ms | menubar.render 352, observe_now 333, apply 330 | 2 phút |
| 2026-12-26 11:14 | 4 loi: vang cua so, vien goc trai, CS2, Dock admin | 65.0 MB (đỉnh 65.1) | 0.10 % | 3 lần, lâu nhất 83 ms | menubar.render 250, observe_now 78, apply.loop 76 | 5 phút |
| 2026-12-27 21:12 | ba theme + dock 27/12 | 76.7 MB (đỉnh 65.6) | 0.57 % | 4 lần, lâu nhất 119 ms | observe_now 340, apply 337, apply.loop 336 | 1 phút |
| 2026-12-27 22:01 | gop Dock macOS + thanh menu macOS | 29.5 MB (đỉnh 29.6) | 0.22 % | 10 lần, lâu nhất 131 ms | menubar.render 452, menubar.items 452, menubar.relayout 263 | 1 phút |
| 2026-12-27 22:27 | gop Dock + het khung khi tat anh dong | 73.4 MB (đỉnh 73.4) | 0.57 % | 4 lần, lâu nhất 76 ms | menubar.render 227, observe_now 149, apply.loop 146 | 2 phút |
| 2026-12-27 23:19 | Dock giu icon cu + doi ten app | 70.3 MB (đỉnh 82.1) | 0.33 % | 1 lần, lâu nhất 24 ms | menubar.render 302, menubar.shadow 184, observe_now 171 | 1 phút |
| 2026-12-27 23:47 | sua Zalo ghim bi doi icon | 73.7 MB (đỉnh 73.7) | 0.77 % | 17 lần, lâu nhất 63 ms | menubar.render 427, menubar.shadow 271, observe_now 228 | 1 phút |
| 2026-12-28 01:31 | sua van cua so, bang lich, icon Dock, giam CPU | 85.2 MB (đỉnh 85.2) | 0.18 % | 13 lần, lâu nhất 196 ms | menubar.render 453, menubar.shadow 284, menubar.items 167 | 4 phút |
| 2026-12-28 02:18 | CS2 bung cua so truoc khi dua ra truoc | 31.8 MB (đỉnh 31.8) | 0.14 % | 2 lần, lâu nhất 57 ms | menubar.render 295, menubar.shadow 206, observe_now 96 | 1 phút |
| 2026-12-28 02:25 | vip pro 5 (cai tu git) | 32.0 MB (đỉnh 62.8) | 0.27 % | 4 lần, lâu nhất 44 ms | menubar.render 319, menubar.shadow 215, menubar.items 103 | 1 phút |
| 2026-12-28 03:20 | vip pro 6: nền chung, icon Delta Force (chạy pin) | 29.0 MB (đỉnh 29.0) | 0.22 % | 4 lần, lâu nhất 1378 ms | poll.fullscreen 1377, poll.shell_state 1377, menubar.render 398 | 2 phút |
| 2026-12-28 10:09 | con trỏ Mac + hết khựng khi đổi app, thu nhỏ | 63.5 MB (đỉnh 63.6) | 0.24 % | 1 lần, lâu nhất 33 ms | menubar.render 371, menubar.shadow 232, menubar.items 137 | 2 phút |
| 2026-12-28 12:08 | 17 con tro Mac, ban tay tren app | 64.6 MB (đỉnh 64.7) | 0.30 % | 4 lần, lâu nhất 34 ms | menubar.render 424, menubar.shadow 264, menubar.items 158 | 3 phút |
| 2026-12-28 13:49 | Dock muot, con tro manh, vien dao, UniKey theo game | 81.8 MB (đỉnh 90.3) | 0.23 % | 0 lần, lâu nhất 0 ms | menubar.render 220, observe_now 187, apply.loop 185 | 4 phút |
| 2026-12-28 14:08 | Con tro chu dang Mac, Dynamic Island vien loe, can chu giua | 64.9 MB (đỉnh 65.2) | 0.14 % | 0 lần, lâu nhất 0 ms | menubar.render 261, observe_now 197, apply 195 | 2 phút |
| 2026-12-28 14:51 | con tro kieu macOS 26, 115% | 66.5 MB (đỉnh 66.7) | 0.15 % | 0 lần, lâu nhất 0 ms | menubar.render 347, observe_now 236, apply 234 | 2 phút |
| 2026-12-28 15:39 | Con tro chu mau B, tay xoe tay nam, mot cong tac, 110% | 68.0 MB (đỉnh 88.6) | 0.54 % | 0 lần, lâu nhất 0 ms | menubar.render 253, menubar.shadow 176, observe_now 146 | 2 phút |
| 2026-12-28 16:05 | Dock ve nhip vip pro 6 | 68.0 MB (đỉnh 68.7) | 0.26 % | 0 lần, lâu nhất 0 ms | menubar.render 231, menubar.shadow 139, observe_now 137 | 1 phút |
| 2026-12-28 16:33 | Giu con tro chu khi boi den, vien dam | 78.0 MB (đỉnh 81.1) | 0.28 % | 23 lần, lâu nhất 592 ms | poll.fullscreen 591, poll.guard 563, menubar.render 246 | 6 phút |
| 2026-12-28 16:48 | Tay nam khi keo file, UniKey ve V khi tab ra | 71.2 MB (đỉnh 71.2) | 0.16 % | 0 lần, lâu nhất 0 ms | menubar.render 250, observe_now 186, apply 185 | 2 phút |
| 2026-12-29 15:25 | ba cham 29-12 (bat) | 82.6 MB (đỉnh 82.6) | 0.20 % | 1 lần, lâu nhất 41 ms | menubar.render 312, menubar.shadow 200, rebuild 159 | 5 phút |
| 2026-12-29 16:02 | ba cham kieu macOS, vao truoc cua so | 71.6 MB (đỉnh 71.7) | 0.27 % | 1 lần, lâu nhất 26 ms | menubar.render 236, menubar.shadow 158, rebuild 98 | 2 phút |
| 2026-12-29 17:28 | ba cham theo Chrome, nut xanh phong to | 74.7 MB (đỉnh 74.7) | 0.20 % | 0 lần, lâu nhất 0 ms | menubar.render 249, menubar.shadow 176, rebuild 152 | 2 phút |
| 2026-12-30 09:05 | sua focus Zed, vet trang, thanh menu | 73.9 MB (đỉnh 73.9) | 0.27 % | 0 lần, lâu nhất 0 ms | menubar.render 252, menubar.shadow 178, observe_now 115 | 3 phút |
| 2026-12-30 09:58 | ba cham cho cua so mo khong focus (SkipChecks) | 84.4 MB (đỉnh 86.3) | 3.95 % | 2 lần, lâu nhất 39 ms | menubar.render 259, menubar.shadow 173, rebuild 149 | 1 phút |
| 2026-12-30 09:59 | ba cham cho cua so mo khong focus (do lai) | 84.8 MB (đỉnh 108.0) | 0.54 % | 4 lần, lâu nhất 58 ms | menubar.render 259, menubar.shadow 173, rebuild 149 | 2 phút |
| 2026-12-30 10:26 | ba cham cho moi cua so, wifi, tai ve | 74.9 MB (đỉnh 75.0) | 0.19 % | 1 lần, lâu nhất 99 ms | menubar.render 249, menubar.shadow 162, observe_now 88 | 2 phút |
| 2026-12-30 18:46 | ba cham khong ket duoi day, don code thua, het chup lap | 67.0 MB (đỉnh 67.1) | 0.15 % | 1 lần, lâu nhất 40 ms | menubar.render 428, menubar.shadow 284, menubar.items 142 | 2 phút |
| 2026-12-30 19:52 | Stage tung man, Zalo len goc phai, menu chi hien lenh chay duoc, bat san cai hay | 34.6 MB (đỉnh 41.5) | 0.12 % | 1 lần, lâu nhất 38 ms | menubar.render 261, observe_now 230, apply 228 | 2 phút |
| 2026-12-30 20:02 | Menu: bam sang menu khac khong tat, co duong thoat toan man hinh | 74.6 MB (đỉnh 74.6) | 0.11 % | 0 lần, lâu nhất 0 ms | menubar.render 369, menubar.shadow 202, menubar.items 165 | 2 phút |
| 2026-12-30 20:28 | The dong giu 1 khung dem, Explorer F11 khong con la game | 34.7 MB (đỉnh 34.8) | 0.14 % | 0 lần, lâu nhất 0 ms | menubar.render 236, observe_now 194, apply 192 | 2 phút |
| 2026-12-30 20:55 | Ghi log Caps Lock trong game | 73.1 MB (đỉnh 73.1) | 0.14 % | 0 lần, lâu nhất 0 ms | menubar.render 246, menubar.shadow 170, observe_now 167 | 2 phút |
| 2026-12-31 01:53 | Dock thu mo muot, bam anh xem truoc | 75.9 MB (đỉnh 75.9) | 0.27 % | 4 lần, lâu nhất 37 ms | menubar.render 371, observe_now 253, apply 249 | 3 phút |
| 2026-12-31 02:18 | Doi chung ban 02:06, Riot dang mo | 66.7 MB (đỉnh 76.7) | 0.39 % | 0 lần, lâu nhất 0 ms | menubar.render 400, menubar.shadow 262, rebuild 213 | 1 phút |
| 2026-12-31 02:24 | App cu di truoc, Lien Minh giu nut goc | 74.1 MB (đỉnh 74.2) | 0.46 % | 3 lần, lâu nhất 33 ms | menubar.render 399, menubar.shadow 261, rebuild 214 | 3 phút |
| 2026-12-31 13:52 | Het treo vi game, tra cua so ve cho, Alt+Tab hien ngay | 74.2 MB (đỉnh 93.6) | 0.45 % | 1 lần, lâu nhất 25 ms | menubar.render 284, menubar.shadow 197, observe_now 194 | 1 phút |
| 2026-12-31 14:13 | Tab vao lai game, cua so khong vo sau game | 29.0 MB (đỉnh 54.0) | 0.25 % | 1 lần, lâu nhất 140 ms | menubar.render 98, menubar.shadow 69, dock.rebuild 46 | 1 phút |
| 2026-12-31 15:25 | bang Alt+Tab trong tran | 30.8 MB (đỉnh 32.0) | 0.26 % | 0 lần, lâu nhất 0 ms | menubar.render 239, menubar.shadow 175, menubar.items 62 | 1 phút |
| 2026-12-31 15:37 | het treo khi liet ke cua so | 67.3 MB (đỉnh 67.5) | 0.29 % | 0 lần, lâu nhất 0 ms | menubar.render 250, menubar.shadow 171, observe_now 156 | 1 phút |
| 2026-12-31 19:41 | tro lai sau game 4s | 84.2 MB (đỉnh 84.2) | 0.37 % | 0 lần, lâu nhất 0 ms | menubar.render 247, menubar.shadow 180, observe_now 67 | 0 phút |
