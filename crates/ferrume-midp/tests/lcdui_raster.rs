use ferrume_jvm::classloader::{AppJar, ClassLoader};
use ferrume_jvm::interpreter::{ArrayKind, HeapEntry, InterpError, InvokeKindKind, Value, Vm};
use ferrume_midp::lcdui;

const IMAGE: &str = "javax/microedition/lcdui/Image";
const GRAPHICS: &str = "javax/microedition/lcdui/Graphics";
const FONT: &str = "javax/microedition/lcdui/Font";

fn call(
    vm: &mut Vm<'_>,
    class: &str,
    object: &Value,
    name: &str,
    descriptor: &str,
    args: Vec<Value>,
) -> Value {
    vm.invoke_virtual(
        class,
        name,
        descriptor,
        object.clone(),
        args,
        InvokeKindKind::Virtual,
    )
    .unwrap()
}
fn ints(values: &[i32]) -> Vec<Value> {
    values.iter().copied().map(Value::Int).collect()
}
fn array(vm: &mut Vm<'_>, kind: ArrayKind, values: &[i32]) -> Value {
    Value::Reference(vm.heap_mut().alloc_array(kind, None, ints(values)).unwrap())
}
fn assert_java(vm: &Vm<'_>, error: InterpError, class: &str) {
    let InterpError::Java(Value::Reference(reference)) = error else {
        panic!("expected Java exception, got {error}");
    };
    assert_eq!(vm.heap().class_name_of(reference).as_deref(), Some(class));
}

#[test]
fn java_image_graphics_clip_and_negative_stride_preserve_outside_pixels() {
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    lcdui::register(&mut vm).unwrap();
    let image = vm
        .invoke_static(
            IMAGE,
            "createImage",
            "(II)Ljavax/microedition/lcdui/Image;",
            ints(&[12, 10]),
        )
        .unwrap();
    vm.retain_external_root(&image);
    let g = call(
        &mut vm,
        IMAGE,
        &image,
        "getGraphics",
        "()Ljavax/microedition/lcdui/Graphics;",
        vec![],
    );
    call(
        &mut vm,
        GRAPHICS,
        &g,
        "setClip",
        "(IIII)V",
        ints(&[3, 2, 4, 3]),
    );
    call(&mut vm, GRAPHICS, &g, "translate", "(II)V", ints(&[2, -1]));
    call(&mut vm, GRAPHICS, &g, "setColor", "(I)V", ints(&[0x123456]));
    call(
        &mut vm,
        GRAPHICS,
        &g,
        "fillRect",
        "(IIII)V",
        ints(&[-100, -100, i32::MAX, i32::MAX]),
    );
    let output = array(&mut vm, ArrayKind::Int, &[0; 120]);
    let mut args = vec![output.clone()];
    args.extend(ints(&[108, -12, 0, 0, 12, 10]));
    call(&mut vm, IMAGE, &image, "getRGB", "([IIIIIII)V", args);
    let Some(HeapEntry::Array(pixels)) = vm.heap().get(output.as_reference().unwrap().unwrap())
    else {
        panic!("array missing")
    };
    for y in 0..10 {
        for x in 0..12 {
            let expected = if (3..7).contains(&x) && (2..5).contains(&y) {
                0xff123456u32
            } else {
                0xffffffff
            };
            assert_eq!(
                pixels.elements[((9 - y) * 12 + x) as usize],
                Value::Int(expected as i32)
            );
        }
    }
    // Graphics maintains a Java edge to its target through GC.
    vm.retain_external_root(&g);
    vm.release_external_root(&image);
    vm.collect_garbage();
    assert_eq!(
        call(&mut vm, IMAGE, &image, "getWidth", "()I", vec![]),
        Value::Int(12)
    );
}

#[test]
fn png_resource_alpha_and_mutability_follow_midp() {
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[255, 0, 0, 0, 0, 0, 255, 128])
            .unwrap();
    }
    let mut jar = AppJar::default();
    jar.insert_resource("icon.png", png_bytes);
    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.set_application_jar_source(jar);
    let mut vm = Vm::new(&mut loader);
    lcdui::register(&mut vm).unwrap();
    let path = Value::Reference(vm.heap_mut().alloc_string("/icon.png".into()).unwrap());
    let image = vm
        .invoke_static(
            IMAGE,
            "createImage",
            "(Ljava/lang/String;)Ljavax/microedition/lcdui/Image;",
            vec![path],
        )
        .unwrap();
    let error = vm
        .invoke_virtual(
            IMAGE,
            "getGraphics",
            "()Ljavax/microedition/lcdui/Graphics;",
            image.clone(),
            vec![],
            InvokeKindKind::Virtual,
        )
        .unwrap_err();
    assert_java(&vm, error, "java/lang/IllegalStateException");
    let output = array(&mut vm, ArrayKind::Int, &[0; 2]);
    let mut args = vec![output.clone()];
    args.extend(ints(&[0, 2, 0, 0, 2, 1]));
    call(&mut vm, IMAGE, &image, "getRGB", "([IIIIIII)V", args);
    let Some(HeapEntry::Array(pixels)) = vm.heap().get(output.as_reference().unwrap().unwrap())
    else {
        panic!("array missing")
    };
    assert_eq!(pixels.elements, ints(&[0x00ff0000, 0x800000ffu32 as i32]));
}

#[test]
fn font_utf16_ranges_and_invalid_arguments_raise_java_exceptions() {
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    lcdui::register(&mut vm).unwrap();
    let font = vm
        .invoke_static(
            FONT,
            "getFont",
            "(III)Ljavax/microedition/lcdui/Font;",
            ints(&[32, 3, 16]),
        )
        .unwrap();
    let text = Value::Reference(vm.heap_mut().alloc_string("A😀Z".into()).unwrap());
    let width = call(&mut vm, FONT, &font, "charWidth", "(C)I", ints(&[65]))
        .as_int()
        .unwrap();
    assert_eq!(
        call(
            &mut vm,
            FONT,
            &font,
            "stringWidth",
            "(Ljava/lang/String;)I",
            vec![text.clone()]
        ),
        Value::Int(width * 4)
    );
    assert_eq!(
        call(
            &mut vm,
            FONT,
            &font,
            "substringWidth",
            "(Ljava/lang/String;II)I",
            vec![text.clone(), Value::Int(1), Value::Int(2)]
        ),
        Value::Int(width * 2)
    );
    let error = vm
        .invoke_virtual(
            FONT,
            "substringWidth",
            "(Ljava/lang/String;II)I",
            font,
            vec![text, Value::Int(i32::MAX), Value::Int(2)],
            InvokeKindKind::Virtual,
        )
        .unwrap_err();
    assert_java(&vm, error, "java/lang/StringIndexOutOfBoundsException");
    let error = vm
        .invoke_static(
            FONT,
            "getFont",
            "(III)Ljavax/microedition/lcdui/Font;",
            ints(&[17, 0, 0]),
        )
        .unwrap_err();
    assert_java(&vm, error, "java/lang/IllegalArgumentException");
}
