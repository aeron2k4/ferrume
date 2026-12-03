# FerruME v0.1 — Quyết định mở issue #2

Ngày chốt: 2026-12-04.

Tài liệu này chốt 3 quyết định trước khi code JVM/LCDUI/UI. Không đổi sau khi
issue #2 review trừ khi mở quyết định lại. Không kèm code thực thi trong tài
liệu này; việc triển khai thuộc các issue P1/P5.

## 1. UI library: `winit` + `wgpu`

### Quyết định

Dùng `winit` cho window/event loop và `wgpu` cho rendering GPU. `ferrume-ui` sẽ
ở trên `ferrume-gfx`, `ferrume-audio`, `ferrume-midp`, `ferrume-jvm`, nhưng không
kéo vòng phụ thuộc; `ferrume-jvm` không phụ thuộc `ferrume-ui`.

### Lý do ngắn gọn

- `winit` trưởng thành, hỗ trợ nhiều nền tảng desktop/mobile/web, không khóa vào
  một renderer.
- `wgpu` cho kiểm soát GPU tường minh qua WebGPU-style API, không khóa vào một
  backend GPU cụ thể.
- Cộng đồng và tài liệu đủ lớn cho crate `ferrume-ui`, `ferrume-gfx`, shader,
  texture atlas, input và render loop sau này.
- Không phải app shell đóng; phù hợp kiến trúc FerruME tự host UI cho MIDP game.

### Rủi ro

- `wgpu` API còn đổi; cần giữ adapter mỏng trong `ferrume-gfx`, không leak type
  `wgpu` ra API công khai.
- Phải tự quản render loop, resize, DPI, font/texture atlas, input mapping.
- Cần test headless/snapshot để tránh regression UI vì `winit` phụ thuộc OS.
- GPU backend khác nhau (Vulkan/Metal/DX12/GL/WebGPU) cần chạy CI matrix sớm.

### Phương án đã loại

- **GPUI**: hấp dẫn về retained UI, nhưng còn non trẻ hơn cho nhu cầu này; API/
  hệ sinh thái chưa ổn định bằng `winit` + `wgpu`; tạm gác.
- **egui/eframe**: nhanh để làm tool/debug UI, nhưng app shell và rendering ít
  kiểm soát hơn; không chọn làm nền kiến trúc chính.
- **Slint/Qt**: có UI toolkit trưởng thành nhưng kéo kiến trúc ngoài Rust hoặc
  rendering model khác; không cần cho MIDP emulation.
- **webview**: không đủ kiểm soát rendering GPU, input và sandbox cho game
  emulation.
- **Dùng một crate windowing cũ/riêng**: rủi ro bảo trì cao; không chọn.

## 2. Classlib: viết mới bằng Rust theo CLDC 1.1 / MIDP 2.0

### Quyết định

Viết classlib sạch bằng Rust cho FerruME. Chuẩn đích là **CLDC 1.1** và
**MIDP 2.0**. Dùng đặc tả CLDC 1.1 / MIDP 2.0 làm nguồn sự thật cho API, ngữ
nghĩa và giới hạn. Chỉ tham khảo hành vi implementation mã nguồn mở, đặc biệt
**phoneME** và **MicroEmulator**, để đối chiếu case khó và test. **Không copy
code Java sang Rust.**

### Lý do ngắn gọn

- Giữ sạch license/IP và kiến trúc Rust; không phụ thuộc runtime Java hay JNI.
- Kiểm soát tích hợp với `ferrume-jvm`, `ferrume-midp`, sandbox và memory model.
- CLDC 1.1 + MIDP 2.0 là mục tiêu tương thích phù hợp cho Nokia-era `.jar`.
- Đặc tả là nền ổn định; phoneME/MicroEmulator chỉ là reference hành vi, không
  thay thế đặc tả.
- Có thể viết test conformance riêng cho FerruME và so sánh với reference khi
  đặc tả mơ hồ.

### Rủi ro

- MIDP 2.0 có nhiều case biên và hành vi implementation-defined; cần test suite.
- Một số game J2ME hiện thực dùng ngoài đặc tả hoặc Nokia extension; benchmark
  sẽ lộ rủi ro.
