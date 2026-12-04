# FerruME

Cargo workspace của FerruME: JVM/classlib CLDC 1.1, lifecycle MIDlet và LCDUI
Canvas cơ bản. Hiển thị desktop dùng `winit` + `wgpu`; âm thanh và các API
MIDP còn lại tiếp tục được bổ sung.

## Các crate

| Crate | Vai trò | Phụ thuộc nội bộ (một chiều) |
|---|---|---|
| `ferrume-core` | nền tảng dùng chung | — |
| `ferrume-jvm` | khung JVM | `core` |
| `ferrume-midp` | lifecycle MIDlet, LCDUI Canvas | `jvm`, `core`, `gfx` |
| `ferrume-gfx` | khung đồ hoạ | `core` |
| `ferrume-audio` | khung âm thanh | `core` |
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
