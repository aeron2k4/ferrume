use std::cell::RefCell;
use std::rc::Rc;

use ferrume_core::{EventQueue, InputEvent};
use ferrume_jvm::classloader::ClassLoader;
use ferrume_jvm::classloader::classgen::{
    ACC_NATIVE, ACC_PUBLIC, ACC_SUPER, ClassMethod, emit_class_with_methods,
};
use ferrume_jvm::interpreter::{HeapEntry, InterpError, InvokeKindKind, NativeFn, Value, Vm};
use ferrume_midp::lcdui::DisplayHandle;

const DISPLAY: &str = "javax/microedition/lcdui/Display";
const CANVAS: &str = "javax/microedition/lcdui/Canvas";
const GRAPHICS: &str = "javax/microedition/lcdui/Graphics";
type ResultValue = Result<Value, InterpError>;

#[derive(Default)]
struct Probe {
    log: Vec<String>,
    color: i32,
    synchronous: bool,
}
type SharedProbe = Rc<RefCell<Probe>>;

fn call(
    vm: &mut Vm<'_>,
    class: &str,
    object: &Value,
    name: &str,
    descriptor: &str,
    args: Vec<Value>,
) -> ResultValue {
    vm.invoke_virtual(
        class,
        name,
        descriptor,
        object.clone(),
        args,
        InvokeKindKind::Virtual,
    )
}
fn ints(values: &[i32]) -> Vec<Value> {
    values.iter().copied().map(Value::Int).collect()
}
fn log(vm: &Vm<'_>, entry: String) {
    vm.native_state::<SharedProbe>()
        .unwrap()
        .borrow_mut()
        .log
        .push(entry);
}
fn size(vm: &mut Vm<'_>, args: &[Value]) -> ResultValue {
    log(
        vm,
        format!(
            "size:{}x{}",
            args[1].as_int().unwrap(),
            args[2].as_int().unwrap()
        ),
    );
    Ok(Value::Null)
}
fn show(vm: &mut Vm<'_>, _: &[Value]) -> ResultValue {
    vm.collect_garbage();
    log(vm, "show".into());
    Ok(Value::Null)
}
fn hide(vm: &mut Vm<'_>, _: &[Value]) -> ResultValue {
    log(vm, "hide".into());
    Ok(Value::Null)
}
fn paint(vm: &mut Vm<'_>, args: &[Value]) -> ResultValue {
    log(vm, "paint".into());
    assert_eq!(
        call(vm, GRAPHICS, &args[1], "getColor", "()I", vec![])?,
        Value::Int(0)
    );
    assert_eq!(
        call(vm, GRAPHICS, &args[1], "getTranslateX", "()I", vec![])?,
        Value::Int(0)
    );
    let reference = args[0].as_reference().unwrap().unwrap();
    if let Some(HeapEntry::Object(object)) = vm.heap_mut().get_mut(reference) {
        object
            .fields
            .insert("savedGraphics".into(), args[1].clone());
    }
    let color = vm.native_state::<SharedProbe>().unwrap().borrow().color;
    call(vm, GRAPHICS, &args[1], "setColor", "(I)V", ints(&[color]))?;
    // Expanding the application clip must not expand the system repaint clip.
    call(
        vm,
        GRAPHICS,
        &args[1],
        "setClip",
        "(IIII)V",
        ints(&[0, 0, i32::MAX, i32::MAX]),
    )?;
    call(
        vm,
        GRAPHICS,
        &args[1],
        "fillRect",
        "(IIII)V",
        ints(&[0, 0, i32::MAX, i32::MAX]),
    )
}
fn pressed(vm: &mut Vm<'_>, args: &[Value]) -> ResultValue {
    log(vm, format!("pressed:{}", args[1].as_int().unwrap()));
    if vm
        .native_state::<SharedProbe>()
        .unwrap()
        .borrow()
        .synchronous
    {
        call(
            vm,
            CANVAS,
            &args[0],
            "repaint",
            "(IIII)V",
            ints(&[4, 5, 6, 7]),
        )?;
        call(vm, CANVAS, &args[0], "serviceRepaints", "()V", vec![])?;
        log(vm, "serviced".into());
    }
    Ok(Value::Null)
}
fn repeated(vm: &mut Vm<'_>, args: &[Value]) -> ResultValue {
    log(vm, format!("repeated:{}", args[1].as_int().unwrap()));
    Ok(Value::Null)
}
fn released(vm: &mut Vm<'_>, args: &[Value]) -> ResultValue {
    log(vm, format!("released:{}", args[1].as_int().unwrap()));
    Ok(Value::Null)
}
fn pointer_down(vm: &mut Vm<'_>, args: &[Value]) -> ResultValue {
    log(
        vm,
        format!(
            "down:{},{}",
            args[1].as_int().unwrap(),
            args[2].as_int().unwrap()
        ),
    );
    Ok(Value::Null)
}
fn pointer_move(vm: &mut Vm<'_>, args: &[Value]) -> ResultValue {
    log(
        vm,
        format!(
            "move:{},{}",
            args[1].as_int().unwrap(),
            args[2].as_int().unwrap()
        ),
    );
    Ok(Value::Null)
}
fn pointer_up(vm: &mut Vm<'_>, args: &[Value]) -> ResultValue {
    log(
        vm,
        format!(
            "up:{},{}",
            args[1].as_int().unwrap(),
            args[2].as_int().unwrap()
        ),
    );
    Ok(Value::Null)
}
fn run(vm: &mut Vm<'_>, _: &[Value]) -> ResultValue {
    log(vm, "run".into());
    Ok(Value::Null)
}

