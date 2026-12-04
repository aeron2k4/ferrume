use std::io::Cursor;

use crate::GfxError;

/// Maximum decoded image storage, independent of the Java object-slot limit.
pub const MAX_IMAGE_PIXELS: usize = 16 * 1024 * 1024;

/// ARGB image. Mutable images and display framebuffers always remain opaque.
#[derive(Clone, Debug)]
pub struct Image {
    width: i32,
    height: i32,
    mutable: bool,
    pixels: Vec<u32>,
}

impl Image {
    /// New mutable image, initially white as required by MIDP.
    pub fn new(width: i32, height: i32) -> Result<Self, GfxError> {
        let count = Self::pixel_count(width, height)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(count)
            .map_err(|_| GfxError::OutOfMemory)?;
        pixels.resize(count, 0xffff_ffff);
        Ok(Self {
            width,
            height,
            mutable: true,
            pixels,
        })
    }

    /// Immutable snapshot from packed ARGB input.
    pub fn from_argb(
        width: i32,
        height: i32,
        pixels: &[u32],
        process_alpha: bool,
    ) -> Result<Self, GfxError> {
        let mut image = Self::new(width, height)?;
        let source = pixels
            .get(..image.pixels.len())
            .ok_or(GfxError::InvalidArgument)?;
        for (destination, &pixel) in image.pixels.iter_mut().zip(source) {
            *destination = if process_alpha {
                pixel
            } else {
                pixel | 0xff00_0000
            };
        }
        image.mutable = false;
        Ok(image)
    }

    /// Decode PNG, including indexed/tRNS, 16-bit, and Adam7 source images.
    pub fn decode(data: &[u8]) -> Result<Self, GfxError> {
        let mut decoder = png::Decoder::new(Cursor::new(data));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|_| GfxError::InvalidImage)?;
        let width = i32::try_from(reader.info().width).map_err(|_| GfxError::OutOfMemory)?;
        let height = i32::try_from(reader.info().height).map_err(|_| GfxError::OutOfMemory)?;
        let count = Self::pixel_count(width, height)?;
        let size = reader.output_buffer_size().ok_or(GfxError::OutOfMemory)?;
        if size > MAX_IMAGE_PIXELS * 4 {
            return Err(GfxError::OutOfMemory);
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(size)
            .map_err(|_| GfxError::OutOfMemory)?;
        bytes.resize(size, 0);
        let output = reader
            .next_frame(&mut bytes)
            .map_err(|_| GfxError::InvalidImage)?;
        reader.finish().map_err(|_| GfxError::InvalidImage)?;
        let samples = output.color_type.samples();
        let mut image = Self::new(width, height)?;
        for (destination, source) in image
            .pixels
            .iter_mut()
            .zip(bytes[..count * samples].chunks_exact(samples))
        {
            let (r, g, b, a) = match output.color_type {
                png::ColorType::Grayscale => (source[0], source[0], source[0], 255),
                png::ColorType::GrayscaleAlpha => (source[0], source[0], source[0], source[1]),
                png::ColorType::Rgb => (source[0], source[1], source[2], 255),
                png::ColorType::Rgba => (source[0], source[1], source[2], source[3]),
                png::ColorType::Indexed => return Err(GfxError::InvalidImage),
            };
            *destination = u32::from_be_bytes([a, r, g, b]);
        }
        image.mutable = false;
        Ok(image)
    }

    /// Immutable copy, preserving source alpha.
    #[must_use]
    pub fn snapshot(&self) -> Self {
        Self {
            mutable: false,
            ..self.clone()
        }
    }

    /// Immutable transformed source region; transform values are MIDP 0..7.
    pub fn region(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        transform: i32,
    ) -> Result<Self, GfxError> {
        self.check_region(x, y, width, height)?;
        if width <= 0 || height <= 0 || !(0..=7).contains(&transform) {
            return Err(GfxError::InvalidArgument);
        }
        let (out_width, out_height) = if transform >= 4 {
            (height, width)
        } else {
            (width, height)
        };
        let mut out = Self::new(out_width, out_height)?;
        for sy in 0..height {
            for sx in 0..width {
                let (dx, dy) = match transform {
                    0 => (sx, sy),
                    1 => (sx, height - 1 - sy),
                    2 => (width - 1 - sx, sy),
                    3 => (width - 1 - sx, height - 1 - sy),
                    4 => (sy, sx),
                    5 => (height - 1 - sy, sx),
                    6 => (sy, width - 1 - sx),
                    7 => (height - 1 - sy, width - 1 - sx),
                    _ => unreachable!(),
                };
                out.pixels[(dy * out_width + dx) as usize] =
                    self.pixels[((y + sy) * self.width + x + sx) as usize];
            }
        }
        out.mutable = false;
        Ok(out)
    }

    /// Validate an image region using wide arithmetic, including empty regions.
    pub fn check_region(&self, x: i32, y: i32, width: i32, height: i32) -> Result<(), GfxError> {
        if x < 0
            || y < 0
            || i64::from(x) + i64::from(width) > i64::from(self.width)
            || i64::from(y) + i64::from(height) > i64::from(self.height)
        {
            return Err(GfxError::InvalidArgument);
        }
        Ok(())
    }

    fn pixel_count(width: i32, height: i32) -> Result<usize, GfxError> {
        if width <= 0 || height <= 0 {
            return Err(GfxError::InvalidArgument);
        }
        let count = usize::try_from(i64::from(width) * i64::from(height))
            .map_err(|_| GfxError::OutOfMemory)?;
        if count > MAX_IMAGE_PIXELS {
            return Err(GfxError::OutOfMemory);
        }
        Ok(count)
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> i32 {
        self.width
    }
    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> i32 {
        self.height
    }
    /// Whether this image accepts Graphics rendering.
    #[must_use]
    pub fn is_mutable(&self) -> bool {
        self.mutable
    }
    /// Row-major ARGB pixel data.
    #[must_use]
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }
    /// Pixel at a validated position.
    #[must_use]
    pub fn pixel(&self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        Some(self.pixels[(y * self.width + x) as usize])
    }

    pub(crate) fn put(&mut self, x: i64, y: i64, argb: u32) {
        if !self.mutable
            || x < 0
            || y < 0
            || x >= i64::from(self.width)
            || y >= i64::from(self.height)
        {
            return;
        }
        let destination = &mut self.pixels[(y * i64::from(self.width) + x) as usize];
        let alpha = argb >> 24;
        let inverse = 255 - alpha;
        let blend = |shift: u32| -> u32 {
            (((argb >> shift) & 255) * alpha + ((*destination >> shift) & 255) * inverse + 127)
                / 255
        };
        *destination = 0xff00_0000 | (blend(16) << 16) | (blend(8) << 8) | blend(0);
    }
}
