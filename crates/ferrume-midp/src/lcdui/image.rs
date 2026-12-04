use ferrume_jvm::interpreter::InvokeKindKind;

use super::*;

pub(super) fn register(vm: &mut Vm<'_>) {
    const STATIC: u16 = ACC_PUBLIC | ACC_STATIC;
    register_class(
        vm,
        IMAGE,
        &[],
        &[
            (
                "createImage",
                "(II)Ljavax/microedition/lcdui/Image;",
                create_blank,
                STATIC,
            ),
            (
                "createImage",
                "(Ljavax/microedition/lcdui/Image;)Ljavax/microedition/lcdui/Image;",
                create_copy,
                STATIC,
            ),
            (
                "createImage",
                "([BII)Ljavax/microedition/lcdui/Image;",
                create_bytes,
                STATIC,
            ),
            (
                "createImage",
                "(Ljava/lang/String;)Ljavax/microedition/lcdui/Image;",
                create_resource,
                STATIC,
            ),
            (
                "createImage",
                "(Ljava/io/InputStream;)Ljavax/microedition/lcdui/Image;",
                create_stream,
                STATIC,
            ),
            (
                "createImage",
                "(Ljavax/microedition/lcdui/Image;IIIII)Ljavax/microedition/lcdui/Image;",
                create_region,
                STATIC,
            ),
            (
                "createRGBImage",
                "([IIIZ)Ljavax/microedition/lcdui/Image;",
                create_rgb,
                STATIC,
            ),
            ("getWidth", "()I", width, ACC_PUBLIC),
            ("getHeight", "()I", height, ACC_PUBLIC),
            ("isMutable", "()Z", mutable, ACC_PUBLIC),
            (
                "getGraphics",
                "()Ljavax/microedition/lcdui/Graphics;",
                get_graphics,
                ACC_PUBLIC,
            ),
            ("getRGB", "([IIIIIII)V", get_rgb, ACC_PUBLIC),
        ],
    );
}

