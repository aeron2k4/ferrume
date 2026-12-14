use super::*;
pub(crate) const ALERT: &str = "javax/microedition/lcdui/Alert";
const TYPE: &str = "javax/microedition/lcdui/AlertType";
const DEFAULT: i32 = 3000;
pub(super) fn register(vm: &mut Vm<'_>) -> Result<(), InterpError> {
    let kinds = ["INFO", "WARNING", "ERROR", "ALARM", "CONFIRMATION"];
    register_api(
        vm,
        TYPE,
        "java/lang/Object",
        PUBLIC,
        &[],
        kinds
            .iter()
            .map(|&k| (k, None, "Ljavax/microedition/lcdui/AlertType;")),
        &[(
            "playSound",
            "(Ljavax/microedition/lcdui/Display;)Z",
            |_, _| Ok(Value::Int(0)),
            ACC_PUBLIC,
        )],
    );
    register_api(
        vm,
        ALERT,
        SCREEN,
        PUBLIC,
        &[],
        [
            ("FOREVER", Some(-2), "I"),
            (
                "DISMISS_COMMAND",
                None,
                "Ljavax/microedition/lcdui/Command;",
            ),
        ]
        .into_iter(),
        &[
            ("<init>", "(Ljava/lang/String;)V", init, ACC_PUBLIC),
            (
                "<init>",
                "(Ljava/lang/String;Ljava/lang/String;Ljavax/microedition/lcdui/Image;Ljavax/microedition/lcdui/AlertType;)V",
                init,
                ACC_PUBLIC,
            ),
            (
                "getString",
                "()Ljava/lang/String;",
                |vm, a| Ok(field(vm, &a[0], "$text")),
                ACC_PUBLIC,
            ),
            (
                "setString",
                "(Ljava/lang/String;)V",
                |vm, a| update(vm, a, "$text"),
                ACC_PUBLIC,
            ),
            (
                "getImage",
                "()Ljavax/microedition/lcdui/Image;",
                |vm, a| Ok(field(vm, &a[0], "$image")),
                ACC_PUBLIC,
            ),
            (
                "setImage",
                "(Ljavax/microedition/lcdui/Image;)V",
                |vm, a| update(vm, a, "$image"),
                ACC_PUBLIC,
            ),
            (
                "getType",
                "()Ljavax/microedition/lcdui/AlertType;",
                |vm, a| Ok(field(vm, &a[0], "$type")),
                ACC_PUBLIC,
            ),
            (
                "setType",
                "(Ljavax/microedition/lcdui/AlertType;)V",
                |vm, a| update(vm, a, "$type"),
                ACC_PUBLIC,
            ),
            (
                "getDefaultTimeout",
                "()I",
                |_, _| Ok(Value::Int(DEFAULT)),
                ACC_PUBLIC,
            ),
            (
                "getTimeout",
                "()I",
                |vm, a| Ok(Value::Int(timeout(vm, &a[0]))),
                ACC_PUBLIC,
            ),
            ("setTimeout", "(I)V", set_timeout, ACC_PUBLIC),
        ],
    );
    for name in kinds {
        let value = vm.new_object(TYPE)?;
        vm.init_static_reference(TYPE, name, value)?;
    }
    command_constant(vm, ALERT, "DISMISS_COMMAND", "OK", 4)
}
fn init(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    for (key, value) in ["$title", "$text", "$image", "$type"]
        .into_iter()
        .zip(&a[1..])
    {
        set_field(vm, &a[0], key, value.clone())
    }
    set_field(vm, &a[0], "$timeout", Value::Int(DEFAULT));
    Ok(Value::Null)
}
fn update(vm: &mut Vm<'_>, a: &[Value], key: &str) -> NativeResult {
    set_field(vm, &a[0], key, a[1].clone());
    refresh(vm, &a[0])
}
fn timeout(vm: &Vm<'_>, o: &Value) -> i32 {
    if number(vm, o, "$commands") > 1 {
        -2
    } else {
        number(vm, o, "$timeout")
    }
}
fn set_timeout(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let t = int(a, 1)?;
    if t <= 0 && t != -2 {
        return Err(illegal(vm));
    }
    set_field(vm, &a[0], "$timeout", a[1].clone());
    start(vm, &a[0]);
    Ok(Value::Null)
}
pub(crate) fn start(vm: &mut Vm<'_>, o: &Value) {
    set_field(
        vm,
        o,
        "$started",
        Value::Long(vm.virtual_time_millis() as i64),
    )
}
pub(crate) fn expired(vm: &Vm<'_>, o: &Value) -> bool {
    if !vm.is_instance_of(o, ALERT) {
        return false;
    }
    let t = timeout(vm, o);
    let Ok(start) = field(vm, o, "$started").as_long() else {
        return false;
    };
    t > 0 && vm.virtual_time_millis().saturating_sub(start as u64) >= t as u64
}
pub(crate) fn dismiss(vm: &mut Vm<'_>, o: &Value, index: usize) -> Result<(), InterpError> {
    set_field(vm, o, "$started", Value::Null);
    if field(vm, o, "$listener") == Value::Null {
        let next = field(vm, o, "$return");
        display::set_current(vm, &[Value::Null, next])?;
        return Ok(());
    }
    let list = commands(vm, o);
    let c = list
        .get(index)
        .or_else(|| list.first())
        .unwrap_or(&vm.statics()[ALERT]["DISMISS_COMMAND"])
        .clone();
    dispatch(vm, o, c)
}
pub(super) fn paint(
    vm: &Vm<'_>,
    o: &Value,
    g: &mut Graphics,
    image: &mut Image,
) -> Result<(), InterpError> {
    let (w, h) = (image.width(), image.height());
    let mut y = ROW;
    let icon = field(vm, o, "$image");
    if icon != Value::Null {
        let data = payload::<ImageData>(vm, &icon)?;
        let src = data.borrow();
        g.draw_image(image, &src, 0, y, 0)
            .map_err(|_| error("alert image"))?;
        y += src.height();
    }
    let cols = ((w - 4) / g.font.char_width(65)).max(1) as usize;
    for paragraph in text(vm, o, "$text").split('\n') {
        for part in paragraph.chars().collect::<Vec<_>>().chunks(cols) {
            if y >= h - ROW {
                break;
            }
            line(g, image, &part.iter().collect::<String>(), 0, y, w, false)?;
            y += ROW;
        }
    }
    if number(vm, o, "$commands") == 0 {
        line(g, image, "OK", 0, h - ROW, w, true)?;
    }
    Ok(())
}
#[test]
fn alert_restores_previous_screen_once_after_virtual_timeout() {
    let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    let display = DisplayHandle::install(&mut vm, 120, 160).unwrap();
    let mut events = ferrume_core::EventQueue::new(4);
    let form = vm.new_object(FORM).unwrap();
    let alert = vm.new_object(ALERT).unwrap();
    init(&mut vm, &[alert.clone(), Value::Null]).unwrap();
    for screen in [&form, &alert] {
        display::set_current(&mut vm, &[Value::Null, screen.clone()]).unwrap();
        display.pump(&mut vm, &mut events).unwrap();
    }
    vm.advance_virtual_time(2999);
    display.pump(&mut vm, &mut events).unwrap();
    assert_eq!(field(&vm, &alert, "$return"), form);
    vm.advance_virtual_time(1);
    display.pump(&mut vm, &mut events).unwrap();
    assert_eq!(field(&vm, &alert, "$return"), Value::Null);
    assert_eq!(display.framebuffer().pixel(0, 150), Some(0xffffffff));
}
