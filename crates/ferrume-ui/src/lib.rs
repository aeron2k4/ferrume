//! `ferrume-ui`: khung UI của FerruME.
//!
//! Phụ thuộc một chiều: `ui -> các crate dưới`.
//! Không chọn UI library ở issue #1. Quyết định UI winit/wgpu vs GPUI
//! là quyết định mở #1 của issue #2, đang chờ chốt; không tự chọn ở đây.
//! Khung issue #1: chỉ API tối thiểu.

/// Tên crate, API tối thiểu cho khung.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

mod device;
mod gpu;
pub mod manager;
mod screenshot;
mod window;

pub(crate) use window::Viewport;
pub use window::{WindowOptions, run};
