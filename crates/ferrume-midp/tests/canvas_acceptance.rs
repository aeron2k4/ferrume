use std::path::Path;
use std::process::Command;

use ferrume_core::{EventQueue, InputEvent};
use ferrume_gfx::Image;
use ferrume_jvm::classloader::{AppJar, ClassLoader};
use ferrume_jvm::interpreter::{HeapEntry, Value, Vm};
use ferrume_midp::lcdui::DeviceProfile;
use ferrume_midp::{MidletDescriptor, MidletManager};

#[path = "../../../samples/canvas/build.rs"]
mod sample;

fn field(vm: &Vm<'_>, object: &Value, name: &str) -> Value {
    let reference = object.as_reference().unwrap().unwrap();
    let Some(HeapEntry::Object(object)) = vm.heap().get(reference) else {
        panic!("object missing")
    };
    object.fields[name].clone()
}

fn unchanged_outside(before: &Image, after: &Image, region: (i32, i32, i32, i32)) {
    let (left, top, right, bottom) = region;
    for y in 0..before.height() {
        for x in 0..before.width() {
            if x < left || x >= right || y < top || y >= bottom {
                assert_eq!(
                    before.pixel(x, y),
                    after.pixel(x, y),
                    "outside clip at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn real_canvas_jar_draws_shapes_text_images_and_receives_clipped_input() {
    match Command::new("javac").arg("-version").output() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("javac unavailable; skipping Canvas JAR acceptance");
            return;
        }
        result => assert!(result.unwrap().status.success(), "javac cannot run"),
    }
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../target/canvas-acceptance-{}",
        std::process::id()
    ));
    let jar_path = sample::build(&output).expect("compile actual Canvas sample");
    let jar = AppJar::open(jar_path).unwrap();
    assert!(!jar.class_names().any(|name| name.starts_with("javax/")));
    let descriptor = MidletDescriptor::from_sources(jar.manifest(), None).unwrap();
    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.set_application_jar_source(jar);
    let mut vm = Vm::new(&mut loader);
    let display = DeviceProfile::RESIZABLE.install(&mut vm).unwrap();
    let mut manager = MidletManager::new(descriptor);
    manager.start(&mut vm).unwrap();
    let mut events = EventQueue::new(32);
    display.pump(&mut vm, &mut events).unwrap();
    let canvas = field(&vm, manager.instance().unwrap(), "canvas");
    assert_eq!(field(&vm, &canvas, "paints"), Value::Int(1));
    assert_eq!(field(&vm, &canvas, "serialPaints"), Value::Int(1));
    let initial = display.framebuffer();
    assert_eq!(initial.pixel(20, 60), Some(0xffee5544));
    assert_eq!(initial.pixel(12, 48), Some(0xffffffff));
    assert_eq!(initial.pixel(40, 88), Some(0xff33cc88));
    assert_eq!(initial.pixel(116, 64), Some(0xff4488ee));
    assert_eq!(initial.pixel(146, 65), Some(0xff9944cc));
    assert_eq!(initial.pixel(145, 65), Some(0xffffffff));
    assert_eq!(initial.pixel(184, 64), Some(0xff101820));
    assert_eq!(initial.pixel(185, 65), Some(0xffffcc33));
    assert_eq!(initial.pixel(193, 65), Some(0xff33ccee));
    assert!(
        (12..36).any(|y| (12..132).any(|x| initial.pixel(x, y) == Some(0xffffffff))),
        "text must draw glyphs"
    );
    assert_eq!(initial.pixel(16, 288), Some(0xff33cc88));
    assert_eq!(initial.pixel(15, 288), Some(0xff101820));
    assert_eq!(initial.pixel(64, 304), Some(0xff101820));

    // Real Java override calls serviceRepaints, then resumes its key handler.
    for event in [
        InputEvent::KeyPressed(-4),
        InputEvent::KeyRepeated(-4),
        InputEvent::KeyReleased(-4),
    ] {
        events.push(event).unwrap();
    }
    display.pump(&mut vm, &mut events).unwrap();
    assert_eq!(field(&vm, &canvas, "lastKey"), Value::Int(-4));
    assert_eq!(field(&vm, &canvas, "markerX"), Value::Int(136));
    assert_eq!(field(&vm, &canvas, "repeats"), Value::Int(1));
    assert_eq!(field(&vm, &canvas, "releases"), Value::Int(1));
    let keyed = display.framebuffer();
    assert_eq!(keyed.pixel(136, 200), Some(0xffffcc33));
    assert_eq!(keyed.pixel(120, 200), Some(0xff101820));
    unchanged_outside(&initial, &keyed, (12, 120, 228, 280));

    for event in [
        InputEvent::PointerPressed { x: 64, y: 190 },
        InputEvent::PointerDragged { x: 80, y: 210 },
        InputEvent::PointerReleased { x: 88, y: 220 },
    ] {
        events.push(event).unwrap();
    }
    display.pump(&mut vm, &mut events).unwrap();
    assert_eq!(field(&vm, &canvas, "pointerEvents"), Value::Int(3));
    assert_eq!(field(&vm, &canvas, "markerX"), Value::Int(88));
    assert_eq!(field(&vm, &canvas, "markerY"), Value::Int(220));
    let pointed = display.framebuffer();
    assert_eq!(pointed.pixel(88, 220), Some(0xffffcc33));
    unchanged_outside(&keyed, &pointed, (12, 176, 228, 257));

    events.push(InputEvent::KeyPressed(42)).unwrap();
    display.pump(&mut vm, &mut events).unwrap();
    let clipped = display.framebuffer();
    unchanged_outside(&pointed, &clipped, (16, 288, 64, 304));
    for y in 288..304 {
        for x in 16..64 {
            assert_eq!(clipped.pixel(x, y), Some(0xffff44cc));
        }
    }
    let paints = field(&vm, &canvas, "paints").as_int().unwrap();
    events
        .push(InputEvent::Resize {
            width: 360,
            height: 400,
        })
        .unwrap();
    assert_eq!(display.size(), (240, 320));
    display.pump(&mut vm, &mut events).unwrap();
    assert_eq!(field(&vm, &canvas, "resizedWidth"), Value::Int(360));
    assert_eq!(field(&vm, &canvas, "resizedHeight"), Value::Int(400));
    assert_eq!(field(&vm, &canvas, "paintsAtResize"), Value::Int(paints));
    assert_eq!(field(&vm, &canvas, "paints"), Value::Int(paints + 1));
    assert_eq!(display.framebuffer().pixel(359, 399), Some(0xff101820));
    manager.destroy(&mut vm, true).unwrap();
    // Replace the VM's retained diagnostic frame, which still has destroyApp's `this`.
    vm.run_code("java/lang/Object", vec![0xb1], vec![], 0)
        .unwrap();
    vm.collect_garbage();
    assert!(
        vm.heap()
            .get(canvas.as_reference().unwrap().unwrap())
            .is_none(),
        "destroy must release Canvas roots"
    );
}
