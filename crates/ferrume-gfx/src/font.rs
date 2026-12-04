use font8x8::{BASIC_FONTS, UnicodeFonts};

use crate::GfxError;

/// Deterministic bitmap font and metrics; no platform font dependency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Font {
    face: i32,
    style: i32,
    size: i32,
}

impl Font {
    /// MIDP face (0/32/64), style bitmask (0..7), and size (0/8/16).
    pub fn new(face: i32, style: i32, size: i32) -> Result<Self, GfxError> {
        if !matches!(face, 0 | 32 | 64) || style & !7 != 0 || !matches!(size, 0 | 8 | 16) {
            return Err(GfxError::InvalidArgument);
        }
        Ok(Self { face, style, size })
    }

    /// Requested face, rendered with the available bitmap font.
    #[must_use]
    pub fn face(self) -> i32 {
        self.face
    }
    /// Bold=1, italic=2, underlined=4.
    #[must_use]
    pub fn style(self) -> i32 {
        self.style
    }
    /// Medium=0, small=8, large=16.
    #[must_use]
    pub fn size(self) -> i32 {
        self.size
    }
    /// Integer glyph scale.
    #[must_use]
    pub fn scale(self) -> i32 {
        if self.size == 16 { 2 } else { 1 }
    }
    /// Line height including bottom spacing.
    #[must_use]
    pub fn height(self) -> i32 {
        if self.size == 8 {
            10
        } else {
            12 * self.scale()
        }
    }
    /// Baseline measured from the top of the line box.
    #[must_use]
    pub fn baseline(self) -> i32 {
        8 * self.scale()
    }
    /// Advance of one Java UTF-16 code unit, including right spacing.
    #[must_use]
    pub fn char_width(self, _character: u16) -> i32 {
        8 * self.scale() + i32::from(self.style & 1 != 0) + i32::from(self.style & 2 != 0) * 2
    }
    /// Width measured using the same advances as the renderer.
    #[must_use]
    pub fn chars_width(self, text: &[u16]) -> i32 {
        text.iter()
            .fold(0i32, |width, &c| width.saturating_add(self.char_width(c)))
    }

    pub(crate) fn glyph(self, character: u16) -> [u8; 8] {
        char::from_u32(u32::from(character))
            .and_then(|c| BASIC_FONTS.get(c))
            .unwrap_or([0x7e, 0x42, 0x5a, 0x5a, 0x5a, 0x42, 0x7e, 0])
    }
}