fn install(vm: &mut Vm<'_>) -> (DisplayHandle, Value, SharedProbe) {
    ferrume_jvm::interpreter::native::register_minimal_natives(vm);
    let handle = DisplayHandle::install(vm, 24, 24).unwrap();
    let methods: &[(&str, &str, NativeFn)] = &[
        ("sizeChanged", "(II)V", size),
        ("showNotify", "()V", show),
        ("hideNotify", "()V", hide),
        ("paint", "(Ljavax/microedition/lcdui/Graphics;)V", paint),
        ("keyPressed", "(I)V", pressed),
        ("keyRepeated", "(I)V", repeated),
        ("keyReleased", "(I)V", released),
        ("pointerPressed", "(II)V", pointer_down),
        ("pointerDragged", "(II)V", pointer_move),
        ("pointerReleased", "(II)V", pointer_up),
        ("run", "()V", run),
    ];
    let declarations = methods
        .iter()
        .map(|(name, descriptor, _)| ClassMethod {
            name: (*name).into(),
            descriptor: (*descriptor).into(),
            access_flags: ACC_PUBLIC | ACC_NATIVE,
            code: None,
        })
        .collect::<Vec<_>>();
    vm.loader_mut().insert_system_class(
        "TestCanvas",
        emit_class_with_methods(
            "TestCanvas",
            Some(CANVAS),
            ACC_PUBLIC | ACC_SUPER,
            &[],
            &declarations,
        ),
    );
    for &(name, descriptor, function) in methods {
        vm.register_native("TestCanvas", name, descriptor, function);
    }
    let probe = Rc::new(RefCell::new(Probe {
        color: 0x123456,
        ..Probe::default()
    }));
    vm.set_native_state(probe.clone());
    let owner = vm.new_object("javax/microedition/midlet/MIDlet").unwrap();
    let display = vm
        .invoke_static(
            DISPLAY,
            "getDisplay",
            "(Ljavax/microedition/midlet/MIDlet;)Ljavax/microedition/lcdui/Display;",
            vec![owner],
        )
        .unwrap();
    (handle, display, probe)
}
fn current(vm: &mut Vm<'_>, display: &Value) -> Value {
    call(
        vm,
        DISPLAY,
        display,
        "getCurrent",
        "()Ljavax/microedition/lcdui/Displayable;",
        vec![],
    )
    .unwrap()
}
fn select(vm: &mut Vm<'_>, display: &Value, canvas: &Value) {
    call(
        vm,
        DISPLAY,
        display,
        "setCurrent",
        "(Ljavax/microedition/lcdui/Displayable;)V",
        vec![canvas.clone()],
    )
    .unwrap();
}

