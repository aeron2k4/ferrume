use crate::{Font, GfxError, Image};

/// Half-open device rectangle; wide coordinates avoid Java-int overflow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl Rect {
    /// An empty rectangle results from any nonpositive extent.
    #[must_use]
    pub fn new(x: i64, y: i64, width: i64, height: i64) -> Self {
        Self {
            x,
            y,
            width: width.max(0),
            height: height.max(0),
        }
    }
    /// Intersection, with nonnegative extents.
    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self::new(
            x,
            y,
            (self.x + self.width).min(other.x + other.width) - x,
            (self.y + self.height).min(other.y + other.height) - y,
        )
    }
    /// Bounding rectangle, used to coalesce repaint requests.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self::new(
            x,
            y,
            (self.x + self.width).max(other.x + other.width) - x,
            (self.y + self.height).max(other.y + other.height) - y,
        )
    }
    /// Whether this rectangle contains no pixels.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }
    fn contains(self, x: i64, y: i64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }
}

/// Resolve MIDP anchors. Only zero defaults to TOP|LEFT.
pub fn anchor_position(
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    baseline: Option<i64>,
    anchor: i32,
) -> Result<(i64, i64), GfxError> {
    let anchor = if anchor == 0 { 4 | 16 } else { anchor };
    let horizontal = anchor & (1 | 4 | 8);
    let vertical = anchor & (2 | 16 | 32 | 64);
    if anchor & !127 != 0
        || !matches!(horizontal, 1 | 4 | 8)
        || !matches!(vertical, 2 | 16 | 32 | 64)
        || (baseline.is_some() && vertical == 2)
        || (baseline.is_none() && vertical == 64)
    {
        return Err(GfxError::InvalidArgument);
    }
    let x = x - match horizontal {
        1 => width / 2,
        8 => width,
        _ => 0,
    };
    let y = y - match vertical {
        2 => height / 2,
        32 => height,
        64 => baseline.unwrap_or(0),
        _ => 0,
    };
    Ok((x, y))
}

/// MIDP drawing state. The system clip limits all subsequent `setClip` calls.
#[derive(Clone, Debug)]
pub struct Graphics {
    pub color: u32,
    pub font: Font,
    pub dotted: bool,
    tx: i32,
    ty: i32,
    clip: Rect,
    system_clip: Rect,
}

