//! `ferrume-core`: nền tảng dùng chung của FerruME.
//!
//! Crate này không phụ thuộc bất kỳ crate nào khác trong workspace.
//! Khung issue #1: chưa có code JVM/LCDUI; chỉ API tối thiểu.

/// Tên crate, API tối thiểu cho khung.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");
