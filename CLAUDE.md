# Azr-HA — hướng dẫn làm việc cho Claude

Fork riêng của Azr: app Rust cho Windows 11, phủ Dock, thanh menu, Dynamic Island, Launchpad, Alt+Tab, Stage Manager kiểu macOS.
Mục tiêu của fork: **đổi cách vận hành** (hành vi cửa sổ, phím, toàn màn hình). Màu sắc và hiệu ứng không phải trọng tâm, đừng sửa nếu không được yêu cầu.

**Không thay cách cũ:** hành vi mới luôn là **tuỳ chọn trong Cài đặt**, mặc định giữ đúng như Azr hiện tại. Chỉ lỗi thật (lệch vị trí, văng khỏi màn hình, không kéo được…) mới sửa thẳng. Dòng cài đặt mới dùng đúng kiểu dòng sẵn có trong `settings_win.rs`.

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

## Quy trình bắt buộc cho mọi thay đổi code

1. **Hiểu và chốt trước.** Mô tả hành vi người dùng muốn (trước/sau), chỉ ra file sẽ sửa. Việc lớn: viết spec vào `docs/superpowers/specs/`, chờ sếp duyệt.
2. **Viết test trước (TDD).** Test phải chạy đỏ trước khi viết code.
   - Tầng 1 — hành vi người dùng: tên test kể tình huống, vd `minimizing_chrome_sends_it_to_the_strip`, `alt_tab_to_discord_keeps_chrome_on_screen`. Viết ở `crates/core` (đưa luật ra hàm thuần nếu đang nằm trong `app`).
   - Tầng 2 — kỹ thuật bên dưới: biên, lỗi, dữ liệu lạ (cửa sổ đã đóng, danh sách rỗng, vượt giới hạn cột, toạ độ âm, nhiều màn hình).
   - Test đặt trong `#[cfg(test)] mod tests` cùng file, hoặc `crates/core/tests/<chủ_đề>.rs` cho kịch bản dài.
3. **Viết code tối thiểu cho test xanh.** **Tái sử dụng là ưu tiên số 1** (sếp yêu cầu): trước khi viết hàm mới, tìm hàm/luồng sẵn có làm được việc đó (vd `stage::bring_app`, `park::is_parked`, `minimize_route`) và gọi lại; chỉ viết mới khi thật sự không có. Không copy-paste; một hàm làm một việc; luật mới đặt cạnh luật cùng loại trong `core`, không tạo file mới nếu file sẵn có đúng chủ đề.
4. **Tự kiểm:** `cargo fmt --all -- --check` và `cargo test --locked --workspace` phải xanh (hook Stop tự chạy).
5. **Review.** Chạy review độc lập (skill `code-review` hoặc subagent) trên diff. Sửa lỗi review chỉ ra rồi review lại.
   - **3 vòng review vẫn chưa qua → dừng, đổi hướng tiếp cận**, báo sếp lý do và hướng mới. Không cố vá tiếp.
6. **Báo cáo:** người dùng thấy gì đổi → file nào đổi → test nào chứng minh → điều gì chưa kiểm được (vd chưa chạy thử trên máy thật).

## Cài lên máy sếp: chỉ qua cổng kiểm (hook chặn mọi cách khác)

Sếp yêu cầu: **không được tự nhìn code rồi bảo "mượt"**. Độ mượt và RAM phải đo trên máy thật.

