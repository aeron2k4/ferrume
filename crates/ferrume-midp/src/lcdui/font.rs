use super::*;

pub(super) fn register(vm: &mut Vm<'_>) {
    const STATIC: u16 = ACC_PUBLIC | ACC_STATIC;
    register_class(
        vm,
        FONT,
        &[
            ("FACE_SYSTEM", 0),
            ("FACE_MONOSPACE", 32),
            ("FACE_PROPORTIONAL", 64),
            ("STYLE_PLAIN", 0),
            ("STYLE_BOLD", 1),
            ("STYLE_ITALIC", 2),
            ("STYLE_UNDERLINED", 4),
            ("SIZE_MEDIUM", 0),
            ("SIZE_SMALL", 8),
            ("SIZE_LARGE", 16),
            ("FONT_STATIC_TEXT", 0),
            ("FONT_INPUT_TEXT", 1),
        ],
        &[
            (
                "getDefaultFont",
                "()Ljavax/microedition/lcdui/Font;",
                get_default,
                STATIC,
            ),
            (
                "getFont",
                "(III)Ljavax/microedition/lcdui/Font;",
                get_font,
                STATIC,
            ),
            (
                "getFont",
                "(I)Ljavax/microedition/lcdui/Font;",
                get_specifier,
                STATIC,
            ),
            ("getFace", "()I", face, ACC_PUBLIC),
            ("getStyle", "()I", style, ACC_PUBLIC),
            ("getSize", "()I", size, ACC_PUBLIC),
            ("getHeight", "()I", height, ACC_PUBLIC),
            ("getBaselinePosition", "()I", baseline, ACC_PUBLIC),
            ("isPlain", "()Z", plain, ACC_PUBLIC),
            ("isBold", "()Z", bold, ACC_PUBLIC),
            ("isItalic", "()Z", italic, ACC_PUBLIC),
            ("isUnderlined", "()Z", underlined, ACC_PUBLIC),
            ("charWidth", "(C)I", char_width, ACC_PUBLIC),
            ("charsWidth", "([CII)I", chars_width, ACC_PUBLIC),
            (
                "stringWidth",
                "(Ljava/lang/String;)I",
                string_width,
                ACC_PUBLIC,
            ),
            (
                "substringWidth",
                "(Ljava/lang/String;II)I",
                substring_width,
                ACC_PUBLIC,
            ),
        ],
    );
}

pub(super) fn new_font(vm: &mut Vm<'_>, font: Font) -> NativeResult {
    let object = vm.new_object(FONT)?;
    vm.attach_native(reference(&object)?, font);
    Ok(object)
}

fn get_default(vm: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(default_font(vm))
}
fn get_font(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let font =
        Font::new(int(args, 0)?, int(args, 1)?, int(args, 2)?).map_err(|e| gfx_error(vm, e))?;
    new_font(vm, font)
}
fn get_specifier(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    if !matches!(int(args, 0)?, 0 | 1) {
        return Err(illegal(vm));
    }
    Ok(default_font(vm))
}
fn face(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(payload::<Font>(vm, &args[0])?.face()))
}
fn style(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(payload::<Font>(vm, &args[0])?.style()))
}
fn size(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(payload::<Font>(vm, &args[0])?.size()))
}
fn height(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(payload::<Font>(vm, &args[0])?.height()))
}
fn baseline(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(payload::<Font>(vm, &args[0])?.baseline()))
}
fn plain(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(
        payload::<Font>(vm, &args[0])?.style() == 0,
    )))
}
fn bold(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(
        payload::<Font>(vm, &args[0])?.style() & 1 != 0,
    )))
}
fn italic(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(
        payload::<Font>(vm, &args[0])?.style() & 2 != 0,
    )))
}
fn underlined(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(
        payload::<Font>(vm, &args[0])?.style() & 4 != 0,
    )))
}
fn char_width(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(
        payload::<Font>(vm, &args[0])?.char_width(int(args, 1)? as u16),
    ))
}
fn chars_width(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = text_range(vm, args, false, true, 1)?;
    Ok(Value::Int(
        payload::<Font>(vm, &args[0])?.chars_width(&text),
    ))
}
fn string_width(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = text_range(vm, args, true, false, 1)?;
    Ok(Value::Int(
        payload::<Font>(vm, &args[0])?.chars_width(&text),
    ))
}
fn substring_width(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = text_range(vm, args, true, true, 1)?;
    Ok(Value::Int(
        payload::<Font>(vm, &args[0])?.chars_width(&text),
    ))
}
