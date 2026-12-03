//! `ferrume-midp`: khung MIDP/LCDUI của FerruME.
//!
//! Phụ thuộc một chiều: `midp -> jvm/core`. Chưa có LCDUI;
//! khung issue #1: chỉ API tối thiểu.

/// Tên crate, API tối thiểu cho khung.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");
