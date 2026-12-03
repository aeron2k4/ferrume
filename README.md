# FerruME

Khung Cargo workspace (issue #1). Chưa có code JVM, LCDUI, UI hoàn chỉnh;
mỗi crate chỉ khung + API tối thiểu.

## Các crate

| Crate | Vai trò | Phụ thuộc nội bộ (một chiều) |
|---|---|---|
| `ferrume-core` | nền tảng dùng chung | — |
| `ferrume-jvm` | khung JVM | `core` |
| `ferrume-midp` | khung MIDP/LCDUI | `jvm`, `core` |
| `ferrume-gfx` | khung đồ hoạ | `core` |
| `ferrume-audio` | khung âm thanh | `core` |
| `ferrume-ui` | khung UI | `core`, `jvm`, `midp`, `gfx`, `audio` |
| `ferrume-cli` | CLI (binary) | tất cả crate trên |

Không có phụ thuộc vòng. `ferrume-jvm` không kéo `ferrume-ui`.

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
