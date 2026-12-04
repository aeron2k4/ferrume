use super::*;

pub(super) fn register(vm: &mut Vm<'_>) {
    register_class(
        vm,
        GRAPHICS,
        &[
            ("HCENTER", 1),
            ("VCENTER", 2),
            ("LEFT", 4),
            ("RIGHT", 8),
            ("TOP", 16),
            ("BOTTOM", 32),
            ("BASELINE", 64),
            ("SOLID", 0),
            ("DOTTED", 1),
        ],
        &[
            ("setColor", "(I)V", set_color, ACC_PUBLIC),
            ("setColor", "(III)V", set_components, ACC_PUBLIC),
            ("getColor", "()I", color, ACC_PUBLIC),
            ("getRedComponent", "()I", red, ACC_PUBLIC),
            ("getGreenComponent", "()I", green, ACC_PUBLIC),
            ("getBlueComponent", "()I", blue, ACC_PUBLIC),
            ("getGrayScale", "()I", gray, ACC_PUBLIC),
            ("setGrayScale", "(I)V", set_gray, ACC_PUBLIC),
            ("getDisplayColor", "(I)I", display_color, ACC_PUBLIC),
            (
                "getFont",
                "()Ljavax/microedition/lcdui/Font;",
                get_font,
                ACC_PUBLIC,
            ),
            (
                "setFont",
                "(Ljavax/microedition/lcdui/Font;)V",
                set_font,
                ACC_PUBLIC,
            ),
            ("setStrokeStyle", "(I)V", set_stroke, ACC_PUBLIC),
            ("getStrokeStyle", "()I", stroke, ACC_PUBLIC),
            ("translate", "(II)V", translate, ACC_PUBLIC),
            ("getTranslateX", "()I", translate_x, ACC_PUBLIC),
            ("getTranslateY", "()I", translate_y, ACC_PUBLIC),
            ("setClip", "(IIII)V", set_clip, ACC_PUBLIC),
            ("clipRect", "(IIII)V", clip_rect, ACC_PUBLIC),
            ("getClipX", "()I", clip_x, ACC_PUBLIC),
            ("getClipY", "()I", clip_y, ACC_PUBLIC),
            ("getClipWidth", "()I", clip_width, ACC_PUBLIC),
            ("getClipHeight", "()I", clip_height, ACC_PUBLIC),
            ("drawLine", "(IIII)V", draw_line, ACC_PUBLIC),
            ("drawRect", "(IIII)V", draw_rect, ACC_PUBLIC),
            ("fillRect", "(IIII)V", fill_rect, ACC_PUBLIC),
            ("drawArc", "(IIIIII)V", draw_arc, ACC_PUBLIC),
            ("fillArc", "(IIIIII)V", fill_arc, ACC_PUBLIC),
            ("drawRoundRect", "(IIIIII)V", draw_round, ACC_PUBLIC),
            ("fillRoundRect", "(IIIIII)V", fill_round, ACC_PUBLIC),
            ("fillTriangle", "(IIIIII)V", fill_triangle, ACC_PUBLIC),
            (
                "drawString",
                "(Ljava/lang/String;III)V",
                draw_string,
                ACC_PUBLIC,
            ),
            (
                "drawSubstring",
                "(Ljava/lang/String;IIIII)V",
                draw_substring,
                ACC_PUBLIC,
            ),
            ("drawChar", "(CIII)V", draw_char, ACC_PUBLIC),
            ("drawChars", "([CIIIII)V", draw_chars, ACC_PUBLIC),
            (
                "drawImage",
                "(Ljavax/microedition/lcdui/Image;III)V",
                draw_image,
                ACC_PUBLIC,
            ),
            (
                "drawRegion",
                "(Ljavax/microedition/lcdui/Image;IIIIIIII)V",
                draw_region,
                ACC_PUBLIC,
            ),
            ("drawRGB", "([IIIIIIIZ)V", draw_rgb, ACC_PUBLIC),
            ("copyArea", "(IIIIIII)V", copy_area, ACC_PUBLIC),
        ],
    );
}

