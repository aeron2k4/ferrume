//! `ferrume-jvm`: khung JVM của FerruME.
//!
//! Phụ thuộc một chiều: `jvm -> core`; không phụ thuộc `ferrume-ui`.
//! Classlib target CLDC 1.1 / MIDP 2.0 (docs/DECISIONS.md).
//!
//! issue #3: parser class file + constant pool ([`classfile`]); không thực thi
//! bytecode, không class loader, không kiểm tra bytecode đầy đủ.

pub mod classfile;
pub mod classlib;
pub mod classloader;
pub mod interpreter;

pub use classfile::{ClassFile, ClassFileError};

/// Tên crate, API tối thiểu cho khung.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");
