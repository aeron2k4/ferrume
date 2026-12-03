//! `ferrume-jvm`: khung JVM của FerruME.
//!
//! Phụ thuộc một chiều: `jvm -> core`. Chưa có code JVM;
//! không phụ thuộc `ferrume-ui`. Khung issue #1: chỉ API tối thiểu.

/// Tên crate, API tối thiểu cho khung.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");