impl Graphics {
    /// Black, default font, solid stroke, untranslated full target clip.
    #[must_use]
    pub fn new(width: i32, height: i32) -> Self {
        Self::with_clip(
            width,
            height,
            Rect::new(0, 0, i64::from(width), i64::from(height)),
        )
    }
    /// Context for a Canvas repaint, constrained by the system dirty region.
    #[must_use]
    pub fn with_clip(width: i32, height: i32, clip: Rect) -> Self {
        let clip = clip.intersect(Rect::new(0, 0, i64::from(width), i64::from(height)));
        Self {
            color: 0,
            font: Font::default(),
            dotted: false,
            tx: 0,
            ty: 0,
            clip,
            system_clip: clip,
        }
    }
    /// Cumulative Java-int translation; existing clip stays in device space.
    pub fn translate(&mut self, x: i32, y: i32) {
        self.tx = self.tx.wrapping_add(x);
        self.ty = self.ty.wrapping_add(y);
    }
    /// Current origin.
    #[must_use]
    pub fn translation(&self) -> (i32, i32) {
        (self.tx, self.ty)
    }
    /// Clip relative to the current origin.
    #[must_use]
    pub fn clip(&self) -> Rect {
        Rect {
            x: self.clip.x - i64::from(self.tx),
            y: self.clip.y - i64::from(self.ty),
            ..self.clip
        }
    }
    fn rectangle(&self, x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect::new(
            i64::from(x) + i64::from(self.tx),
            i64::from(y) + i64::from(self.ty),
            i64::from(width),
            i64::from(height),
        )
    }
    /// Replace application clip within the immutable system clip.
    pub fn set_clip(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.clip = self
            .rectangle(x, y, width, height)
            .intersect(self.system_clip);
    }
    /// Intersect application clip.
    pub fn clip_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.clip = self.clip.intersect(self.rectangle(x, y, width, height));
    }
    fn put(&self, image: &mut Image, x: i64, y: i64, argb: u32) {
        if self.clip.contains(x, y) {
            image.put(x, y, argb);
        }
    }
    /// Fill exactly width*height pixels before clipping.
    pub fn fill_rect(&self, image: &mut Image, x: i32, y: i32, width: i32, height: i32) {
        let region = self.rectangle(x, y, width, height).intersect(self.clip);
        for y in region.y..region.y + region.height {
            for x in region.x..region.x + region.width {
                self.put(image, x, y, self.color | 0xff00_0000);
            }
        }
    }
    /// Draw a line without rerasterizing at the clip boundary.
    pub fn draw_line(&self, image: &mut Image, x1: i32, y1: i32, x2: i32, y2: i32) {
        self.line(
            image,
            i64::from(x1) + i64::from(self.tx),
            i64::from(y1) + i64::from(self.ty),
            i64::from(x2) + i64::from(self.tx),
            i64::from(y2) + i64::from(self.ty),
        );
    }
    fn line(&self, image: &mut Image, x1: i64, y1: i64, x2: i64, y2: i64) {
        let dx = (x2 - x1).abs();
        let dy = (y2 - y1).abs();
        let sx = if x2 >= x1 { 1 } else { -1 };
        let sy = if y2 >= y1 { 1 } else { -1 };
        let (major, minor, origin, low, high, direction) = if dx >= dy {
            (
                dx,
                dy,
                x1,
                self.clip.x,
                self.clip.x + self.clip.width - 1,
                sx,
            )
        } else {
            (
                dy,
                dx,
                y1,
                self.clip.y,
                self.clip.y + self.clip.height - 1,
                sy,
            )
        };
        if self.clip.is_empty() {
            return;
        }
        let (first, last) = if direction > 0 {
            (low - origin, high - origin)
        } else {
            (origin - high, origin - low)
        };
        for step in first.max(0)..=last.min(major) {
            let offset = if major == 0 {
                0
            } else {
                ((i128::from(step) * i128::from(minor) + i128::from(major / 2)) / i128::from(major))
                    as i64
            };
            let (x, y) = if dx >= dy {
                (x1 + sx * step, y1 + sy * offset)
            } else {
                (x1 + sx * offset, y1 + sy * step)
            };
            if !self.dotted || step % 2 == 0 {
                self.put(image, x, y, self.color | 0xff00_0000);
            }
        }
    }
    /// Outline includes the right and bottom endpoints.
    pub fn draw_rect(&self, image: &mut Image, x: i32, y: i32, width: i32, height: i32) {
        if width < 0 || height < 0 {
            return;
        }
        let x = i64::from(x) + i64::from(self.tx);
        let y = i64::from(y) + i64::from(self.ty);
        let right = x + i64::from(width);
        let bottom = y + i64::from(height);
        self.line(image, x, y, right, y);
        self.line(image, right, y, right, bottom);
        self.line(image, right, bottom, x, bottom);
        self.line(image, x, bottom, x, y);
    }
    /// Draw text using the same UTF-16 advances as Font measurement.
    pub fn draw_chars(
        &self,
        image: &mut Image,
        text: &[u16],
        x: i32,
        y: i32,
        anchor: i32,
    ) -> Result<(), GfxError> {
        let (mut x, y) = anchor_position(
            i64::from(x) + i64::from(self.tx),
            i64::from(y) + i64::from(self.ty),
            i64::from(self.font.chars_width(text)),
            i64::from(self.font.height()),
            Some(i64::from(self.font.baseline())),
            anchor,
        )?;
        let scale = i64::from(self.font.scale());
        for &character in text {
            for (row, bits) in self.font.glyph(character).into_iter().enumerate() {
                let slant = if self.font.style() & 2 != 0 {
                    (7 - row as i64) / 3
                } else {
                    0
                };
                for column in 0..8 {
                    if bits & (1 << column) == 0 {
                        continue;
                    }
                    for dy in 0..scale {
                        for dx in 0..scale + i64::from(self.font.style() & 1 != 0) {
                            self.put(
                                image,
                                x + column * scale + dx + slant,
                                y + row as i64 * scale + dy,
                                self.color | 0xff00_0000,
                            );
                        }
                    }
                }
            }
            let advance = i64::from(self.font.char_width(character));
            if self.font.style() & 4 != 0 {
                for dx in 0..advance {
                    self.put(
                        image,
                        x + dx,
                        y + i64::from(self.font.baseline()),
                        self.color | 0xff00_0000,
                    );
                }
            }
            x += advance;
        }
        Ok(())
    }
    /// Source-over image rendering, bounded by both destination and clip.
    pub fn draw_image(
        &self,
        target: &mut Image,
        source: &Image,
        x: i32,
        y: i32,
        anchor: i32,
    ) -> Result<(), GfxError> {
        let (x, y) = anchor_position(
            i64::from(x) + i64::from(self.tx),
            i64::from(y) + i64::from(self.ty),
            i64::from(source.width()),
            i64::from(source.height()),
            None,
            anchor,
        )?;
        let region = Rect::new(x, y, i64::from(source.width()), i64::from(source.height()))
            .intersect(self.clip);
        for dy in region.y..region.y + region.height {
            for dx in region.x..region.x + region.width {
                if let Some(pixel) = source.pixel((dx - x) as i32, (dy - y) as i32) {
                    self.put(target, dx, dy, pixel);
                }
            }
        }
        Ok(())
    }

    /// Fill a triangle after bounding its work by the destination clip.
    pub fn fill_triangle(&self, image: &mut Image, points: [[i32; 2]; 3]) {
        let points = points.map(|[x, y]| {
            (
                i64::from(x) + i64::from(self.tx),
                i64::from(y) + i64::from(self.ty),
            )
        });
        let cross = |a: (i64, i64), b: (i64, i64), p: (i64, i64)| {
            i128::from(b.0 - a.0) * i128::from(p.1 - a.1)
                - i128::from(b.1 - a.1) * i128::from(p.0 - a.0)
        };
        let min_x = points.iter().map(|p| p.0).min().unwrap();
        let min_y = points.iter().map(|p| p.1).min().unwrap();
        let max_x = points.iter().map(|p| p.0).max().unwrap();
        let max_y = points.iter().map(|p| p.1).max().unwrap();
        let region =
            Rect::new(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1).intersect(self.clip);
        let orientation = cross(points[0], points[1], points[2]).signum();
        if orientation == 0 {
            self.line(image, points[0].0, points[0].1, points[1].0, points[1].1);
            self.line(image, points[1].0, points[1].1, points[2].0, points[2].1);
            return;
        }
        for y in region.y..region.y + region.height {
            for x in region.x..region.x + region.width {
                if (0..3).all(|i| cross(points[i], points[(i + 1) % 3], (x, y)) * orientation >= 0)
                {
                    self.put(image, x, y, self.color | 0xff00_0000);
                }
            }
        }
    }

    /// Draw or fill an elliptical arc. Angles are counter-clockwise from east.
    pub fn arc(&self, image: &mut Image, bounds: [i32; 4], angles: [i32; 2], fill: bool) {
        let [x, y, width, height] = bounds;
        if width < 0 || height < 0 || (fill && (width == 0 || height == 0)) || angles[1] == 0 {
            return;
        }
        let x = i64::from(x) + i64::from(self.tx);
        let y = i64::from(y) + i64::from(self.ty);
        let cx = x as f64 + f64::from(width) / 2.0;
        let cy = y as f64 + f64::from(height) / 2.0;
        let rx = (f64::from(width) / 2.0).max(0.5);
        let ry = (f64::from(height) / 2.0).max(0.5);
        let region = Rect::new(
            x,
            y,
            i64::from(width) + i64::from(!fill),
            i64::from(height) + i64::from(!fill),
        )
        .intersect(self.clip);
        let start = f64::from(angles[0]).rem_euclid(360.0);
        let sweep = f64::from(angles[1]);
        for py in region.y..region.y + region.height {
            for px in region.x..region.x + region.width {
                let offset = if fill { 0.5 } else { 0.0 };
                let nx = (px as f64 + offset - cx) / rx;
                let ny = (cy - py as f64 - offset) / ry;
                let distance = nx * nx + ny * ny;
                let angle = ny.atan2(nx).to_degrees().rem_euclid(360.0);
                let inside_angle = sweep.abs() >= 360.0
                    || if sweep > 0.0 {
                        (angle - start).rem_euclid(360.0) <= sweep
                    } else {
                        (start - angle).rem_euclid(360.0) <= -sweep
                    };
                let edge = if fill {
                    distance <= 1.0
                } else {
                    // A one-pixel shell around the mathematical ellipse.
                    let outer = ((px as f64 - cx).abs() - 0.5).max(0.0).powi(2) / (rx * rx)
                        + ((py as f64 - cy).abs() - 0.5).max(0.0).powi(2) / (ry * ry);
                    let inner = ((px as f64 - cx).abs() + 0.5).powi(2) / (rx * rx)
                        + ((py as f64 - cy).abs() + 0.5).powi(2) / (ry * ry);
                    outer <= 1.0 && inner >= 1.0
                };
                if edge && inside_angle && (fill || !self.dotted || (px + py) % 2 == 0) {
                    self.put(image, px, py, self.color | 0xff00_0000);
                }
            }
        }
    }

    /// Draw or fill a rectangle with elliptical corner diameters.
    pub fn round_rect(&self, image: &mut Image, bounds: [i32; 4], arcs: [i32; 2], fill: bool) {
        let [x, y, width, height] = bounds;
        if width < 0 || height < 0 || (fill && (width == 0 || height == 0)) {
            return;
        }
        let x = i64::from(x) + i64::from(self.tx);
        let y = i64::from(y) + i64::from(self.ty);
        let width = f64::from(width);
        let height = f64::from(height);
        let rx = (f64::from(arcs[0]).abs().min(width) / 2.0).max(0.0);
        let ry = (f64::from(arcs[1]).abs().min(height) / 2.0).max(0.0);
        let inside = |px: f64, py: f64| {
            if px < 0.0 || py < 0.0 || px > width || py > height {
                return false;
            }
            if rx == 0.0 || ry == 0.0 {
                return true;
            }
            let dx = if px < rx {
                (px - rx) / rx
            } else if px > width - rx {
                (px - width + rx) / rx
            } else {
                0.0
            };
            let dy = if py < ry {
                (py - ry) / ry
            } else if py > height - ry {
                (py - height + ry) / ry
            } else {
                0.0
            };
            dx * dx + dy * dy <= 1.0
        };
        let region = Rect::new(
            x,
            y,
            width as i64 + i64::from(!fill),
            height as i64 + i64::from(!fill),
        )
        .intersect(self.clip);
        for py in region.y..region.y + region.height {
            for px in region.x..region.x + region.width {
                let dx = (px - x) as f64;
                let dy = (py - y) as f64;
                let hit = if fill {
                    inside(dx + 0.5, dy + 0.5)
                } else {
                    inside(dx, dy)
                        && (!inside(dx - 1.0, dy)
                            || !inside(dx + 1.0, dy)
                            || !inside(dx, dy - 1.0)
                            || !inside(dx, dy + 1.0))
                };
                if hit && (fill || !self.dotted || (px + py) % 2 == 0) {
                    self.put(image, px, py, self.color | 0xff00_0000);
                }
            }
        }
    }
}
