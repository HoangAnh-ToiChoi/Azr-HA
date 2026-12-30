# Azr-HA — hướng dẫn làm việc cho Claude

Fork riêng của Azr: app Rust cho Windows 11, phủ Dock, thanh menu, Dynamic Island, Launchpad, Alt+Tab, Stage Manager kiểu macOS.
Mục tiêu của fork: **đổi cách vận hành** (hành vi cửa sổ, phím, toàn màn hình). Màu sắc và hiệu ứng không phải trọng tâm, đừng sửa nếu không được yêu cầu.

**Bật sẵn cái hay (sếp chốt 30/12/2026):** người dùng không có thời gian đi tìm công tắc. Hành vi mới vẫn có **dòng tắt trong Cài đặt**, nhưng:
- Người mới (`Settings::first_launch`): bật sẵn mọi thứ tiện và an toàn.
- Tính năng con đi theo tính năng mẹ: bật Stage là có luôn "Mỗi màn hình một sân khấu riêng", không bắt bật lần hai.
- Người đang dùng rồi cập nhật: lựa chọn đã lưu giữ nguyên. Khoá chưa có trong file (`Settings::default`) chỉ bật sẵn khi không làm đổi giao diện họ đang quen.
- Vẫn tắt sẵn, phải hỏi: gửi dữ liệu ra mạng (`lyrics_online`), chia sẻ file (`notch_send`), thứ thuần gu thẩm mỹ.
- Không hàng trưng: mục nào bấm không có tác dụng thì làm cho chạy hoặc ẩn đi.

Lỗi thật (lệch vị trí, văng khỏi màn hình, không kéo được…) sửa thẳng. Dòng cài đặt mới dùng đúng kiểu dòng sẵn có trong `settings_win.rs`.

Người dùng (gọi là "sếp") biết React/Express, không viết Rust. Báo cáo theo thứ tự: người dùng thấy gì trước, kỹ thuật sau.

## Bản đồ code — sửa ở đâu

| Crate | Vai trò | Quy tắc |
|---|---|---|
| `crates/core` | Logic thuần: bố cục, luật Stage, tìm kiếm, cài đặt, i18n. **Không gọi Windows API.** | Mọi luật/quyết định mới đặt ở đây để test được bằng `cargo test`. |
| `crates/platform` | Gọi Windows: cửa sổ, taskbar, registry, âm thanh, app. | Hàm nhỏ, mỏng, không chứa luật nghiệp vụ. Tái dùng hàm có sẵn trong `wins/`, `shell/` trước khi viết mới. |
| `crates/app` | Giao diện + điều phối: nhận sự kiện, gọi `core` để quyết định, gọi `platform` để làm. | Không nhét luật vào đây. File đã quá to (`settings_win.rs`, `spotlight.rs`, `controlcenter.rs`, `dock/mod.rs`, `menubar.rs`, `stage.rs` > 1.700 dòng): thêm code mới vào module mới, không phình file cũ. |
| `crates/ui` | Vẽ GPU, hiệu ứng kính. | Chỉ sửa khi việc yêu cầu đúng phần vẽ. |
| `crates/guard` | Tiến trình canh trả lại taskbar. | Không sửa nếu không được yêu cầu. |

Luồng chuẩn của một tính năng: sự kiện Windows → `app` → hỏi `core` (hàm thuần, trả về quyết định) → `app` gọi `platform` thực hiện.
Ví dụ có sẵn để bắt chước: `core::stage::Stage::focus()` trả về `Change { park, show }`, `app/src/stage.rs` thực thi bằng `platform::wins::park`.

Bản đồ trực quan: `floorplan/index.html` (chạy `node floorplan/serve.mjs`). Dùng nó để định vị trước khi grep cả repo.

## File KHÔNG được sửa (hook chặn)

- `LICENSE.md`, `legal/**`, `SECURITY.md` — giấy phép PolyForm Noncommercial của tác giả gốc.
- `assets/**`, `docs/assets/**` — ảnh, font, icon.
- `site/**`, `packaging/**`, `.github/**`, `build.ps1` — trang ủng hộ, đóng gói, CI của bản gốc.
- `Cargo.lock` — chỉ để `cargo` tự cập nhật, không sửa tay.
- `.claude/skills/**`, `floorplan/**` (trừ `floorplan/architecture.json`, `floorplan/descriptions/**`, `floorplan/recent-work.json`), `target/**`.
Cần sửa file trong danh sách → dừng lại, hỏi sếp.

**Không chép code từ Seelen UI** (PolyForm Strict). Chỉ học hành vi, tự viết.

## Quy trình: hiểu vấn đề → test → build → cài luôn

