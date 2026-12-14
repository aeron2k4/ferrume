use ferrume_core::{EventQueue, InputEvent};
use ferrume_jvm::classloader::{AppJar, ClassLoader};
use ferrume_jvm::interpreter::{HeapEntry, InvokeKindKind, Value, Vm};
use ferrume_midp::lcdui::DisplayHandle;
use ferrume_midp::{MidletDescriptor, MidletManager};
use std::path::Path;

#[allow(dead_code)]
#[path = "../../../samples/canvas/build.rs"]
mod sample;

fn field(vm: &Vm<'_>, o: &Value, name: &str) -> Value {
    let Some(HeapEntry::Object(obj)) = vm.heap().get(o.as_reference().unwrap().unwrap()) else {
        panic!("missing {name}")
    };
    obj.fields[name].clone()
}
fn get(vm: &mut Vm<'_>, o: &Value, name: &str, descriptor: &str) -> Value {
    let class = vm
        .heap()
        .class_name_of(o.as_reference().unwrap().unwrap())
        .unwrap();
    vm.invoke_virtual(
        &class,
        name,
        descriptor,
        o.clone(),
        vec![],
        InvokeKindKind::Virtual,
    )
    .unwrap()
}
fn string(vm: &mut Vm<'_>, o: &Value) -> String {
    let value = get(vm, o, "getString", "()Ljava/lang/String;");
    let Some(HeapEntry::String(s)) = vm.heap().get(value.as_reference().unwrap().unwrap()) else {
        panic!("expected string")
    };
    s.clone()
}
#[test]
fn java_commands_drive_form_list_editor_and_alert() {
    if std::process::Command::new("javac")
        .arg("-version")
        .output()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        eprintln!("javac missing");
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/screens-{}", std::process::id()));
    let jar = AppJar::open(sample::build_demo(&dir, "screens", "ScreensDemo", "Screens").unwrap())
        .unwrap();
    assert_eq!(jar.class_names().count(), 1);
    let mut manager =
        MidletManager::new(MidletDescriptor::from_sources(jar.manifest(), None).unwrap());
    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.set_application_jar_source(jar);
    let mut vm = Vm::new(&mut loader);
    manager.start(&mut vm).unwrap();
    let app = manager.instance().unwrap().clone();
    let display = DisplayHandle::from_vm(&vm).unwrap();
    let java_display = field(&vm, &app, "display");
    let pump = |vm: &mut Vm<'_>, keys: &[i32], expected: &str| {
        let mut events = EventQueue::new(32);
        for &k in keys {
            events.push(InputEvent::KeyPressed(k)).unwrap();
        }
        display.pump(vm, &mut events).unwrap();
        assert_eq!(
            get(
                vm,
                &java_display,
                "getCurrent",
                "()Ljavax/microedition/lcdui/Displayable;"
            ),
            field(vm, &app, expected),
            "{expected}"
        );
    };
    pump(&mut vm, &[], "form");
    assert_eq!(ferrume_midp::runtime_stats(&vm).frames, 1);
    pump(&mut vm, &[], "form");
    assert_eq!(ferrume_midp::runtime_stats(&vm).frames, 1);
    let mut tap = EventQueue::new(2);
    tap.push(InputEvent::PointerPressed { x: 15, y: 32 })
        .unwrap();
    display.pump(&mut vm, &mut tap).unwrap();
    assert!(display.accepts_text(&vm));
    let initial = display.framebuffer();
    assert_eq!(initial.pixel(90, 99), Some(0xff00aa66));
    assert_eq!(initial.pixel(100, 99), Some(0xffaaaaaa));
    let name = field(&vm, &app, "name");
    let color = field(&vm, &app, "color");
    let level = field(&vm, &app, "level");
    let day = field(&vm, &app, "day");
    let editor = field(&vm, &app, "editor");
    pump(&mut vm, &[65, 110, -2, -4, -2, -4, -2, -4], "form");
    assert_eq!(string(&mut vm, &name), "An");
    assert_eq!(
        get(&mut vm, &color, "getSelectedIndex", "()I"),
        Value::Int(1)
    );
    assert_eq!(get(&mut vm, &level, "getValue", "()I"), Value::Int(5));
    let date = get(&mut vm, &day, "getDate", "()Ljava/util/Date;");
    assert_eq!(get(&mut vm, &date, "getTime", "()J"), Value::Long(86400000));
    let form = display.framebuffer();
    assert_eq!(form.pixel(100, 99), Some(0xff00aa66));
    pump(&mut vm, &[-6], "list");
    vm.collect_garbage();
    pump(&mut vm, &[-2, -5], "editor");
    assert_eq!(string(&mut vm, &editor), "Welcome An");
    pump(&mut vm, &[-7], "list");
    let mut events = EventQueue::new(4);
    events
        .push(InputEvent::PointerPressed { x: 20, y: 30 })
        .unwrap();
    display.pump(&mut vm, &mut events).unwrap();
    assert_eq!(string(&mut vm, &editor), "Hello An");
    pump(&mut vm, &[33, -8, 63, -6], "saved");
    let saved = field(&vm, &app, "saved");
    assert_eq!(string(&mut vm, &saved), "Hello An?");
    assert_eq!(get(&mut vm, &saved, "getTimeout", "()I"), Value::Int(-2));
    vm.advance_virtual_time(10000);
    pump(&mut vm, &[], "saved");
    assert_eq!(display.framebuffer().pixel(220, 310), Some(0xff336699));
    pump(&mut vm, &[-5], "form");
    assert_eq!(display.framebuffer().pixel(100, 99), form.pixel(100, 99));
    manager.destroy(&mut vm, true).unwrap();
}