pub(super) fn new_image(vm: &mut Vm<'_>, image: Image) -> NativeResult {
    let object = vm.new_object(IMAGE)?;
    vm.attach_native(reference(&object)?, Rc::new(RefCell::new(image)));
    Ok(object)
}
fn create_blank(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let image = Image::new(int(args, 0)?, int(args, 1)?).map_err(|e| gfx_error(vm, e))?;
    new_image(vm, image)
}
fn create_copy(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let source = payload::<ImageData>(vm, &args[0])?;
    let image = source.borrow().snapshot();
    new_image(vm, image)
}
fn create_region(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let source = payload::<ImageData>(vm, &args[0])?;
    let image = source
        .borrow()
        .region(
            int(args, 1)?,
            int(args, 2)?,
            int(args, 3)?,
            int(args, 4)?,
            int(args, 5)?,
        )
        .map_err(|e| gfx_error(vm, e))?;
    new_image(vm, image)
}
fn create_bytes(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let bytes = array(vm, &args[0], ArrayKind::Byte)?;
    let selection = range(vm, bytes.len(), int(args, 1)?, int(args, 2)?, false)?;
    let bytes: Vec<u8> = bytes[selection].iter().map(|&v| v as u8).collect();
    let image = Image::decode(&bytes).map_err(|e| gfx_error(vm, e))?;
    new_image(vm, image)
}
fn create_resource(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let name = string(vm, &args[0])?;
    let data = vm
        .loader_mut()
        .application_resource(&name)
        .map(<[u8]>::to_vec)
        .ok_or_else(|| java_error(vm, "java/io/IOException"))?;
    let image = Image::decode(&data).map_err(|e| {
        if e == GfxError::OutOfMemory {
            InterpError::OutOfMemory
        } else {
            java_error(vm, "java/io/IOException")
        }
    })?;
    new_image(vm, image)
}
fn create_stream(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    reference(&args[0])?;
    let mut bytes = Vec::new();
    loop {
        let value = vm.invoke_virtual(
            "java/io/InputStream",
            "read",
            "()I",
            args[0].clone(),
            vec![],
            InvokeKindKind::Virtual,
        )?;
        let byte = value.as_int().map_err(error)?;
        if byte == -1 {
            break;
        }
        if bytes.len() >= 64 * 1024 * 1024 {
            return Err(InterpError::OutOfMemory);
        }
        bytes.push(byte as u8);
    }
    let image = Image::decode(&bytes).map_err(|e| {
        if e == GfxError::OutOfMemory {
            InterpError::OutOfMemory
        } else {
            java_error(vm, "java/io/IOException")
        }
    })?;
    new_image(vm, image)
}
fn create_rgb(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let pixels = array(vm, &args[0], ArrayKind::Int)?;
    let width = int(args, 1)?;
    let height = int(args, 2)?;
    if width <= 0 || height <= 0 {
        return Err(illegal(vm));
    }
    if i64::from(width) * i64::from(height) > pixels.len() as i64 {
        return Err(java_error(vm, "java/lang/ArrayIndexOutOfBoundsException"));
    }
    let pixels: Vec<u32> = pixels.into_iter().map(|v| v as u32).collect();
    let image = Image::from_argb(width, height, &pixels, int(args, 3)? != 0)
        .map_err(|e| gfx_error(vm, e))?;
    new_image(vm, image)
}
fn width(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(
        payload::<ImageData>(vm, &args[0])?.borrow().width(),
    ))
}
fn height(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(
        payload::<ImageData>(vm, &args[0])?.borrow().height(),
    ))
}
fn mutable(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(
        payload::<ImageData>(vm, &args[0])?.borrow().is_mutable(),
    )))
}
fn get_graphics(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let image = payload::<ImageData>(vm, &args[0])?;
    let data = image.borrow();
    if !data.is_mutable() {
        return Err(java_error(vm, "java/lang/IllegalStateException"));
    }
    let graphics = Graphics::new(data.width(), data.height());
    drop(data);
    new_graphics(vm, graphics, image, args[0].clone())
}

pub(super) fn rgb_indices(
    vm: &mut Vm<'_>,
    len: usize,
    offset: i32,
    scan: i32,
    width: i32,
    height: i32,
) -> Result<(), InterpError> {
    if width <= 0 || height <= 0 {
        return Ok(());
    }
    let last = i64::from(offset) + i64::from(height - 1) * i64::from(scan);
    let first = i64::from(offset).min(last);
    let end = i64::from(offset).max(last) + i64::from(width);
    if first < 0 || end > len as i64 {
        return Err(java_error(vm, "java/lang/ArrayIndexOutOfBoundsException"));
    }
    Ok(())
}

fn get_rgb(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let data = payload::<ImageData>(vm, &args[0])?;
    let output = array(vm, &args[1], ArrayKind::Int)?;
    let (offset, scan, x, y, width, height) = (
        int(args, 2)?,
        int(args, 3)?,
        int(args, 4)?,
        int(args, 5)?,
        int(args, 6)?,
        int(args, 7)?,
    );
    let image = data.borrow();
    image
        .check_region(x, y, width, height)
        .map_err(|e| gfx_error(vm, e))?;
    if width <= 0 || height <= 0 {
        return Ok(Value::Null);
    }
    if i64::from(scan).abs() < i64::from(width) {
        return Err(illegal(vm));
    }
    rgb_indices(vm, output.len(), offset, scan, width, height)?;
    let Some(HeapEntry::Array(output)) = vm.heap_mut().get_mut(reference(&args[1])?) else {
        return Err(error("expected int array"));
    };
    for row in 0..height {
        for column in 0..width {
            let index =
                (i64::from(offset) + i64::from(row) * i64::from(scan) + i64::from(column)) as usize;
            output.elements[index] = Value::Int(image.pixel(x + column, y + row).unwrap() as i32);
        }
    }
    Ok(Value::Null)
}