1. `cargo test --locked --workspace` xanh.
2. Build: `.\build.ps1 -SkipTests` (đẩy output vào file log, chỉ đọc dòng `Portable package:`).
3. Cài **chỉ** bằng `powershell -File scripts\install-gate.ps1 -Zip <zip>`. Cổng tự: từ chối khi đang có game, sao lưu bản cũ, cài, rồi chạy `scripts\measure-smooth.ps1 -Populate` (thu nhỏ bay vào hàng phải, rê chuột hàng phải, mở/đóng island) và `scripts\measure-ram.ps1`. Có lần nào giao diện đứng > 24 ms, hoặc RAM > 50 MB (80 MB khi sếp bật "Ảnh động trong hàng phải", sếp duyệt 10/12/2026) / CPU > 0,3 % → **FAIL, tự trả bản cũ**. Hook `.claude/hooks/install-gate.mjs` chặn mọi lệnh chép vào `D:\DATA\Azr…` không đi qua cổng. Bản cài của sếp ở `D:\DATA\Azr-HA` (bộ cài Azr-HA), cổng cài vào đó.
4. FAIL thì đọc dòng `stall`/`span` trong log Azr (`crate::stall::Span` đo từng bước) để tìm đúng bước chậm, sửa gốc, chạy lại. Không nâng ngưỡng, không bỏ qua.
5. Cổng rê chuột thật ~2 phút: báo sếp "đừng chạm chuột" trước khi chạy.
6. **Sếp nói "không cần test" → cài bằng `install-gate.ps1 -Zip <zip> -SkipChecks`** (cài ngay, không đo, không từ chối khi đang có game; vẫn sao lưu bản cũ). Lời sếp lớn hơn luật này (sếp chốt 11/12/2026).

## Kiểm bằng máy thật, không bằng đọc code (sếp chốt 15/12/2026)

- Sau khi cài (được phép `-SkipChecks`, bỏ bước đo chuyển động của cổng), ghost **phải tự dùng máy** (computer-use: chụp màn hình, bấm, gõ phím) để làm lại đúng thao tác sếp báo lỗi và nhìn kết quả trên màn hình.
- Báo "đã sửa" chỉ khi đã thấy tận mắt trên máy. Phần không thao tác được (vd phải vào trận game) thì ghi rõ "chưa kiểm được trên máy", không suy từ code.

## Hiệu năng đi cùng tính năng, không tối ưu dồn cuối (sếp chốt 15/12/2026)

1. **Ngân sách trong spec:** mỗi spec ghi rõ giới hạn của tính năng: giao diện đứng ≤ 24 ms, RAM tăng tối đa bao nhiêu MB, lúc rảnh không tốn thêm CPU. Agent làm theo giới hạn đó ngay từ đầu.
2. **Mỗi bản cài đều đo (không đụng chuột):** sau khi cài, kể cả `-SkipChecks`, chạy `powershell -File scripts\perf-snapshot.ps1 -Label "<tên bản>"`. Script đo RAM/CPU 15 s và tổng hợp `stall`/`span` của phiên Azr hiện tại, rồi thêm một dòng vào `docs/hieu-nang-theo-ban.md`. Bản mới tệ hơn bản trước thì tìm gốc trước khi làm tiếp.
3. **Luật hiệu năng là test:** luật giữ máy nhẹ (tần suất hỏi, hoãn khi đang bay, dừng khi ẩn, giới hạn số phiên) phải là hàm thuần trong `core`, có test tên theo tình huống. Tối ưu làm hỏng tính năng thì test tính năng đỏ, thêm tính năng làm nặng máy thì test hiệu năng đỏ.
4. **Thiết kế rẻ từ gốc:** chờ sự kiện thay vì hỏi liên tục; việc nặng (chụp ảnh, liệt kê cửa sổ, DestroyWindow) không làm trên luồng giao diện; ẩn đi thì dừng hẳn; đã tạo thì dùng lại.
5. **Không sửa theo đoán:** có số đo hoặc phép thử trên máy trước, mỗi lần đổi một chỗ, đo trước và sau. Đổi hành vi thì so với bản sếp thấy đúng (vd bản 1.3 của Dock) trước khi sửa.

## Chống lỗi cũ quay lại

- Mỗi lỗi sếp báo → test tên theo tình huống (TDD) **và** một dòng trong `docs/kiem-tra-hoi-quy.md`.
- Trước khi báo xong: chạy lại toàn bộ danh sách tự động (test + cổng kiểm); mục kiểm tay nào chưa làm được thì ghi rõ "chưa kiểm".
- Đổi code dùng chung (Stage, focus, fullscreen, island) → đọc danh sách hồi quy trước khi sửa để biết đang chạm vào lỗi cũ nào.

Không báo "xong" khi chưa có bằng chứng test xanh. Nếu không chạy được test (thiếu công cụ), nói thẳng.

## Việc lớn: chạy nhiều agent, phiên chính làm đầu não

