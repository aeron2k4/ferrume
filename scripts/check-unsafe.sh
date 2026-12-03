#!/usr/bin/env bash
# Cấm `unsafe` ngoài tầng heap/FFI.
# Tầng heap/FFI (nếu có) phải nằm trong các đường dẫn `heap`/`ffi`
# (module `heap.rs`/`ffi.rs` hoặc thư mục `heap/`/`ffi/`); chỉ nơi đó được phép
# `unsafe`. Mọi `unsafe` khác đều fail.
set -euo pipefail

hits=$(
    grep -RInE '\bunsafe\b' \
        --include='*.rs' \
        --exclude-dir=target \
        . \
    | grep -vE '/(heap|ffi)(/|\.rs:)' \
    || true
)

if [ -n "$hits" ]; then
    printf '%s\n' "$hits"
    echo "Lỗi: \`unsafe\` ngoài tầng heap/FFI bị cấm." >&2
    exit 1
fi

echo "OK: không có \`unsafe\` ngoài tầng heap/FFI."
