use super::*;
pub(super) const BOX: &str = "javax/microedition/lcdui/TextBox";
const FIELD: &str = "javax/microedition/lcdui/TextField";
const PASSWORD: i32 = 0x10000;
const LOCKED: i32 = 0x20000;
pub(super) fn register(vm: &mut Vm<'_>) {
    let constants = &[
        ("ANY", 0),
        ("EMAILADDR", 1),
        ("NUMERIC", 2),
        ("PHONENUMBER", 3),
        ("URL", 4),
        ("DECIMAL", 5),
        ("PASSWORD", PASSWORD),
        ("UNEDITABLE", LOCKED),
        ("SENSITIVE", 0x40000),
        ("NON_PREDICTIVE", 0x80000),
        ("INITIAL_CAPS_WORD", 0x100000),
        ("INITIAL_CAPS_SENTENCE", 0x200000),
        ("CONSTRAINT_MASK", 65535),
    ];
    for (class, parent) in [(BOX, SCREEN), (FIELD, ITEM)] {
        register_type(
            vm,
            class,
            parent,
            PUBLIC,
            constants,
            &[
                (
                    "<init>",
                    "(Ljava/lang/String;Ljava/lang/String;II)V",
                    init,
                    ACC_PUBLIC,
                ),
                (
                    "getString",
                    "()Ljava/lang/String;",
                    |vm, a| Ok(field(vm, &a[0], "$text")),
                    ACC_PUBLIC,
                ),
                ("setString", "(Ljava/lang/String;)V", set_string, ACC_PUBLIC),
                ("size", "()I", length, ACC_PUBLIC),
                ("getCaretPosition", "()I", length, ACC_PUBLIC),
                (
                    "getMaxSize",
                    "()I",
                    |vm, a| Ok(field(vm, &a[0], "$max")),
                    ACC_PUBLIC,
                ),
                ("setMaxSize", "(I)I", resize, ACC_PUBLIC),
                (
                    "getConstraints",
                    "()I",
                    |vm, a| Ok(field(vm, &a[0], "$constraints")),
                    ACC_PUBLIC,
                ),
                ("setConstraints", "(I)V", constraints, ACC_PUBLIC),
                ("insert", "(Ljava/lang/String;I)V", splice, ACC_PUBLIC),
                ("delete", "(II)V", splice, ACC_PUBLIC),
            ],
        );
    }
}
fn init(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    if int(a, 3)? <= 0 || int(a, 4)? & 65535 > 5 {
        return Err(illegal(vm));
    }
    let key = if vm.is_instance_of(&a[0], BOX) {
        "$title"
    } else {
        "$label"
    };
    set_field(vm, &a[0], key, a[1].clone());
    set_field(vm, &a[0], "$max", a[3].clone());
    set_field(vm, &a[0], "$constraints", a[4].clone());
    set_string(vm, &[a[0].clone(), a[2].clone()])
}
fn length(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    Ok(Value::Int(
        text(vm, &a[0], "$text").encode_utf16().count() as i32
    ))
}
fn valid(s: &str, c: i32) -> bool {
    let digits = s.strip_prefix('-').unwrap_or(s);
    match c & 65535 {
        2 => digits.bytes().all(|b| b.is_ascii_digit()),
        3 => s
            .chars()
            .all(|c| c.is_ascii_digit() || "+*#pw -()".contains(c)),
        5 => {
            digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                && digits.matches('.').count() <= 1
        }
        _ => true,
    }
}
fn write(vm: &mut Vm<'_>, o: &Value, s: String, user: bool) -> NativeResult {
    if s.encode_utf16().count() > number(vm, o, "$max") as usize
        || !valid(&s, number(vm, o, "$constraints"))
    {
        return if user {
            Ok(Value::Null)
        } else {
            Err(illegal(vm))
        };
    }
    let value = Value::Reference(vm.heap_mut().alloc_string(s)?);
    set_field(vm, o, "$text", value);
    refresh(vm, o)
}
fn set_string(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let s = if a[1] == Value::Null {
        String::new()
    } else {
        string(vm, &a[1])?
    };
    write(vm, &a[0], s, false)
}
fn splice(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let mut units: Vec<_> = text(vm, &a[0], "$text").encode_utf16().collect();
    if let Value::Int(start) = a[1] {
        let r = range(vm, units.len(), start, int(a, 2)?, true)?;
        units.drain(r);
    } else {
        let pos = (int(a, 2)?.max(0) as usize).min(units.len());
        units.splice(pos..pos, string(vm, &a[1])?.encode_utf16());
    }
    let result = String::from_utf16(&units).map_err(|_| illegal(vm))?;
    write(vm, &a[0], result, false)
}
fn resize(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let max = int(a, 1)?;
    if max <= 0 {
        return Err(illegal(vm));
    }
    let mut units: Vec<_> = text(vm, &a[0], "$text")
        .encode_utf16()
        .take(max as usize)
        .collect();
    if units.last().is_some_and(|u| (0xd800..=0xdbff).contains(u)) {
        units.pop();
    }
    write(vm, &a[0], String::from_utf16_lossy(&units), false)?;
    set_field(vm, &a[0], "$max", a[1].clone());
    Ok(a[1].clone())
}
fn constraints(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let c = int(a, 1)?;
    if c & 65535 > 5 {
        return Err(illegal(vm));
    }
    set_field(vm, &a[0], "$constraints", a[1].clone());
    if !valid(&text(vm, &a[0], "$text"), c) {
        return write(vm, &a[0], String::new(), false);
    }
    refresh(vm, &a[0])
}
pub(super) fn edit(vm: &mut Vm<'_>, o: &Value, key: i32) -> Result<(), InterpError> {
    if number(vm, o, "$constraints") & LOCKED == 0 {
        let mut s = text(vm, o, "$text");
        if key == -8 {
            s.pop();
        } else if let Some(c) = char::from_u32(key as u32) {
            s.push(c)
        }
        write(vm, o, s, true)?;
    }
    Ok(())
}
pub(super) fn visible(vm: &Vm<'_>, o: &Value) -> String {
    let s = text(vm, o, "$text");
    if number(vm, o, "$constraints") & PASSWORD != 0 {
        "*".repeat(s.chars().count())
    } else {
        s
    }
}
#[test]
fn numeric_password_limits_input_and_masks_only_display() {
    let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    super::super::register(&mut vm).unwrap();
    let o = vm.new_object(BOX).unwrap();
    init(
        &mut vm,
        &[
            o.clone(),
            Value::Null,
            Value::Null,
            Value::Int(2),
            Value::Int(PASSWORD | 2),
        ],
    )
    .unwrap();
    for k in [49, 65, 50, 51, -8] {
        edit(&mut vm, &o, k).unwrap()
    }
    assert_eq!(text(&vm, &o, "$text"), "1");
    assert_eq!(visible(&vm, &o), "*");
}
