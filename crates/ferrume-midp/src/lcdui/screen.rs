//! High-level screens keep Java references in traced heap fields, including callbacks.
use super::*;
pub(super) mod alert;
mod choice;
mod controls;
mod editor;
use display::refresh;
use ferrume_core::InputEvent;
use ferrume_jvm::classloader::classgen::ACC_INTERFACE;
use ferrume_jvm::interpreter::InvokeKindKind;

pub(super) const SCREEN: &str = "javax/microedition/lcdui/Screen";
const ITEM: &str = "javax/microedition/lcdui/Item";
const FORM: &str = "javax/microedition/lcdui/Form";
const COMMAND: &str = "javax/microedition/lcdui/Command";
const LISTENER: &str = "javax/microedition/lcdui/CommandListener";
const ACTION: &str = "(Ljavax/microedition/lcdui/Command;Ljavax/microedition/lcdui/Displayable;)V";
const PUBLIC: u16 = ACC_PUBLIC | ACC_SUPER;
const ROW: i32 = 26;

#[test]
fn form_owns_items_until_removed_and_repaints_focus() {
    use ferrume_jvm::classloader::ClassLoader;
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    let display = DisplayHandle::install(&mut vm, 120, 160).unwrap();
    let form = vm.new_object(FORM).unwrap();
    let title = Value::Reference(vm.heap_mut().alloc_string("Menu".into()).unwrap());
    for _ in 0..2 {
        append_string(&mut vm, &[form.clone(), title.clone()]).unwrap();
    }
    let first = item(&vm, &form, 0);
    assert!(append(&mut vm, &[form.clone(), first.clone()]).is_err());
    display::set_current(&mut vm, &[Value::Null, form.clone()]).unwrap();
    let mut events = ferrume_core::EventQueue::new(4);
    display.pump(&mut vm, &mut events).unwrap();
    assert_eq!(display.framebuffer().pixel(0, ROW), Some(0xff336699));
    events.push(InputEvent::KeyPressed(-2)).unwrap();
    display.pump(&mut vm, &mut events).unwrap();
    assert_eq!(display.framebuffer().pixel(0, ROW * 2), Some(0xff336699));
    delete(&mut vm, &[form.clone(), Value::Int(0)]).unwrap();
    assert_eq!(append(&mut vm, &[form, first]).unwrap(), Value::Int(1));
}
fn number(vm: &Vm<'_>, object: &Value, key: &str) -> i32 {
    field(vm, object, key).as_int().unwrap_or(0)
}
fn text(vm: &Vm<'_>, object: &Value, key: &str) -> String {
    string(vm, &field(vm, object, key)).unwrap_or_default()
}
fn label(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    Ok(field(vm, &a[0], "$label"))
}
fn set_label(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    set_field(vm, &a[0], "$label", a[1].clone());
    refresh(vm, &a[0])
}
fn size(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    Ok(Value::Int(number(vm, &a[0], "$size")))
}
fn check_index(vm: &mut Vm<'_>, o: &Value, i: i32) -> Result<(), InterpError> {
    if !(0..number(vm, o, "$size")).contains(&i) {
        return Err(java_error(vm, "java/lang/IndexOutOfBoundsException"));
    }
    Ok(())
}
pub(super) fn register(vm: &mut Vm<'_>) -> Result<(), InterpError> {
    editor::register(vm);
    controls::register(vm);
    register_type(
        vm,
        SCREEN,
        "javax/microedition/lcdui/Displayable",
        PUBLIC | ACC_ABSTRACT,
        &[],
        &[],
    );
    register_type(
        vm,
        ITEM,
        "java/lang/Object",
        PUBLIC | ACC_ABSTRACT,
        &[],
        &[
            ("getLabel", "()Ljava/lang/String;", label, ACC_PUBLIC),
            ("setLabel", "(Ljava/lang/String;)V", set_label, ACC_PUBLIC),
        ],
    );
    register_type(
        vm,
        LISTENER,
        "java/lang/Object",
        ACC_PUBLIC | ACC_ABSTRACT | ACC_INTERFACE,
        &[],
        &[("commandAction", ACTION, listener, ACC_PUBLIC | ACC_ABSTRACT)],
    );
    register_class(
        vm,
        COMMAND,
        &[
            ("SCREEN", 1),
            ("BACK", 2),
            ("CANCEL", 3),
            ("OK", 4),
            ("HELP", 5),
            ("STOP", 6),
            ("EXIT", 7),
            ("ITEM", 8),
        ],
        &[
            ("<init>", "(Ljava/lang/String;II)V", command, ACC_PUBLIC),
            (
                "<init>",
                "(Ljava/lang/String;Ljava/lang/String;II)V",
                command,
                ACC_PUBLIC,
            ),
            ("getLabel", "()Ljava/lang/String;", label, ACC_PUBLIC),
            (
                "getLongLabel",
                "()Ljava/lang/String;",
                |vm, a| Ok(field(vm, &a[0], "$long")),
                ACC_PUBLIC,
            ),
            (
                "getCommandType",
                "()I",
                |vm, a| Ok(field(vm, &a[0], "$type")),
                ACC_PUBLIC,
            ),
            (
                "getPriority",
                "()I",
                |vm, a| Ok(field(vm, &a[0], "$priority")),
                ACC_PUBLIC,
            ),
        ],
    );
    register_type(
        vm,
        FORM,
        SCREEN,
        PUBLIC,
        &[],
        &[
            ("<init>", "(Ljava/lang/String;)V", form, ACC_PUBLIC),
            (
                "<init>",
                "(Ljava/lang/String;[Ljavax/microedition/lcdui/Item;)V",
                form,
                ACC_PUBLIC,
            ),
            (
                "append",
                "(Ljavax/microedition/lcdui/Item;)I",
                append,
                ACC_PUBLIC,
            ),
            ("append", "(Ljava/lang/String;)I", append_string, ACC_PUBLIC),
            ("get", "(I)Ljavax/microedition/lcdui/Item;", get, ACC_PUBLIC),
            ("size", "()I", size, ACC_PUBLIC),
            ("delete", "(I)V", delete, ACC_PUBLIC),
            ("deleteAll", "()V", delete, ACC_PUBLIC),
        ],
    );
    choice::register(vm)?;
    alert::register(vm)
}
fn command_constant(
    vm: &mut Vm<'_>,
    class: &str,
    name: &str,
    label: &str,
    kind: i32,
) -> Result<(), InterpError> {
    let c = vm.new_object(COMMAND)?;
    let title = Value::Reference(vm.heap_mut().alloc_string(label.into())?);
    command(vm, &[c.clone(), title, Value::Int(kind), Value::Int(0)])?;
    vm.init_static_reference(class, name, c)
}
fn command(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    reference(&a[1])?;
    let n = a.len();
    if !(1..=8).contains(&int(a, n - 2)?) {
        return Err(illegal(vm));
    }
    set_field(vm, &a[0], "$label", a[1].clone());
    if n == 5 {
        set_field(vm, &a[0], "$long", a[2].clone())
    }
    set_field(vm, &a[0], "$type", a[n - 2].clone());
    set_field(vm, &a[0], "$priority", a[n - 1].clone());
    Ok(Value::Null)
}
pub(super) fn listener(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    set_field(vm, &a[0], "$listener", a[1].clone());
    Ok(Value::Null)
}
fn commands(vm: &Vm<'_>, o: &Value) -> Vec<Value> {
    (0..number(vm, o, "$commands"))
        .map(|i| field(vm, o, &format!("$cmd{i}")))
        .collect()
}
fn store_commands(vm: &mut Vm<'_>, o: &Value, commands: Vec<Value>) -> NativeResult {
    let n = commands.len();
    for (i, c) in commands.into_iter().enumerate() {
        set_field(vm, o, &format!("$cmd{i}"), c)
    }
    set_field(vm, o, &format!("$cmd{n}"), Value::Null);
    set_field(vm, o, "$commands", Value::Int(n as i32));
    refresh(vm, o)
}
pub(super) fn add_command(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    reference(&a[1])?;
    let mut list = commands(vm, &a[0]);
    if !list.contains(&a[1]) {
        list.push(a[1].clone());
        list.sort_by_key(|c| number(vm, c, "$priority"))
    }
    store_commands(vm, &a[0], list)
}
pub(super) fn remove_command(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let mut list = commands(vm, &a[0]);
    list.retain(|c| c != &a[1]);
    store_commands(vm, &a[0], list)
}
fn dispatch(vm: &mut Vm<'_>, o: &Value, c: Value) -> Result<(), InterpError> {
    let listener = field(vm, o, "$listener");
    if listener != Value::Null && c != Value::Null {
        vm.invoke_virtual(
            LISTENER,
            "commandAction",
            ACTION,
            listener,
            vec![c, o.clone()],
            InvokeKindKind::Virtual,
        )?;
    }
    Ok(())
}
fn elements(vm: &Vm<'_>, v: &Value) -> Result<Vec<Value>, InterpError> {
    match vm.heap().get(reference(v)?) {
        Some(HeapEntry::Array(a)) => Ok(a.elements.clone()),
        _ => Err(error("expected array")),
    }
}
fn form(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    set_field(vm, &a[0], "$title", a[1].clone());
    if a.len() == 3 {
        let items = elements(vm, &a[2])?;
        for (i, item) in items.iter().enumerate() {
            reference(item)?;
            if items[..i].contains(item) || field(vm, item, "$owner") != Value::Null {
                return Err(java_error(vm, "java/lang/IllegalStateException"));
            }
        }
        for item in items {
            append(vm, &[a[0].clone(), item])?;
        }
    }
    Ok(Value::Null)
}
fn item(vm: &Vm<'_>, form: &Value, i: i32) -> Value {
    field(vm, form, &format!("$item{i}"))
}
fn get(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let i = int(a, 1)?;
    check_index(vm, &a[0], i)?;
    Ok(item(vm, &a[0], i))
}
fn append_string(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    reference(&a[1])?;
    let entry = vm.new_object(ITEM)?;
    set_label(vm, &[entry.clone(), a[1].clone()])?;
    append(vm, &[a[0].clone(), entry])
}
fn append(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    reference(&a[1])?;
    if field(vm, &a[1], "$owner") != Value::Null {
        return Err(java_error(vm, "java/lang/IllegalStateException"));
    }
    let n = number(vm, &a[0], "$size");
    set_field(vm, &a[1], "$owner", a[0].clone());
    set_field(vm, &a[0], &format!("$item{n}"), a[1].clone());
    set_field(vm, &a[0], "$size", Value::Int(n + 1));
    refresh(vm, &a[0])?;
    Ok(Value::Int(n))
}
fn delete(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let o = &a[0];
    let n = number(vm, o, "$size");
    let (start, count) = if a.len() == 1 {
        (0, n)
    } else {
        let i = int(a, 1)?;
        check_index(vm, o, i)?;
        (i, 1)
    };
    for i in start..start + count {
        set_field(vm, &item(vm, o, i), "$owner", Value::Null)
    }
    for i in start..n {
        set_field(vm, o, &format!("$item{i}"), item(vm, o, i + count))
    }
    set_field(vm, o, "$size", Value::Int(n - count));
    set_field(vm, o, "$focus", Value::Int(0));
    refresh(vm, o)
}
fn viewport(vm: &Vm<'_>, o: &Value, height: i32) -> std::ops::Range<i32> {
    let rows = (height / ROW - 2).max(1);
    let first = (number(vm, o, "$focus") + 1 - rows).max(0);
    first..(first + rows).min(number(vm, o, "$size"))
}
pub(super) fn accepts_text(vm: &Vm<'_>, o: &Value) -> bool {
    vm.is_instance_of(o, editor::BOX)
        || (vm.is_instance_of(o, FORM)
            && field(vm, &item(vm, o, number(vm, o, "$focus")), "$constraints") != Value::Null)
}
pub(super) fn input(vm: &mut Vm<'_>, o: &Value, event: InputEvent) -> Result<(), InterpError> {
    let (w, h) = DisplayHandle::from_vm(vm).unwrap().size();
    if vm.is_instance_of(o, alert::ALERT) {
        match event {
            InputEvent::KeyPressed(-5 | -6 | -7 | -9) => alert::dismiss(
                vm,
                o,
                usize::from(matches!(event, InputEvent::KeyPressed(-7 | -9))),
            )?,
            InputEvent::PointerPressed { x, y } => {
                alert::dismiss(vm, o, usize::from(y >= h - ROW && x >= w / 2))?
            }
            _ => {}
        }
        return Ok(());
    }
    let key = match event {
        InputEvent::KeyRepeated(-7..=-5 | -9) => return Ok(()),
        InputEvent::KeyPressed(k) | InputEvent::KeyRepeated(k) => k,
        InputEvent::PointerPressed { x, y } if y >= h - ROW => {
            if x < w / 2 {
                -6
            } else {
                -7
            }
        }
        InputEvent::PointerPressed { x, y } if y >= ROW => {
            let visible = viewport(vm, o, h);
            let i = visible.start + y / ROW - 1;
            if !visible.contains(&i) {
                return Ok(());
            }
            set_field(vm, o, "$focus", Value::Int(i));
            if vm.is_instance_of(o, FORM) {
                let entry = item(vm, o, i);
                if number(vm, &entry, "$choice") == 0 {
                    controls::adjust(vm, &entry, x >= w / 2)?;
                    refresh(vm, o)?;
                    return Ok(());
                }
            }
            -5
        }
        _ => return Ok(()),
    };
    let focus = number(vm, o, "$focus");
    let entry = if vm.is_instance_of(o, editor::BOX) {
        o.clone()
    } else {
        item(vm, o, focus)
    };
    if field(vm, &entry, "$constraints") != Value::Null && (key >= 32 || key == -8) {
        return editor::edit(vm, &entry, key);
    }
    if choice::handle(vm, o, &entry, key)? {
        refresh(vm, o)?;
        return Ok(());
    }
    if matches!(key, -3 | -4) {
        controls::adjust(vm, &entry, key == -4)?;
    }
    let n = number(vm, o, "$size");
    if matches!(key, -2 | -1) && n > 0 {
        let next = (focus + if key == -1 { -1 } else { 1 }).rem_euclid(n);
        set_field(vm, o, "$focus", Value::Int(next));
    } else if matches!(key, -5 | -6 | -7 | -9) {
        let list = commands(vm, o);
        let index = if key == -9 {
            list.iter()
                .position(|c| matches!(number(vm, c, "$type"), 2 | 3 | 7))
                .unwrap_or(1)
        } else {
            usize::from(key == -7)
        };
        if let Some(c) = list.get(index) {
            dispatch(vm, o, c.clone())?;
        }
    }
    refresh(vm, o)?;
    Ok(())
}
fn line(
    g: &mut Graphics,
    image: &mut Image,
    s: &str,
    x: i32,
    y: i32,
    width: i32,
    highlight: bool,
) -> Result<(), InterpError> {
    g.color = if highlight { 0x336699 } else { 0xffffff };
    g.fill_rect(image, x, y, width, ROW);
    g.color = if highlight { 0xffffff } else { 0 };
    g.set_clip(x, y, width, ROW);
    let units: Vec<_> = s.encode_utf16().take(width.max(0) as usize).collect();
    g.draw_chars(image, &units, x + 4, y + 3, 0)
        .map_err(|_| error("screen text"))?;
    g.set_clip(0, 0, image.width(), image.height());
    Ok(())
}
pub(super) fn paint(vm: &mut Vm<'_>, o: &Value, image: &mut Image) -> Result<(), InterpError> {
    let (w, h) = (image.width(), image.height());
    let mut g = Graphics::new(w, h);
    g.color = 0xffffff;
    g.fill_rect(image, 0, 0, w, h);
    line(&mut g, image, &text(vm, o, "$title"), 0, 0, w, true)?;
    if vm.is_instance_of(o, alert::ALERT) {
        alert::paint(vm, o, &mut g, image)?;
    }
    if vm.is_instance_of(o, editor::BOX) {
        let cols = ((w - 4) / g.font.char_width(65)).max(1) as usize;
        let chars: Vec<_> = editor::visible(vm, o).chars().chain(['_']).collect();
        let rows = (h / ROW - 2).max(1) as usize;
        for (i, chunk) in chars
            .chunks(cols)
            .skip(chars.len().div_ceil(cols).saturating_sub(rows))
            .enumerate()
        {
            line(
                &mut g,
                image,
                &chunk.iter().collect::<String>(),
                0,
                (i as i32 + 1) * ROW,
                w,
                false,
            )?;
        }
    }
    for (row, i) in viewport(vm, o, h).enumerate() {
        let entry = item(vm, o, i);
        let mut caption = text(vm, &entry, "$label");
        choice::describe(vm, o, &entry, i, &mut caption);
        controls::describe(vm, &entry, &mut caption);
        if field(vm, &entry, "$constraints") != Value::Null {
            caption.push_str(": ");
            caption.push_str(&editor::visible(vm, &entry));
            if i == number(vm, o, "$focus") {
                caption.push('_')
            }
            let cols = ((w - 4) / g.font.char_width(65)).max(1) as usize;
            caption = caption
                .chars()
                .skip(caption.chars().count().saturating_sub(cols))
                .collect();
        }
        line(
            &mut g,
            image,
            &caption,
            0,
            (row as i32 + 1) * ROW,
            w,
            i == number(vm, o, "$focus"),
        )?;
        controls::bar(vm, &entry, &mut g, image, (row as i32 + 2) * ROW - 5);
    }
    for (i, c) in commands(vm, o).iter().take(2).enumerate() {
        line(
            &mut g,
            image,
            &text(vm, c, "$label"),
            i as i32 * w / 2,
            h - ROW,
            w / 2,
            true,
        )?;
    }
    Ok(())
}
