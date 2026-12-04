use ferrume_gfx::{Font, Graphics, Image, Rect};

#[test]
fn clip_translation_empty_and_extreme_coordinates_preserve_sentinels() {
    let mut image = Image::new(12, 10).unwrap();
    let mut g = Graphics::new(12, 10);
    g.set_clip(3, 2, 4, 3);
    g.translate(2, -1);
    assert_eq!(g.clip(), Rect::new(1, 3, 4, 3));
    g.color = 0x123456;
    g.fill_rect(&mut image, -100, -100, i32::MAX, i32::MAX);
    for y in 0..10 {
        for x in 0..12 {
            assert_eq!(
                image.pixel(x, y),
                Some(if (3..7).contains(&x) && (2..5).contains(&y) {
                    0xff123456
                } else {
                    0xffffffff
                })
            );
        }
    }
    let before = image.pixels().to_vec();
    for (w, h) in [(0, 10), (10, -1), (i32::MIN, i32::MAX)] {
        g.set_clip(0, 0, w, h);
        g.fill_rect(&mut image, i32::MIN, 0, i32::MAX, i32::MAX);
        g.draw_line(&mut image, i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    }
    assert_eq!(image.pixels(), before);
}

#[test]
fn clipped_lines_match_full_raster_even_for_extreme_endpoints() {
    for &(x1, y1, x2, y2) in &[
        (-31, -10, 44, 29),
        (23, -9, -14, 34),
        (i32::MIN, i32::MIN, i32::MAX, i32::MAX),
    ] {
        let mut full = Image::new(16, 16).unwrap();
        let mut clipped = full.clone();
        let mut g = Graphics::new(16, 16);
        g.dotted = true;
        g.draw_line(&mut full, x1, y1, x2, y2);
        g.set_clip(4, 3, 7, 8);
        g.draw_line(&mut clipped, x1, y1, x2, y2);
        for y in 0..16 {
            for x in 0..16 {
                assert_eq!(
                    clipped.pixel(x, y),
                    if (4..11).contains(&x) && (3..11).contains(&y) {
                        full.pixel(x, y)
                    } else {
                        Some(0xffffffff)
                    }
                );
            }
        }
    }
}

#[test]
fn system_clip_cannot_be_expanded_and_outlines_include_endpoints() {
    let mut image = Image::new(8, 8).unwrap();
    let mut g = Graphics::with_clip(8, 8, Rect::new(2, 2, 3, 3));
    g.set_clip(-10, -10, 100, 100);
    g.fill_rect(&mut image, 0, 0, 8, 8);
    assert_eq!(
        image.pixels().iter().filter(|&&p| p == 0xff000000).count(),
        9
    );
    let mut image = Image::new(8, 8).unwrap();
    Graphics::new(8, 8).draw_rect(&mut image, 1, 1, 2, 2);
    assert_eq!(
        image.pixels().iter().filter(|&&p| p == 0xff000000).count(),
        8
    );
}

#[test]
fn image_alpha_snapshots_transforms_and_anchors() {
    let source = Image::from_argb(2, 1, &[0x00ff0000, 0x800000ff], true).unwrap();
    let mut target = Image::new(4, 3).unwrap();
    Graphics::new(4, 3)
        .draw_image(&mut target, &source, 3, 2, 8 | 32)
        .unwrap();
    assert_eq!(target.pixel(1, 1), Some(0xffffffff));
    assert_eq!(target.pixel(2, 1), Some(0xff7f7fff));
    assert_eq!(
        source.region(0, 0, 2, 1, 5).unwrap().pixels(),
        source.pixels()
    );
    assert!(!target.snapshot().is_mutable());
    assert!(
        Graphics::new(4, 3)
            .draw_image(&mut target, &source, 0, 0, 64 | 4)
            .is_err()
    );
}

#[test]
fn text_metrics_baseline_and_clipping_agree() {
    let font = Font::new(32, 1 | 2 | 4, 16).unwrap();
    let text: Vec<u16> = "MIDP".encode_utf16().collect();
    let mut full = Image::new(96, 40).unwrap();
    let mut clipped = full.clone();
    let mut g = Graphics::new(96, 40);
    g.font = font;
    g.draw_chars(&mut full, &text, 4, 4 + font.baseline(), 4 | 64)
        .unwrap();
    g.set_clip(12, 7, 30, 14);
    g.draw_chars(&mut clipped, &text, 4, 4, 0).unwrap();
    assert!(full.pixels().contains(&0xff000000));
    for y in 0..40 {
        for x in 0..96 {
            assert_eq!(
                clipped.pixel(x, y),
                if (12..42).contains(&x) && (7..21).contains(&y) {
                    full.pixel(x, y)
                } else {
                    Some(0xffffffff)
                }
            );
        }
    }
    assert_eq!(font.chars_width(&text), 4 * font.char_width(77));
    assert!(g.draw_chars(&mut clipped, &text, 0, 0, 4 | 2).is_err());
}

#[test]
fn every_shape_and_image_obeys_clip_after_translation() {
    let source = Image::from_argb(16, 16, &[0x8000ff00; 256], true).unwrap();
    for operation in 0..9 {
        let mut full = Image::new(24, 24).unwrap();
        let mut clipped = full.clone();
        let render = |g: &Graphics, target: &mut Image| match operation {
            0 => g.fill_triangle(target, [[-4, -2], [19, 2], [8, 23]]),
            1 => g.arc(target, [-3, -2, 25, 21], [-30, 270], false),
            2 => g.arc(target, [-3, -2, 25, 21], [-30, -270], true),
            3 => g.round_rect(target, [-3, -2, 25, 21], [12, 8], false),
            4 => g.round_rect(target, [-3, -2, 25, 21], [12, 8], true),
            5 => g.draw_rect(target, -3, -2, 25, 21),
            6 => g.draw_image(target, &source, 8, 8, 1 | 2).unwrap(),
            7 => g.draw_chars(target, &[65, 66, 67], -2, 3, 0).unwrap(),
            _ => g.fill_rect(target, -3, -2, 25, 21),
        };
        let mut g = Graphics::new(24, 24);
        g.translate(2, 3);
        render(&g, &mut full);
        g.set_clip(4, 2, 9, 11);
        render(&g, &mut clipped);
        for y in 0..24 {
            for x in 0..24 {
                let expected = if (6..15).contains(&x) && (5..16).contains(&y) {
                    full.pixel(x, y)
                } else {
                    Some(0xffffffff)
                };
                assert_eq!(
                    clipped.pixel(x, y),
                    expected,
                    "operation={operation}, ({x},{y})"
                );
            }
        }
    }
}
