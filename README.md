# FerruME

Cargo workspace của FerruME: JVM/classlib CLDC 1.1, lifecycle MIDlet, LCDUI
Canvas, màn hình cấp cao và phát MIDI/WAV nền. Hiển thị desktop dùng `winit` + `wgpu`;
MIDP APIs còn lại tiếp tục được bổ sung.

## Các crate

| Crate | Vai trò | Phụ thuộc nội bộ (một chiều) |
|---|---|---|
| `ferrume-core` | nền tảng dùng chung | — |
| `ferrume-jvm` | khung JVM | `audio`, `core` |
| `ferrume-midp` | lifecycle MIDlet, LCDUI, Game API, RMS, GCF và audio | `audio`, `jvm`, `core`, `gfx` |
| `ferrume-gfx` | khung đồ hoạ | `core` |
| `ferrume-audio` | MIDI/WAV mixer nền + đầu ra âm thanh | `core` |
| `ferrume-ui` | khung UI | `core`, `jvm`, `midp`, `gfx`, `audio` |
| `ferrume-cli` | CLI (binary) | tất cả crate trên |

Không có phụ thuộc vòng. `ferrume-jvm` không kéo `ferrume-ui`.

## Chạy MIDlet giao diện cấp cao

Mẫu [ScreensDemo.java](samples/screens/ScreensDemo.java) dùng `CommandListener`
để chuyển giữa Form, List, TextBox và Alert. Cần JDK có `javac --release 8`.

```sh
CARGO_BUILD_JOBS=2 cargo run -p ferrume-midp --example build_canvas_sample -- --screens
CARGO_BUILD_JOBS=2 cargo run -p ferrume-cli -- run target/screens-sample/ScreensDemo.jar --window
CARGO_BUILD_JOBS=2 cargo test -p ferrume-midp --test screens_acceptance
```

1. Nhập tên vào TextField. Dùng ↑/↓ để chuyển dòng, ←/→ để đổi màu
   trong ChoiceGroup, chỉnh Gauge hoặc đổi ngày trong DateField.
2. Nhấn F1 (Next). Dùng ↑/↓ và Enter hoặc nhấn chuột để chọn lời chào.
3. Sửa nội dung trong TextBox. Backspace xóa ký tự cuối. Nhấn F1 (Save)
   để mở Alert hoặc F2 (Back) để quay lại List.
4. Nhấn Enter hoặc chạm vào Alert để quay lại Form. Mẫu dùng `Alert.FOREVER`.
   Với thời hạn dương, Alert dùng đồng hồ ảo của VM.

Giao diện hiển thị hai lệnh ưu tiên cao nhất. Trình nhập sửa ở cuối chuỗi.
DateField dùng UTC. Test biên dịch JAR thật, gửi sự kiện và kiểm tra framebuffer
cùng trạng thái đối tượng Java mà không cần cửa sổ.

## Chạy Canvas mẫu

Cần JDK có `javac` để tạo JAR mẫu; FerruME chạy JAR bằng VM Rust của mình.

```sh
cargo run -p ferrume-midp --example build_canvas_sample
cargo run -p ferrume-cli -- run target/canvas-sample/CanvasDemo.jar --window
```

Phím mũi tên hoặc `2/4/6/8` di chuyển điểm vàng; chuột/chạm cũng di chuyển
được. Phím `*` chỉ vẽ lại ô màu dưới cùng, kiểm tra pixel ngoài clip giữ nguyên.
Xem [hướng dẫn mẫu](samples/canvas/README.md) để chạy headless và kiểm chứng GPU.

## Quản lý nhiều MIDlet

Sau khi build mẫu Canvas, chạy `cargo run -p ferrume-cli -- manager`. Manager
chạy các MIDlet ở chế độ headless. Nhập mỗi lệnh trên một dòng, dùng dấu nháy
cho đường dẫn chứa khoảng trắng.

```text
create target/canvas-sample/CanvasDemo.jar
start 1
clone 1
start 2
metrics 2
logs 2
pause 1
list
resume 1
stop 2
export 1 demo.json
import demo.json
command 3
quit
```

`clone` sao chép cấu hình vào một máy mới đang dừng. `export` lưu cấu hình JSON
có phiên bản. `command` in lệnh chạy độc lập dùng được trong shell POSIX. Mỗi máy
có VM, heap và luồng hệ điều hành riêng. `quit` hoặc EOF dừng tất cả máy.

`metrics ID` hiển thị CPU, heap, GC, FPS và số khung hình của từng máy.
`logs ID` đọc các dòng console gần nhất, kể cả sau khi máy dừng.
Thêm `--rms-dir DIR` vào `create` để giữ dữ liệu qua các lần khởi động.
`clone` tạo thư mục trống `DIR/clone-N` cho bản sao. `import` dùng lại đường
dẫn đã xuất, nên cần dừng máy đang giữ khoá trước khi chạy cấu hình đó.

## GameCanvas và lưu game bằng RMS

```sh
cargo run -p ferrume-midp --example build_canvas_sample -- target/game-sample game
cargo run -p ferrume-cli -- run target/game-sample/GameDemo.jar --window --rms-dir target/game-rms
```

Trong [GameDemo](samples/game/GameDemo.java), dùng phím mũi tên hoặc `2/4/6/8`
đưa ô vàng qua các lối trống giữa những cột chướng ngại tới ô xanh lá.
Nhấn `5` để chơi lại. Mỗi bước hợp lệ lưu ngay vị trí. Đóng cửa sổ rồi
chạy lại lệnh thứ hai để tiếp tục. Thư mục mẫu nằm trong `target` nên
`cargo clean` sẽ xoá bản lưu này.

Mỗi instance dùng một thư mục riêng. Khi nhúng vào ứng dụng Rust, gọi
`manager.set_rms_directory(path)?` trước `manager.start(&mut vm)?`.
Nếu không cấu hình thư mục, RMS chỉ lưu trong bộ nhớ trong phiên chạy.
FerruME khoá thư mục cho một instance, giới hạn mỗi store ở 16 MiB tính
cả metadata, đồng bộ tệp tạm rồi đổi tên nguyên tử trong cùng thư mục.
Trên Unix, FerruME còn đồng bộ thư mục sau khi đổi tên hoặc xoá tệp.
RMS hỗ trợ `RecordFilter`, `RecordComparator` và `RecordEnumeration`.
Chưa hỗ trợ chia sẻ store giữa các suite hay `RecordListener`.

## MIDP audio

`ferrume-audio::AudioMixer` owns bounded command queue, MIDI/WAV decode and mixing.
The host attaches `AudioMixer::handle()` to `Vm`, then calls
`ferrume_midp::register_audio_natives()`. MIDlets use `Manager.createPlayer(InputStream, type)`
and `Player.start()`, `stop()` or `close()`. Playback natives only enqueue commands;
full queues drop newest command. WAV supports PCM 8/16/24/32-bit and IEEE float32.
MIDI uses built-in lightweight synthesizer. `Manager.createPlayer` reads up to 16 MiB
from its input stream before playback starts.

## Unsafe

Cấm `unsafe` toàn workspace (`unsafe_code = "deny"`). Chỉ tầng heap/FFI
(module `heap`/`ffi`) được phép `allow(unsafe_code)` có chủ đích; mọi chỗ
khác vẫn cấm. CI chạy `scripts/check-unsafe.sh`.

## CI

`.github/workflows/ci.yml` chạy `cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
`cargo build --workspace`, kiểm tra không phụ thuộc vòng, kiểm tra không
`unsafe` ngoài tầng heap/FFI.

## Kiểm tra cục bộ

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```
