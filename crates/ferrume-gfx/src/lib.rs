//! `ferrume-gfx`: khung đồ hoạ của FerruME.
//!
//! Không chọn UI library ở issue #1. Quyết định UI winit/wgpu vs GPUI
//! là quyết định mở #1 của issue #2, đang chờ chốt; không tự chọn ở đây.
//! Khung issue #1: chỉ API tối thiểu.

/// Tên crate, API tối thiểu cho khung.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

mod font;
mod graphics;
mod image;

pub use font::Font;
pub use graphics::{Graphics, Rect, anchor_position};
pub use image::Image;

/// Invalid MIDP arguments, malformed image data, or exhausted image storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GfxError {
    /// An API argument violates the MIDP contract.
    InvalidArgument,
    /// Image storage cannot be allocated within the implementation limit.
    OutOfMemory,
    /// Encoded image data is not a supported, valid PNG.
    InvalidImage,
}

impl std::fmt::Display for GfxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidArgument => "invalid graphics argument",
            Self::OutOfMemory => "image storage exhausted",
            Self::InvalidImage => "invalid PNG image",
        })
    }
}

impl std::error::Error for GfxError {}