#[test]
fn runtime_stats_track_gc_and_only_completed_paints() {
    use ferrume_midp::runtime_stats;

    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    vm.set_heap_capacity(4096);
    let initial = runtime_stats(&vm);
    assert_eq!(initial.heap_capacity, 4096);
    assert_eq!(initial.frames, 0);
    assert!(DisplayHandle::from_vm(&vm).is_none());

    let (handle, display, _) = install(&mut vm);
    let canvas = vm.new_object("TestCanvas").unwrap();
    select(&mut vm, &display, &canvas);
    assert!(runtime_stats(&vm).heap_live > initial.heap_live);
    assert_eq!(runtime_stats(&vm).frames, 0);
    let mut queue = EventQueue::new(1);
    handle.pump(&mut vm, &mut queue).unwrap();
    handle.pump(&mut vm, &mut queue).unwrap();
    handle.resize(&mut vm, 32, 32).unwrap();
    assert_eq!(runtime_stats(&vm).frames, 1);
    vm.new_object("TestCanvas").unwrap();
    let before = runtime_stats(&vm);
    vm.collect_garbage();
    let after = runtime_stats(&vm);
    assert_eq!(after.gc_count, before.gc_count + 1);
    assert!(after.swept_total > before.swept_total);
    assert_eq!(after.heap_live, vm.heap().live());
}

#[test]
fn deferred_screen_switches_notify_size_show_hide_and_deliver_fifo_input() {
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    let (handle, display, probe) = install(&mut vm);
    let first = vm.new_object("TestCanvas").unwrap();
    let second = vm.new_object("TestCanvas").unwrap();
    vm.retain_external_root(&first);
    select(&mut vm, &display, &first);
    select(&mut vm, &display, &second);
    assert_eq!(current(&mut vm, &display), Value::Null);
    let mut queue = EventQueue::new(16);
    handle.pump(&mut vm, &mut queue).unwrap();
    assert_eq!(current(&mut vm, &display), second);
    assert_eq!(probe.borrow().log, ["size:24x24", "show", "paint"]);
    for event in [
        InputEvent::KeyPressed(50),
        InputEvent::KeyRepeated(50),
        InputEvent::KeyReleased(50),
        InputEvent::PointerPressed { x: 2, y: 3 },
        InputEvent::PointerDragged { x: 5, y: 6 },
        InputEvent::PointerReleased { x: 7, y: 8 },
    ] {
        queue.push(event).unwrap();
    }
    handle.pump(&mut vm, &mut queue).unwrap();
    assert_eq!(
        &probe.borrow().log[3..],
        [
            "pressed:50",
            "repeated:50",
            "released:50",
            "down:2,3",
            "move:5,6",
            "up:7,8"
        ]
    );
    probe.borrow_mut().log.clear();
    select(&mut vm, &display, &first);
    handle.pump(&mut vm, &mut queue).unwrap();
    assert_eq!(probe.borrow().log, ["hide", "size:24x24", "show", "paint"]);
    probe.borrow_mut().log.clear();
    select(&mut vm, &display, &Value::Null);
    select(&mut vm, &display, &first);
    handle.pump(&mut vm, &mut queue).unwrap();
    assert_eq!(current(&mut vm, &display), first);
    assert!(probe.borrow().log.is_empty());
    handle.resize(&mut vm, 32, 18).unwrap();
    handle.pump(&mut vm, &mut queue).unwrap();
    assert_eq!(probe.borrow().log, ["size:32x18", "paint"]);
}

