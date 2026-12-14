use super::*;
const CHOICE: &str = "javax/microedition/lcdui/Choice";
const GROUP: &str = "javax/microedition/lcdui/ChoiceGroup";
const LIST: &str = "javax/microedition/lcdui/List";
const MULTIPLE: i32 = 2;
const IMPLICIT: i32 = 3;
pub(super) fn register(vm: &mut Vm<'_>) -> Result<(), InterpError> {
    let mut methods: Vec<Binding> = vec![
        ("size", "()I", size, ACC_PUBLIC),
        (
            "append",
            "(Ljava/lang/String;Ljavax/microedition/lcdui/Image;)I",
            append,
            ACC_PUBLIC,
        ),
        ("getString", "(I)Ljava/lang/String;", get_string, ACC_PUBLIC),
        (
            "getImage",
            "(I)Ljavax/microedition/lcdui/Image;",
            get_image,
            ACC_PUBLIC,
        ),
        ("getSelectedIndex", "()I", index, ACC_PUBLIC),
        ("setSelectedIndex", "(IZ)V", select, ACC_PUBLIC),
        ("isSelected", "(I)Z", selected, ACC_PUBLIC),
        ("getSelectedFlags", "([Z)I", get_flags, ACC_PUBLIC),
        ("setSelectedFlags", "([Z)V", set_flags, ACC_PUBLIC),
        ("delete", "(I)V", remove, ACC_PUBLIC),
        ("deleteAll", "()V", remove, ACC_PUBLIC),
    ];
    let declarations: Vec<_> = methods
        .iter()
        .map(|&(n, d, f, flags)| (n, d, f, flags | ACC_ABSTRACT))
        .collect();
    register_type(
        vm,
        CHOICE,
        "java/lang/Object",
        ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT,
        &[
            ("EXCLUSIVE", 1),
            ("MULTIPLE", 2),
            ("IMPLICIT", 3),
            ("POPUP", 4),
        ],
        &declarations,
    );
    methods.extend_from_slice(&[
        ("<init>", "(Ljava/lang/String;I)V", init, ACC_PUBLIC),
        (
            "<init>",
            "(Ljava/lang/String;I[Ljava/lang/String;[Ljavax/microedition/lcdui/Image;)V",
            init,
            ACC_PUBLIC,
        ),
    ]);
    register_api(
        vm,
        GROUP,
        ITEM,
        PUBLIC,
        &[CHOICE],
        std::iter::empty(),
        &methods,
    );
    methods.push((
        "setSelectCommand",
        "(Ljavax/microedition/lcdui/Command;)V",
        |vm, a| {
            set_field(vm, &a[0], "$select", a[1].clone());
            refresh(vm, &a[0])
        },
        ACC_PUBLIC,
    ));
    register_api(
        vm,
        LIST,
        SCREEN,
        PUBLIC,
        &[CHOICE],
        std::iter::once(("SELECT_COMMAND", None, "Ljavax/microedition/lcdui/Command;")),
        &methods,
    );
    command_constant(vm, LIST, "SELECT_COMMAND", "Select", 8)
}
fn init(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let o = &a[0];
    let list = vm.is_instance_of(o, LIST);
    let mode = int(a, 2)?;
    if !matches!(mode, 1 | 2) && mode != if list { IMPLICIT } else { 4 } {
        return Err(illegal(vm));
    }
    set_field(vm, o, if list { "$title" } else { "$label" }, a[1].clone());
    set_field(vm, o, "$choice", a[2].clone());
    if mode == IMPLICIT {
        set_field(
            vm,
            o,
            "$select",
            vm.statics()[LIST]["SELECT_COMMAND"].clone(),
        )
    }
    if a.len() == 5 {
        let labels = elements(vm, &a[3])?;
        let images = if a[4] == Value::Null {
            vec![Value::Null; labels.len()]
        } else {
            elements(vm, &a[4])?
        };
        if labels.len() != images.len() {
            return Err(illegal(vm));
        }
        for (label, image) in labels.into_iter().zip(images) {
            append(vm, &[o.clone(), label, image])?;
        }
    }
    Ok(Value::Null)
}
fn append(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    reference(&a[1])?;
    let o = &a[0];
    let i = number(vm, o, "$size");
    set_field(vm, o, &format!("$option{i}"), a[1].clone());
    set_field(vm, o, &format!("$image{i}"), a[2].clone());
    set_field(vm, o, "$size", Value::Int(i + 1));
    refresh(vm, o)?;
    Ok(Value::Int(i))
}
fn remove(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let o = &a[0];
    let n = number(vm, o, "$size");
    let (start, count) = if a.len() == 1 {
        (0, n)
    } else {
        let i = int(a, 1)?;
        check_index(vm, o, i)?;
        (i, 1)
    };
    for i in start..n {
        for prefix in ["$option", "$image", "$checked"] {
            set_field(
                vm,
                o,
                &format!("{prefix}{i}"),
                field(vm, o, &format!("{prefix}{}", i + count)),
            )
        }
    }
    for key in ["$focus", "$selected"] {
        let old = number(vm, o, key);
        let new = (old - i32::from(old > start)).min(n - count - 1).max(0);
        set_field(vm, o, key, Value::Int(new))
    }
    set_field(vm, o, "$size", Value::Int(n - count));
    refresh(vm, o)
}
fn get_string(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let i = int(a, 1)?;
    check_index(vm, &a[0], i)?;
    Ok(field(vm, &a[0], &format!("$option{i}")))
}
fn get_image(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let i = int(a, 1)?;
    check_index(vm, &a[0], i)?;
    Ok(field(vm, &a[0], &format!("$image{i}")))
}
fn index(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let o = &a[0];
    Ok(Value::Int(
        if number(vm, o, "$choice") == MULTIPLE || number(vm, o, "$size") == 0 {
            -1
        } else {
            number(vm, o, "$selected")
        },
    ))
}
fn checked(vm: &Vm<'_>, o: &Value, i: i32) -> bool {
    if number(vm, o, "$choice") == MULTIPLE {
        number(vm, o, &format!("$checked{i}")) != 0
    } else {
        number(vm, o, "$selected") == i
    }
}
fn selected(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let i = int(a, 1)?;
    check_index(vm, &a[0], i)?;
    Ok(Value::Int(i32::from(checked(vm, &a[0], i))))
}
fn select(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let o = &a[0];
    let i = int(a, 1)?;
    check_index(vm, o, i)?;
    if number(vm, o, "$choice") == MULTIPLE {
        set_field(vm, o, &format!("$checked{i}"), a[2].clone())
    } else if int(a, 2)? != 0 {
        set_field(vm, o, "$selected", a[1].clone());
        set_field(vm, o, "$focus", a[1].clone())
    }
    refresh(vm, o)
}
fn get_flags(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let n = number(vm, &a[0], "$size");
    let flags: Vec<_> = (0..n).map(|i| checked(vm, &a[0], i)).collect();
    let Some(HeapEntry::Array(out)) = vm.heap_mut().get_mut(reference(&a[1])?) else {
        return Err(illegal(vm));
    };
    if out.elements.len() < flags.len() {
        return Err(illegal(vm));
    }
    out.elements.fill(Value::Int(0));
    let mut count = 0;
    for (slot, b) in out.elements.iter_mut().zip(flags) {
        *slot = Value::Int(i32::from(b));
        count += i32::from(b)
    }
    Ok(Value::Int(count))
}
fn set_flags(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let flags = elements(vm, &a[1])?;
    let n = number(vm, &a[0], "$size") as usize;
    if flags.len() < n {
        return Err(illegal(vm));
    }
    if number(vm, &a[0], "$choice") == MULTIPLE {
        for (i, v) in flags.into_iter().take(n).enumerate() {
            set_field(vm, &a[0], &format!("$checked{i}"), v)
        }
    } else if n > 0 {
        let i = flags[..n]
            .iter()
            .position(|v| v != &Value::Int(0))
            .unwrap_or(0);
        return select(vm, &[a[0].clone(), Value::Int(i as i32), Value::Int(1)]);
    }
    refresh(vm, &a[0])
}
pub(super) fn handle(
    vm: &mut Vm<'_>,
    o: &Value,
    entry: &Value,
    key: i32,
) -> Result<bool, InterpError> {
    let list = vm.is_instance_of(o, LIST);
    let target = if list { o } else { entry };
    let mode = number(vm, target, "$choice");
    let n = number(vm, target, "$size");
    if mode == 0 || n == 0 {
        return Ok(false);
    }
    let focus = number(vm, target, "$focus");
    let step = if list {
        matches!(key, -1 | -2)
    } else {
        matches!(key, -3 | -4) || key == -5 && mode != MULTIPLE
    };
    if step {
        let next = (focus + if matches!(key, -1 | -3) { -1 } else { 1 }).rem_euclid(n);
        set_field(vm, target, "$focus", Value::Int(next));
        if mode == IMPLICIT || !list && mode != MULTIPLE {
            set_field(vm, target, "$selected", Value::Int(next))
        }
    } else if key == -5 {
        if mode == IMPLICIT {
            set_field(vm, o, "$selected", Value::Int(focus));
            dispatch(vm, o, field(vm, o, "$select"))?;
        } else {
            let value = i32::from(!checked(vm, target, focus));
            select(vm, &[target.clone(), Value::Int(focus), Value::Int(value)])?;
        }
    } else {
        return Ok(false);
    }
    Ok(true)
}
pub(super) fn describe(vm: &Vm<'_>, o: &Value, entry: &Value, i: i32, s: &mut String) {
    let (target, index) = if vm.is_instance_of(o, LIST) {
        (o, i)
    } else if vm.is_instance_of(entry, GROUP) {
        s.push_str(": ");
        (entry, number(vm, entry, "$focus"))
    } else {
        return;
    };
    if number(vm, target, "$size") == 0 {
        return;
    }
    if number(vm, target, "$choice") != IMPLICIT {
        s.push_str(if checked(vm, target, index) {
            "[x] "
        } else {
            "[ ] "
        })
    }
    s.push_str(&text(vm, target, &format!("$option{index}")));
}
#[test]
fn implicit_selection_tracks_focus_and_keeps_command_identity() {
    let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    super::super::register(&mut vm).unwrap();
    let list = vm.new_object(LIST).unwrap();
    init(&mut vm, &[list.clone(), Value::Null, Value::Int(IMPLICIT)]).unwrap();
    for s in ["A", "B"] {
        let label = Value::Reference(vm.heap_mut().alloc_string(s.into()).unwrap());
        append(&mut vm, &[list.clone(), label, Value::Null]).unwrap();
    }
    handle(&mut vm, &list, &Value::Null, -2).unwrap();
    assert_eq!(
        index(&mut vm, std::slice::from_ref(&list)).unwrap(),
        Value::Int(1)
    );
    assert_eq!(
        field(&vm, &list, "$select"),
        vm.statics()[LIST]["SELECT_COMMAND"]
    );
    remove(&mut vm, &[list.clone(), Value::Int(1)]).unwrap();
    assert_eq!(index(&mut vm, &[list]).unwrap(), Value::Int(0));
}