fn context(vm: &Vm<'_>, args: &[Value]) -> Result<GraphicsData, InterpError> {
    payload(vm, &args[0])
}
fn change(vm: &mut Vm<'_>, args: &[Value], update: impl FnOnce(&mut Graphics)) -> NativeResult {
    update(&mut context(vm, args)?.borrow_mut().state);
    Ok(Value::Null)
}
fn draw(
    vm: &mut Vm<'_>,
    args: &[Value],
    render: impl FnOnce(&Graphics, &mut Image) -> Result<(), GfxError>,
) -> NativeResult {
    let context = context(vm, args)?;
    let context = context.borrow();
    if !context.active {
        return Err(java_error(vm, "java/lang/IllegalStateException"));
    }
    render(&context.state, &mut context.target.borrow_mut()).map_err(|e| gfx_error(vm, e))?;
    Ok(Value::Null)
}
fn measure(vm: &Vm<'_>, args: &[Value], get: impl FnOnce(&Graphics) -> i32) -> NativeResult {
    Ok(Value::Int(get(&context(vm, args)?.borrow().state)))
}
fn set_color(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let color = int(args, 1)? as u32 & 0xffffff;
    change(vm, args, |g| g.color = color)
}
fn set_components(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let (r, g, b) = (int(args, 1)?, int(args, 2)?, int(args, 3)?);
    if [r, g, b].iter().any(|v| !(0..=255).contains(v)) {
        return Err(illegal(vm));
    }
    change(vm, args, |graphics| {
        graphics.color = ((r << 16) | (g << 8) | b) as u32
    })
}
fn color(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| g.color as i32)
}
fn red(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| ((g.color >> 16) & 255) as i32)
}
fn green(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| ((g.color >> 8) & 255) as i32)
}
fn blue(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| (g.color & 255) as i32)
}
fn gray(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| {
        ((((g.color >> 16) & 255) * 299
            + ((g.color >> 8) & 255) * 587
            + (g.color & 255) * 114
            + 500)
            / 1000) as i32
    })
}
fn set_gray(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let gray = int(args, 1)?;
    if !(0..=255).contains(&gray) {
        return Err(illegal(vm));
    }
    change(vm, args, |g| g.color = gray as u32 * 0x010101)
}
fn display_color(_: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(int(args, 1)? & 0xffffff))
}
fn get_font(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(field(vm, &args[0], "$font"))
}
fn set_font(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let object = if args[1] == Value::Null {
        default_font(vm)
    } else {
        args[1].clone()
    };
    let font = payload::<Font>(vm, &object)?;
    context(vm, args)?.borrow_mut().state.font = font;
    set_field(vm, &args[0], "$font", object);
    Ok(Value::Null)
}
fn set_stroke(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let style = int(args, 1)?;
    if !matches!(style, 0 | 1) {
        return Err(illegal(vm));
    }
    change(vm, args, |g| g.dotted = style == 1)
}
fn stroke(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| i32::from(g.dotted))
}
fn translate(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let (x, y) = (int(args, 1)?, int(args, 2)?);
    change(vm, args, |g| g.translate(x, y))
}
fn translate_x(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| g.translation().0)
}
fn translate_y(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| g.translation().1)
}
fn bounds(args: &[Value]) -> Result<[i32; 4], InterpError> {
    Ok([int(args, 1)?, int(args, 2)?, int(args, 3)?, int(args, 4)?])
}
fn set_clip(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let [x, y, w, h] = bounds(args)?;
    change(vm, args, |g| g.set_clip(x, y, w, h))
}
fn clip_rect(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let [x, y, w, h] = bounds(args)?;
    change(vm, args, |g| g.clip_rect(x, y, w, h))
}
fn clip_x(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| g.clip().x as i32)
}
fn clip_y(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| g.clip().y as i32)
}
fn clip_width(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| g.clip().width as i32)
}
fn clip_height(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    measure(vm, args, |g| g.clip().height as i32)
}
fn draw_line(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let [x, y, w, h] = bounds(args)?;
    draw(vm, args, |g, target| {
        g.draw_line(target, x, y, w, h);
        Ok(())
    })
}
fn draw_rect(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let [x, y, w, h] = bounds(args)?;
    draw(vm, args, |g, target| {
        g.draw_rect(target, x, y, w, h);
        Ok(())
    })
}
fn fill_rect(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let [x, y, w, h] = bounds(args)?;
    draw(vm, args, |g, target| {
        g.fill_rect(target, x, y, w, h);
        Ok(())
    })
}
fn arc(vm: &mut Vm<'_>, args: &[Value], fill: bool) -> NativeResult {
    let bounds = bounds(args)?;
    let angles = [int(args, 5)?, int(args, 6)?];
    draw(vm, args, |g, target| {
        g.arc(target, bounds, angles, fill);
        Ok(())
    })
}
fn draw_arc(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    arc(vm, args, false)
}
fn fill_arc(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    arc(vm, args, true)
}
fn round(vm: &mut Vm<'_>, args: &[Value], fill: bool) -> NativeResult {
    let bounds = bounds(args)?;
    let arcs = [int(args, 5)?, int(args, 6)?];
    draw(vm, args, |g, target| {
        g.round_rect(target, bounds, arcs, fill);
        Ok(())
    })
}
fn draw_round(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    round(vm, args, false)
}
fn fill_round(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    round(vm, args, true)
}
fn fill_triangle(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let points = [
        [int(args, 1)?, int(args, 2)?],
        [int(args, 3)?, int(args, 4)?],
        [int(args, 5)?, int(args, 6)?],
    ];
    draw(vm, args, |g, target| {
        g.fill_triangle(target, points);
        Ok(())
    })
}
fn text(vm: &mut Vm<'_>, args: &[Value], text: &[u16], index: usize) -> NativeResult {
    let (x, y, anchor) = (
        int(args, index)?,
        int(args, index + 1)?,
        int(args, index + 2)?,
    );
    draw(vm, args, |g, target| {
        g.draw_chars(target, text, x, y, anchor)
    })
}
fn draw_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let chars = text_range(vm, args, true, false, 1)?;
    text(vm, args, &chars, 2)
}
fn draw_substring(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let chars = text_range(vm, args, true, true, 1)?;
    text(vm, args, &chars, 4)
}
fn draw_chars(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let chars = text_range(vm, args, false, true, 1)?;
    text(vm, args, &chars, 4)
}
fn draw_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    text(vm, args, &[int(args, 1)? as u16], 2)
}
fn draw_image(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let image = payload::<ImageData>(vm, &args[1])?.borrow().snapshot();
    let (x, y, anchor) = (int(args, 2)?, int(args, 3)?, int(args, 4)?);
    draw(vm, args, |g, target| {
        g.draw_image(target, &image, x, y, anchor)
    })
}
fn draw_region(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let source = payload::<ImageData>(vm, &args[1])?;
    if Rc::ptr_eq(&source, &context(vm, args)?.borrow().target) {
        return Err(illegal(vm));
    }
    let (sx, sy, w, h, transform) = (
        int(args, 2)?,
        int(args, 3)?,
        int(args, 4)?,
        int(args, 5)?,
        int(args, 6)?,
    );
    if w < 0 || h < 0 || !(0..=7).contains(&transform) {
        return Err(illegal(vm));
    }
    source
        .borrow()
        .check_region(sx, sy, w, h)
        .map_err(|e| gfx_error(vm, e))?;
    let (x, y, anchor) = (int(args, 7)?, int(args, 8)?, int(args, 9)?);
    ferrume_gfx::anchor_position(0, 0, i64::from(w), i64::from(h), None, anchor)
        .map_err(|e| gfx_error(vm, e))?;
    if w == 0 || h == 0 {
        return Ok(Value::Null);
    }
    let image = source
        .borrow()
        .region(sx, sy, w, h, transform)
        .map_err(|e| gfx_error(vm, e))?;
    draw(vm, args, |g, target| {
        g.draw_image(target, &image, x, y, anchor)
    })
}
fn draw_rgb(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let pixels = array(vm, &args[1], ArrayKind::Int)?;
    let (offset, scan, x, y, w, h, alpha) = (
        int(args, 2)?,
        int(args, 3)?,
        int(args, 4)?,
        int(args, 5)?,
        int(args, 6)?,
        int(args, 7)?,
        int(args, 8)? != 0,
    );
    if w <= 0 || h <= 0 {
        return Ok(Value::Null);
    }
    image::rgb_indices(vm, pixels.len(), offset, scan, w, h)?;
    let mut data = Image::new(w, h)
        .map_err(|e| gfx_error(vm, e))?
        .pixels()
        .to_vec();
    for row in 0..h {
        for column in 0..w {
            data[(row * w + column) as usize] =
                pixels[(i64::from(offset) + i64::from(row) * i64::from(scan) + i64::from(column))
                    as usize] as u32;
        }
    }
    let image = Image::from_argb(w, h, &data, alpha).map_err(|e| gfx_error(vm, e))?;
    draw(vm, args, |g, target| g.draw_image(target, &image, x, y, 0))
}
fn copy_area(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    if field(vm, &args[0], "$target") == Value::Null {
        return Err(java_error(vm, "java/lang/IllegalStateException"));
    }
    let context = context(vm, args)?;
    let context = context.borrow();
    let (tx, ty) = context.state.translation();
    let [x, y, w, h] = bounds(args)?;
    let (sx, sy) = (i64::from(x) + i64::from(tx), i64::from(y) + i64::from(ty));
    let (dx, dy, anchor) = (int(args, 5)?, int(args, 6)?, int(args, 7)?);
    if w < 0
        || h < 0
        || sx < 0
        || sy < 0
        || sx + i64::from(w) > i64::from(context.target.borrow().width())
        || sy + i64::from(h) > i64::from(context.target.borrow().height())
    {
        return Err(illegal(vm));
    }
    ferrume_gfx::anchor_position(0, 0, i64::from(w), i64::from(h), None, anchor)
        .map_err(|e| gfx_error(vm, e))?;
    if w == 0 || h == 0 {
        return Ok(Value::Null);
    }
    let image = context
        .target
        .borrow()
        .region(sx as i32, sy as i32, w, h, 0)
        .map_err(|e| gfx_error(vm, e))?;
    context
        .state
        .draw_image(&mut context.target.borrow_mut(), &image, dx, dy, anchor)
        .map_err(|e| gfx_error(vm, e))?;
    Ok(Value::Null)
}