Áp dụng cho mọi thay đổi code. Sếp nói "sửa luôn", "cài luôn" thì chạy một mạch tới bước 7, không dừng hỏi giữa chừng. Sếp chỉ hỏi "tại sao", "xem log" thì dừng ở bước 1 và báo nguyên nhân.

### 1. Hiểu vấn đề (chưa sửa gì)

- Nói lại lỗi theo mắt sếp: bấm gì, thấy gì, đáng lẽ phải thấy gì.
- Tìm **trạng thái sai thật** trên máy trước khi đổ cho ai: log Azr (`%APPDATA%\Azr\Azr.log`, `Azr.log.1`), danh sách tiến trình, kích thước cửa sổ và màn hình, ảnh sếp gửi. Lỗi lúc có lúc không thì viết script ghi trạng thái trong lúc sếp làm lại.
- Phân biệt "đã đo thấy" với "đang đoán". **Không sửa theo đoán.** Muốn nói "code không làm việc X" thì phải tìm đủ các API làm được việc đó (vd cửa sổ bị dời: cả `SetWindowPos`, `MoveWindow`, `SetWindowPlacement`).
- Nghi Azr gây lỗi thì có lần đối chứng: cùng thao tác khi tắt Azr, hoặc so với bản sếp thấy đúng. Đoán sai thì nói thẳng là sai rồi tìm tiếp.
- Đổi code dùng chung (Stage, focus, fullscreen, island) → đọc `docs/kiem-tra-hoi-quy.md` trước để biết đang chạm lỗi cũ nào.
- Chốt hành vi trước/sau và file sẽ sửa. Việc lớn: viết spec vào `docs/superpowers/specs/`, chờ sếp duyệt.

### 2. Viết test trước (phải đỏ)

- Tầng 1, hành vi người dùng: tên test kể tình huống, vd `minimizing_chrome_sends_it_to_the_strip`. Viết ở `crates/core`; luật đang nằm trong `app` thì đưa ra hàm thuần.
- Tầng 2, kỹ thuật: biên, lỗi, dữ liệu lạ (cửa sổ đã đóng, danh sách rỗng, toạ độ âm, nhiều màn hình).
- Đặt trong `#[cfg(test)] mod tests` cùng file, kịch bản dài thì `crates/core/tests/<chủ_đề>.rs`.
- Mỗi lỗi sếp báo → một test **và** một dòng trong `docs/kiem-tra-hoi-quy.md`.

### 3. Viết code tối thiểu cho test xanh

- **Tái sử dụng là ưu tiên số 1:** tìm hàm/luồng sẵn có (vd `stage::bring_app`, `park::is_parked`, `minimize_route`) rồi gọi lại, không có mới viết. Không copy-paste, một hàm một việc, luật mới đặt cạnh luật cùng loại trong `core`.
- Mỗi lần đổi một chỗ, để biết chỗ nào có tác dụng.

### 4. Tự kiểm và review

- `cargo fmt --all -- --check` và `cargo test --locked --workspace` phải xanh (hook Stop tự chạy).
- Review độc lập trên diff (skill `code-review` hoặc agent Sonnet), sửa rồi review lại. **3 vòng chưa qua → dừng, đổi hướng**, báo sếp lý do. Phần nào chưa được review thì ghi rõ, và phải review trước khi merge vào `main`.

### 5. Build

`.\build.ps1 -SkipTests`, đẩy output vào file log, chỉ đọc dòng `Portable package:` để lấy file zip.

### 6. Cài (chỉ qua cổng, hook chặn mọi cách khác)

- Lệnh: `powershell -File scripts\install-gate.ps1 -Zip <zip>`. Cổng từ chối khi đang có game, sao lưu bản cũ, cài vào `D:\DATA\Azr-HA`, rồi đo.
- FAIL và **tự trả bản cũ** khi: giao diện đứng > 24 ms, RAM > 50 MB (80 MB khi bật "Ảnh động trong hàng phải"), hoặc CPU > 0,3 %. Đọc `stall`/`span` trong log để tìm bước chậm, sửa gốc, chạy lại. Không nâng ngưỡng.
- Cổng rê chuột thật ~2 phút: báo sếp "đừng chạm chuột" trước khi chạy.
- Thêm `-SkipChecks` **chỉ khi sếp nói** "không cần test" hoặc "cài -SkipChecks" (cài ngay, không đo, vẫn sao lưu). Lời sếp lớn hơn luật đo.
- Trong lúc cài, nhắc sếp **đừng bấm Dock**: bấm đúng lúc đó từng để lại tiến trình Steam bị treo.

### 7. Kiểm sau khi cài