#[test]
fn profile_controls_queued_resize_and_device_keys() {
    use ferrume_midp::lcdui::DeviceProfile;
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    let (handle, display, probe) = install(&mut vm);
    let canvas = vm.new_object("TestCanvas").unwrap();
    select(&mut vm, &display, &canvas);
    let mut queue = EventQueue::new(4);
    let resize = InputEvent::Resize {
        width: 32,
        height: 18,
    };
    queue.push(resize).unwrap();
    handle.pump(&mut vm, &mut queue).unwrap();
    assert_eq!(handle.size(), (24, 24));
    DeviceProfile {
        width: 24,
        height: 24,
        heap_slots: 4096,
        keys: [-11, -12, -13, -14, -15],
        ..DeviceProfile::RESIZABLE
    }
    .install(&mut vm)
    .unwrap();
    assert_eq!(vm.heap_capacity(), 4096);
    assert_eq!(
        call(
            &mut vm,
            CANVAS,
            &canvas,
            "getGameAction",
            "(I)I",
            ints(&[-15])
        )
        .unwrap(),
        Value::Int(8)
    );
    probe.borrow_mut().log.clear();
    for event in [
        InputEvent::KeyPressed(-15),
        resize,
        resize,
        InputEvent::KeyPressed(-11),
    ] {
        queue.push(event).unwrap();
    }
    assert_eq!(handle.size(), (24, 24));
    handle.pump(&mut vm, &mut queue).unwrap();
    assert_eq!(
        probe.borrow().log,
        ["pressed:-15", "size:32x18", "pressed:-11", "paint"]
    );
    assert_eq!(handle.size(), (32, 18));
    assert_eq!(handle.framebuffer().pixels().len(), 32 * 18);
}

#[test]
fn synchronous_repaint_preserves_system_clip_and_serial_runs_after_paint() {
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    let (handle, display, probe) = install(&mut vm);
    let canvas = vm.new_object("TestCanvas").unwrap();
    select(&mut vm, &display, &canvas);
    let mut queue = EventQueue::new(8);
    handle.pump(&mut vm, &mut queue).unwrap();
    probe.borrow_mut().log.clear();
    probe.borrow_mut().color = 0xabcdef;
    probe.borrow_mut().synchronous = true;
    queue.push(InputEvent::KeyPressed(-5)).unwrap();
    call(
        &mut vm,
        DISPLAY,
        &display,
        "callSerially",
        "(Ljava/lang/Runnable;)V",
        vec![canvas.clone()],
    )
    .unwrap();
    handle.pump(&mut vm, &mut queue).unwrap();
    assert_eq!(
        probe.borrow().log,
        ["pressed:-5", "paint", "serviced", "run"]
    );
    let image = handle.framebuffer();
    for y in 0..24 {
        for x in 0..24 {
            assert_eq!(
                image.pixel(x, y),
                Some(if (4..10).contains(&x) && (5..12).contains(&y) {
                    0xffabcdef
                } else {
                    0xff123456
                })
            );
        }
    }
    let Some(HeapEntry::Object(object)) = vm.heap().get(canvas.as_reference().unwrap().unwrap())
    else {
        panic!("canvas missing")
    };
    let cached = object.fields["savedGraphics"].clone();
    assert!(matches!(
        call(
            &mut vm,
            GRAPHICS,
            &cached,
            "fillRect",
            "(IIII)V",
            ints(&[0, 0, 24, 24])
        ),
        Err(InterpError::Java(_))
    ));
    for action in [1, 2, 5, 6, 8, 9, 10, 11, 12] {
        let key = call(
            &mut vm,
            CANVAS,
            &canvas,
            "getKeyCode",
            "(I)I",
            ints(&[action]),
        )
        .unwrap();
        assert_eq!(
            call(&mut vm, CANVAS, &canvas, "getGameAction", "(I)I", vec![key]).unwrap(),
            Value::Int(action)
        );
    }
}