Việc lớn (nhiều phần độc lập, hoặc > ~5 file) thì phiên chính **không tự code hết**. Phiên chính điều phối:

0. **Quy trình ba tầng (sếp chốt 15/12/2026, hook `agent-model.mjs` chặn agent không ghi model):**
   - **Opus (phiên chính)** tự đọc source, khoanh vùng nguyên nhân từ codebase.
   - Chỗ nào khả nghi mà cần đào sâu (log, nhiều file, luồng dài) → spawn **agent Haiku** (`model: "haiku"`, chỉ đọc, không sửa) để điều tra và trả bằng chứng.
   - Opus tổng hợp, **viết spec** vào `docs/superpowers/specs/`, chốt phạm vi từng bài toán (file được sửa, test phải có, định nghĩa xong).
   - Giao từng bài cho **agent Sonnet** (`model: "sonnet"`) làm. Opus kiểm diff, chạy lại test, cho agent khác review rồi mới gộp.
1. **Chia việc theo file, không chồng nhau.** Mỗi agent chỉ được sửa danh sách file ghi trong đề bài của nó. File dùng chung (`crates/core/src/lib.rs`, `crates/app/src/main.rs`, `Cargo.toml`) chỉ phiên chính sửa, trước hoặc sau khi giao việc.
2. **Agent dùng Haiku để điều tra, Sonnet để code**, không dùng Opus vì tốn token. Chỉ phiên chính chạy model lớn.
3. **Mỗi agent chạy trong worktree riêng** (`isolation: "worktree"`), nên không giẫm lên nhau và không giẫm lên thư mục của sếp.
4. **Đề bài cho agent phải đủ để làm một mình:** mục tiêu theo hành vi người dùng, file được/không được sửa, test phải viết trước (tên test), lệnh kiểm tra, định nghĩa xong, những gì phải trả về (nhánh, diff tóm tắt, output test nguyên văn).
5. **Chống treo (bắt buộc):**
   - Agent không được hỏi người dùng, không chạy lệnh tương tác hay lệnh chờ vô hạn (dev server, `--watch`, lệnh đợi nhập).
   - Lệnh có thể > 2 phút (`cargo build`, `cargo test --workspace`) chạy nền hoặc có `timeout`; build lần đầu có thể lâu, nhưng phải có giới hạn.
   - Đề bài ghi rõ giới hạn: kẹt cùng một lỗi sau 3 lần thử thì **dừng và báo cáo**, không thử mãi.
   - Phiên chính theo dõi: agent không có tiến triển hoặc quá thời gian dự kiến thì dừng nó (TaskStop), chia nhỏ việc lại hoặc tự làm.
6. **Kiểm tra kết quả, không tin báo cáo:** phiên chính tự xem diff, tự chạy lại `cargo fmt --check` và `cargo test --locked --workspace` trên nhánh của agent, rồi giao cho **một agent review khác** (không phải agent đã viết code). Qua review mới gộp nhánh.
7. Gộp từng nhánh vào nhánh việc chính, chạy lại toàn bộ test sau mỗi lần gộp.

## Môi trường

- Rust cài ở `D:\data\rust` (`RUSTUP_HOME=D:\data\rust\rustup`, `CARGO_HOME=D:\data\rust\cargo`, bin: `D:\data\rust\cargo\bin`). Shell cũ chưa có PATH thì gọi thẳng `D:\data\rust\cargo\bin\cargo.exe`.
- Build cần **Visual Studio C++ Build Tools + Windows SDK** (linker `link.exe`). Chưa có thì chỉ chạy được `cargo fmt`; `cargo test`/`build` sẽ lỗi linker.
- Lệnh: `cargo test --locked --workspace` · `cargo fmt --all` · build release: `.\build.ps1`.
- Log app: thư mục config của Azr (`paths::log()`), dùng `azr_platform::log::line(tag, msg)` khi cần dấu vết.

## Git

- Mỗi việc một nhánh (`fix/...`, `feat/...`). Không commit, push, merge khi sếp chưa bảo.
- `.claude/skills/`, `floorplan/`, `CLAUDE.local.md` nằm trong `.git/info/exclude`, không commit.
