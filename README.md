# FerruME

Cargo workspace của FerruME: JVM/classlib CLDC 1.1, lifecycle MIDlet, LCDUI
Canvas cơ bản và phát MIDI/WAV nền. Hiển thị desktop dùng `winit` + `wgpu`;
MIDP APIs còn lại tiếp tục được bổ sung.

## Các crate

| Crate | Vai trò | Phụ thuộc nội bộ (một chiều) |
|---|---|---|
| `ferrume-core` | nền tảng dùng chung | — |
| `ferrume-jvm` | khung JVM | `audio`, `core` |
| `ferrume-midp` | lifecycle MIDlet, LCDUI Canvas và audio | `audio`, `jvm`, `core`, `gfx` |
| `ferrume-gfx` | khung đồ hoạ | `core` |
| `ferrume-audio` | MIDI/WAV mixer nền + đầu ra âm thanh | `core` |
| `ferrume-ui` | khung UI | `core`, `jvm`, `midp`, `gfx`, `audio` |
| `ferrume-cli` | CLI (binary) | tất cả crate trên |

Không có phụ thuộc vòng. `ferrume-jvm` không kéo `ferrume-ui`.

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