1. Xem `azr.exe` có đang chạy không. Không thì mở bằng `Start-Process explorer.exe 'D:\DATA\Azr-HA\azr.exe'`.
2. Đo, kể cả khi `-SkipChecks`: `powershell -File scripts\perf-snapshot.ps1 -Label "<tên bản>"` (không đụng chuột, thêm một dòng vào `docs/hieu-nang-theo-ban.md`). Tệ hơn bản trước thì tìm gốc trước khi làm tiếp.
3. Ghost **tự dùng máy** (computer-use) làm lại đúng thao tác sếp báo lỗi và nhìn kết quả. Sếp nói "tui tự test", hoặc ghost không thao tác được (trong game, không có quyền) thì đưa sếp 2-3 bước thử cụ thể.
4. Sếp thử xong thì đọc log và tiến trình để xác nhận, không chỉ dựa vào lời "ổn".

### 8. Báo cáo

Người dùng thấy gì đổi → file nào đổi → test nào chứng minh → điều gì chưa kiểm. Chỉ nói "đã sửa" khi ghost hoặc sếp đã thấy đúng trên máy; chưa thì ghi "chưa kiểm được trên máy". Không chạy được test thì nói thẳng. Xong thì hỏi sếp có commit không, không tự commit.

## Luật hiệu năng

Làm cùng lúc với tính năng, không tối ưu dồn cuối.

- **Ngân sách trong spec:** giao diện đứng ≤ 24 ms, RAM tăng tối đa bao nhiêu MB, lúc rảnh không tốn thêm CPU.
- **Luật nhẹ máy là test:** tần suất hỏi, hoãn khi đang bay, dừng khi ẩn, giới hạn số phiên đều là hàm thuần trong `core`, có test tên theo tình huống.
- **Rẻ từ gốc:** chờ sự kiện thay vì hỏi liên tục; việc nặng (chụp ảnh, liệt kê cửa sổ, DestroyWindow) không làm trên luồng giao diện; ẩn thì dừng hẳn; đã tạo thì dùng lại.

## Việc lớn: nhiều agent, phiên chính làm đầu não

Dùng khi có nhiều phần độc lập hoặc > ~5 file. Việc nhỏ, hoặc token còn ít, thì phiên chính tự làm và đọc khoanh vùng.

1. **Ba tầng** (hook `agent-model.mjs` chặn agent không ghi model): phiên chính (Opus) đọc source, khoanh vùng, viết spec, chốt phạm vi → **Haiku** chỉ đọc, đào log và luồng dài, trả bằng chứng → **Sonnet** viết code. Agent không dùng Opus.
2. **Chia theo file, không chồng nhau.** Mỗi agent một worktree riêng (`isolation: "worktree"`), chỉ sửa file ghi trong đề bài. File dùng chung (`crates/core/src/lib.rs`, `crates/app/src/main.rs`, `Cargo.toml`) chỉ phiên chính sửa.
3. **Đề bài đủ để làm một mình:** mục tiêu theo hành vi người dùng, file được/không được sửa, tên test viết trước, ngân sách hiệu năng, lệnh kiểm tra, định nghĩa xong, thứ phải trả về (nhánh, tóm tắt diff, output test nguyên văn).
4. **Chống treo:** agent không hỏi người dùng, không chạy lệnh tương tác hay chờ vô hạn (dev server, `--watch`). Lệnh > 2 phút chạy nền hoặc có `timeout`. Kẹt cùng một lỗi sau 3 lần thì dừng và báo. Agent không tiến triển thì phiên chính dừng nó (TaskStop), chia nhỏ lại hoặc tự làm.
5. **Không tin báo cáo:** phiên chính tự xem diff, tự chạy lại fmt và test trên nhánh đó, rồi giao một agent **khác** review. Qua mới gộp từng nhánh, chạy lại toàn bộ test sau mỗi lần gộp.

## Môi trường

- Rust cài ở `D:\data\rust` (`RUSTUP_HOME=D:\data\rust\rustup`, `CARGO_HOME=D:\data\rust\cargo`, bin: `D:\data\rust\cargo\bin`). Shell cũ chưa có PATH thì gọi thẳng `D:\data\rust\cargo\bin\cargo.exe`.
- Build cần **Visual Studio C++ Build Tools + Windows SDK** (linker `link.exe`). Chưa có thì chỉ chạy được `cargo fmt`; `cargo test`/`build` sẽ lỗi linker.
- Cần thêm dấu vết trong log thì dùng `azr_platform::log::line(tag, msg)`.

## Git

- Mỗi việc một nhánh (`fix/...`, `feat/...`). Không commit, push, merge khi sếp chưa bảo; sếp bảo việc nào thì chỉ làm việc đó ("push" không có nghĩa là merge vào `main`).
- `.claude/skills/`, `floorplan/`, `CLAUDE.local.md` nằm trong `.git/info/exclude`, không commit.
