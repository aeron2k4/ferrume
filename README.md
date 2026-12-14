# FerruME

Cargo workspace của FerruME: JVM/classlib CLDC 1.1, lifecycle MIDlet, LCDUI
Canvas cơ bản và phát MIDI/WAV nền. Hiển thị desktop dùng `winit` + `wgpu`;
MIDP APIs còn lại tiếp tục được bổ sung.

## Các crate

| Crate | Vai trò | Phụ thuộc nội bộ (một chiều) |
|---|---|---|
| `ferrume-core` | nền tảng dùng chung | — |
| `ferrume-jvm` | khung JVM | `audio`, `core` |
| `ferrume-midp` | lifecycle MIDlet, LCDUI, Game API, RMS và audio | `audio`, `jvm`, `core`, `gfx` |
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
