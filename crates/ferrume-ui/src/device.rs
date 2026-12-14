use ferrume_gfx::{Font, Graphics, Image};
use winit::dpi::{PhysicalPosition, PhysicalSize};

use crate::Viewport;

const BACKGROUND: u32 = 0x0c0e11;
const PANEL: u32 = 0x17191f;
const BORDER: u32 = 0x30353f;
const ACCENT: u32 = 0xff6a2b;
const CELL: (i32, i32) = (120, 40);
const GAP: i32 = 3;
const KEYS: [(&str, i32); 21] = [
    ("F1", -6),
    ("UP", -1),
    ("F2", -7),
    ("LEFT", -3),
    ("OK", -5),
    ("RIGHT", -4),
    ("CLEAR", -8),
    ("DOWN", -2),
    ("BACK", -9),
    ("1", 49),
    ("2", 50),
    ("3", 51),
    ("4", 52),
    ("5", 53),
    ("6", 54),
    ("7", 55),
    ("8", 56),
    ("9", 57),
    ("*", 42),
    ("0", 48),
    ("#", 35),
];
pub(crate) const PAD: (i32, i32) = (CELL.0 * 3, CELL.1 * 7);

pub(crate) fn background(srgb: bool) -> wgpu::Color {
    let channel = |byte: u8| {
        let v = f64::from(byte) / 255.0;
        if !srgb {
            v
        } else if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let [_, r, g, b] = BACKGROUND.to_be_bytes();
    wgpu::Color {
        r: channel(r),
        g: channel(g),
        b: channel(b),
        a: 1.0,
    }
}

pub(crate) fn keypad() -> Image {
    let mut image = Image::new(PAD.0, PAD.1).expect("fixed keypad size");
    let mut g = Graphics::new(PAD.0, PAD.1);
    g.color = BACKGROUND;
    g.fill_rect(&mut image, 0, 0, PAD.0, PAD.1);
    g.font = Font::new(0, 0, 16).expect("large bitmap font");
    for (i, (label, code)) in KEYS.iter().enumerate() {
        let x = i as i32 % 3 * CELL.0;
        let y = i as i32 / 3 * CELL.1;
        let w = CELL.0 - 2 * GAP;
        let h = CELL.1 - 2 * GAP;
        g.color = BORDER;
        g.fill_rect(&mut image, x + GAP, y + GAP, w, h);
        g.color = if *code == -5 { ACCENT } else { PANEL };
        g.fill_rect(&mut image, x + GAP + 1, y + GAP + 1, w - 2, h - 2);
        g.color = if *code == -5 { BACKGROUND } else { 0xf0f2f5 };
        let text: Vec<_> = label.encode_utf16().collect();
        g.draw_chars(
            &mut image,
            &text,
            x + CELL.0 / 2,
            y + CELL.1 / 2 - 8,
            1 | 16,
        )
        .expect("centered top anchor");
    }
    image
}

pub(crate) struct Layout {
    pub canvas: Viewport,
    pub pad: Option<Viewport>,
}

impl Layout {
    pub fn new(size: PhysicalSize<u32>, canvas: (i32, i32), resizable: bool) -> Self {
        let pad = (!resizable).then(|| {
            let mut pad = Viewport::new(size.width, size.height * 2 / 5, PAD.0, PAD.1);
            pad.y = f64::from(size.height) - pad.height;
            pad
        });
        let height = pad.map_or(size.height, |p| p.y as u32);
        Self {
            canvas: Viewport::new(size.width, height, canvas.0, canvas.1),
            pad,
        }
    }

    pub fn key(&self, point: PhysicalPosition<f64>) -> Option<i32> {
        let (x, y) = self.pad?.pointer(point, PAD, false)?;
        if !(GAP..CELL.0 - GAP).contains(&(x % CELL.0))
            || !(GAP..CELL.1 - GAP).contains(&(y % CELL.1))
        {
            return None;
        }
        Some(KEYS[(y / CELL.1 * 3 + x / CELL.0) as usize].1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keypad_colors_and_scaled_hits_match_canvas_boundary() {
        let pad = keypad();
        assert_eq!(pad.pixel(0, 0), Some(0xff0c0e11));
        assert_eq!(pad.pixel(3, 3), Some(0xff30353f));
        assert_eq!(pad.pixel(5, 5), Some(0xff17191f));
        assert_eq!(pad.pixel(125, 45), Some(0xffff6a2b));
        let layout = Layout::new(PhysicalSize::new(1000, 1400), (240, 320), false);
        let ok = PhysicalPosition::new(500., 960.);
        assert_eq!(layout.key(ok), Some(-5));
        assert_eq!(layout.key(PhysicalPosition::new(500., 920.)), None);
        assert_eq!(layout.key(PhysicalPosition::new(740., 1360.)), Some(35));
        assert_eq!(layout.canvas.pointer(ok, (240, 320), false), None);
    }

    #[test]
    fn resizable_uses_entire_window_for_matching_canvas() {
        let layout = Layout::new(PhysicalSize::new(640, 960), (320, 480), true);
        let point = PhysicalPosition::new(639., 959.);
        assert!(layout.pad.is_none());
        assert_eq!(layout.key(point), None);
        assert_eq!(
            layout.canvas.pointer(point, (320, 480), false),
            Some((319, 479))
        );
    }
}