- Đọc reference không thay thế kiểm thử runtime trên FerruME.
- Classlib viết mới cần thời gian hơn reuse; đổi lại không kéo license code Java.

### Phương án đã loại

- **Copy/port trực tiếp code Java từ phoneME hoặc MicroEmulator**: loại vì
  license/IP, lệch kiến trúc Rust, khó kiểm soát, và mục tiêu không phải copy
  code Java sang.
- **Dùng phoneME classlib qua FFI/JNI/service**: loại vì phụ thuộc Java runtime
  và phá kiến trúc `ferrume-jvm`/classlib Rust.
- **Dùng MicroEmulator classlib như dependency**: loại vì cùng vấn đề license và
  runtime; chỉ dùng tham khảo hành vi.
- **Chỉ implement MIDP 2.0 không CLDC 1.1**: loại vì CLDC là nền runtime;
  thiếu CLDC 1.1 sẽ vỡ classlib nền.
- **Chỉ chuẩn CLDC 1.0 / MIDP 1.0**: loại vì mục tiêu game Nokia-era `.jar`
  cần tương thích MIDP 2.0.
- **Copy đặc tả không test**: loại vì không đủ bằng chứng tương thích.

## 3. Game benchmark: 4 game `.jar`, ưu tiên Nokia-era

### Quyết định

Bộ chuẩn tương thích là **4 game**, ưu tiên game Nokia-era chạy được bằng file
`.jar`. Chọn bản có `.jar` test được; nếu không tìm được bản gốc/tên chính xác
có `.jar` hợp lệ, thay bằng game tương đương và ghi rõ lý do thay thế.

### Kiểm tra nhanh `.jar`

Mỗi `.jar` được tải về thư mục tạm (không commit binary test), kiểm tra:

- `unzip -t <file.jar>`: không lỗi compressed data.
- `unzip -p <file.jar> META-INF/MANIFEST.MF`: có `MIDlet-1`.
- Manifest khai `MicroEdition-Configuration: CLDC-1.*`.
- Manifest khai `MicroEdition-Profile: MIDP-*`.
- Có MIDlet class trong JAR.

Đây là kiểm tra nhanh cấu trúc `.jar` test được, **chưa** smoke test runtime bằng
FerruME vì P1/P5 chưa triển khai. Smoke test runtime sẽ là gate sau khi có VM.

### Tiêu chí chọn

- Là game Nokia-era hoặc clone tương đương chạy trên J2ME/CLDC.
- Có `.jar` test được hoặc game tương đương có `.jar` test được.
- Nguồn rõ ràng: URL repo + đường dẫn file `.jar`.
- Không cần extension ngoài CLDC/MIDP để kiểm tra cơ bản.
- Có coverage core API: `Canvas`/`Graphics`, input, timer/animation, RMS nếu có,
  `Font`, `Image`, `RecordStore`, networking optional không bắt buộc.
- Không copy game/code vào repo ở issue này; chỉ dùng làm benchmark test.

### Bộ 4 game

| # | Game | Nguồn | `.jar` test được | Ghi chú |
|---|---|---|---|---|
| 1 | **Snake** thay **Snake II** | `https://github.com/Jan-Mleczko/J2ME-apps` | `https://github.com/Jan-Mleczko/J2ME-apps/raw/HEAD/Snake/bin/Snake.jar` — `Snake/bin/Snake.jar`; `MIDlet-1: Snake, , SnakeMIDlet`; CLDC-1.0 + MIDP-1.0 | **Thay thế Snake II.** Kiểm tra nhanh không tìm thấy bản Snake II J2ME `.jar` hợp lệ; Snake là game kiểu snake tương đương. |
| 2 | **Murmel V1** thay **Bounce** | `https://github.com/gkvoelkl/j2me-games` | `https://github.com/gkvoelkl/j2me-games/raw/HEAD/Games/7/MurmelV1/dist/MurmelV1.jar` — `Games/7/MurmelV1/dist/MurmelV1.jar`; `MIDlet-1: MurmelV1,,MurmelV1`; CLDC-1.1 + MIDP-2.1 | **Thay thế Bounce.** Kiểm tra nhanh không tìm thấy bản Bounce `.jar` test được; Murmel V1 là physics platformer bóng tròn tương đương. |
| 3 | **SpaceWar** thay **Space Impact** | `https://github.com/gkvoelkl/j2me-games` | `https://github.com/gkvoelkl/j2me-games/raw/HEAD/Games/6/_SpaceWar/MobileApplication/dist/MobileApplication.jar` — `Games/6/_SpaceWar/MobileApplication/dist/MobileApplication.jar`; `MIDlet-1: SpaceWar,,SpaceWar`; CLDC-1.1 + MIDP-2.0 | **Thay thế Space Impact.** Kiểm tra nhanh không tìm thấy bản Space Impact J2ME `.jar` test được; SpaceWar là shooter không gian tương đương. |
| 4 | **Tetris (Nokia E63)** | `https://github.com/wisockijunior/LearnUnreal_56_1` | `https://github.com/wisockijunior/LearnUnreal_56_1/raw/HEAD/Games_JavaME_NokiaE63/dist/Tetris.jar` — `Games_JavaME_NokiaE63/dist/Tetris.jar`; `MIDlet-1: Tetris, , tetris.TetrisMIDlet`; CLDC-1.1 + MIDP-2.0 | Tetris Nokia-era; `.jar` test được. |

### Game thay thế

- **Snake II → Snake**: không tìm thấy file `.jar` Snake II J2ME hợp lệ trong
  kiểm tra nhanh; thay bằng Snake J2ME có `.jar` hợp lệ, cùng core loop
  grid/input/timer.
- **Bounce → Murmel V1**: không tìm thấy file `.jar` Bounce test được trong
  kiểm tra nhanh; thay bằng physics platformer J2ME có `.jar` hợp lệ. Chú ý
  `MurmelV1` manifest khai MIDP-2.1; classlib target vẫn là MIDP 2.0, smoke test
  sẽ quyết định cần shim nhỏ hay không.
- **Space Impact → SpaceWar**: không tìm thấy file `.jar` Space Impact J2ME hợp
  lệ trong kiểm tra nhanh; thay bằng space shooter J2ME CLDC-1.1 + MIDP-2.0 có
  `.jar` hợp lệ.

### Rủi ro

- Không tìm được `.jar` gốc tuyệt đối trên mạng không chứng minh không tồn tại;
  replacement phải được review trước khi chốt benchmark cuối.
- `.jar` hợp lệ cấu trúc không đảm bảo chạy được trên FerruME; cần runtime smoke.
- Game dùng Nokia extension, media, networking hoặc MIDP-2.1 sẽ lộ thiếu hụt
  classlib; benchmark không đòi hỏi tương thích 100% mọi extension.
- `Snake` kiểm tra được CLDC-1.0 + MIDP-1.0, thấp hơn target CLDC-1.1 + MIDP-2.0;
  cần backward-compatible behavior.
- `MurmelV1` khai MIDP-2.1 nhưng thường dùng API MIDP-2.0; cần xác nhận runtime.

### Phương án đã loại

- **Giữ Snake II không có `.jar` test được**: loại vì không kiểm chứng được.
- **Giữ Bounce không có `.jar` test được**: loại vì không kiểm chứng được; có
  source decompile không đồng nghĩa có `.jar` hợp lệ đã verify.
- **Giữ Space Impact không có `.jar` test được**: loại vì không kiểm chứng
  được.
- **Chọn game Android/web không phải J2ME `.jar`**: loại vì sai mục tiêu
  CLDC/MIDP benchmark.
- **Chọn >4 game**: loại vì issue yêu cầu bộ 3-5 game nhưng user chốt 4 game.
- **Chọn <4 game**: loại vì coverage yếu hơn.
- **Commit binary `.jar` benchmark vào repo ở issue này**: loại vì issue chỉ
  docs; test binary có thể lấy từ nguồn đã ghi.

## Kết luận

1. UI library: **winit + wgpu**.
2. Classlib: **viết mới bằng Rust**, chuẩn **CLDC 1.1 / MIDP 2.0**, tham khảo
   **phoneME / MicroEmulator**, **không copy code Java sang**.
3. Benchmark: **Snake, Murmel V1, SpaceWar, Tetris (Nokia E63)**; 3 game thay
   thế vì không tìm được `.jar` test được cho Snake II/Bounce/Space Impact;
   **Tetris** không thay thế.
