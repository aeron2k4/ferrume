//! Clean-room MIDP 2.0 LCDUI. API and behavior follow the JSR 118 documentation.
//! The rasterizer is independent of the winit/wgpu presentation layer.

mod display;
mod font;
mod game;
mod graphics;
mod image;
mod screen;

use std::cell::RefCell;
use std::rc::Rc;

use ferrume_gfx::{Font, GfxError, Graphics, Image};
use ferrume_jvm::classloader::classgen::{
    ACC_ABSTRACT, ACC_FINAL, ACC_NATIVE, ACC_PROTECTED, ACC_PUBLIC, ACC_STATIC, ACC_SUPER,
    ClassField, ClassMethod, ConstantValue, emit_class_with_methods_and_interfaces,
};
use ferrume_jvm::interpreter::{ArrayKind, HeapEntry, InterpError, NativeFn, ObjRef, Value, Vm};

pub(crate) const FONT: &str = "javax/microedition/lcdui/Font";
pub(crate) const IMAGE: &str = "javax/microedition/lcdui/Image";
pub(crate) const GRAPHICS: &str = "javax/microedition/lcdui/Graphics";
pub use display::{DeviceProfile, DisplayHandle};

pub(crate) type NativeResult = Result<Value, InterpError>;
pub(crate) type Binding = (&'static str, &'static str, NativeFn, u16);
type ImageData = Rc<RefCell<Image>>;
type GraphicsData = Rc<RefCell<GraphicsTarget>>;

pub(super) struct GraphicsTarget {
    state: Graphics,
    target: ImageData,
    active: bool,
}

struct RasterState {
    default_font: Value,
}

/// Install the image, font and drawing classes before loading an application.
/// Repeated installation preserves existing objects and drawing state.
pub fn register(vm: &mut Vm<'_>) -> Result<(), InterpError> {
    if vm.native_state::<RasterState>().is_some() {
        return Ok(());
    }
    font::register(vm);
    image::register(vm);
    graphics::register(vm);
    game::register(vm);
    let default_font = font::new_font(vm, Font::default())?;
    vm.retain_external_root(&default_font);
    vm.set_native_state(RasterState { default_font });
    display::register(vm)?;
    screen::register(vm)?;
    Ok(())
}

/// Release Java display roots when the owning MIDlet finishes or fails.
pub(crate) fn reset(vm: &mut Vm<'_>) {
    display::reset(vm);
}

pub(crate) fn register_class(
    vm: &mut Vm<'_>,
    class: &str,
    constants: &[(&str, i32)],
    methods: &[Binding],
) {
    register_type(
        vm,
        class,
        "java/lang/Object",
        ACC_PUBLIC | ACC_SUPER,
        constants,
        methods,
    );
}

pub(crate) fn register_type(
    vm: &mut Vm<'_>,
    class: &str,
    parent: &str,
    flags: u16,
    constants: &[(&str, i32)],
    methods: &[Binding],
) {
    register_api(
        vm,
        class,
        parent,
        flags,
        &[],
        constants
            .iter()
            .map(|&(name, value)| (name, Some(value), "I")),
        methods,
    );
}

fn register_api<'a>(
    vm: &mut Vm<'_>,
    class: &str,
    parent: &str,
    flags: u16,
    interfaces: &[&str],
    constants: impl Iterator<Item = (&'a str, Option<i32>, &'a str)>,
    methods: &[Binding],
) {
    let fields: Vec<ClassField> = constants
        .map(|(name, value, descriptor)| ClassField {
            name: name.into(),
            descriptor: descriptor.into(),
            access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
            constant_value: value.map(ConstantValue::Int),
        })
        .collect();
    let declarations: Vec<ClassMethod> = methods
        .iter()
        .map(|&(name, descriptor, _, flags)| ClassMethod {
            name: name.into(),
            descriptor: descriptor.into(),
            access_flags: if flags & ACC_ABSTRACT == 0 {
                flags | ACC_NATIVE
            } else {
                flags
            },
            code: None,
        })
        .collect();
    vm.loader_mut().insert_system_class(
        class,
        emit_class_with_methods_and_interfaces(
            class,
            Some(parent),
            flags,
            interfaces,
            &fields,
            &declarations,
        ),
    );
    for &(name, descriptor, function, flags) in methods {
        if flags & ACC_ABSTRACT == 0 {
            vm.register_native(class, name, descriptor, function);
        }
    }
}

pub(crate) fn int(args: &[Value], index: usize) -> Result<i32, InterpError> {
    args.get(index)
        .and_then(|v| v.as_int().ok())
        .ok_or_else(|| error("missing integer argument"))
}

pub(crate) fn reference(value: &Value) -> Result<ObjRef, InterpError> {
    value
        .as_reference()
        .map_err(error)?
        .ok_or(InterpError::NullReference { pc: 0 })
}

fn error(message: impl Into<String>) -> InterpError {
    InterpError::TypeMismatch {
        message: message.into(),
    }
}

pub(crate) fn java_error(vm: &mut Vm<'_>, class: &str) -> InterpError {
    InterpError::Java(vm.new_java_exception(class, None))
}

pub(crate) fn illegal(vm: &mut Vm<'_>) -> InterpError {
    java_error(vm, "java/lang/IllegalArgumentException")
}

fn gfx_error(vm: &mut Vm<'_>, error: GfxError) -> InterpError {
    match error {
        GfxError::OutOfMemory => InterpError::OutOfMemory,
        _ => illegal(vm),
    }
}

fn payload<T: Clone + 'static>(vm: &Vm<'_>, object: &Value) -> Result<T, InterpError> {
    vm.native_object::<T>(reference(object)?)
        .cloned()
        .ok_or_else(|| error("missing LCDUI object payload"))
}

pub(crate) fn field(vm: &Vm<'_>, object: &Value, name: &str) -> Value {
    if let Ok(reference) = reference(object)
        && let Some(HeapEntry::Object(object)) = vm.heap().get(reference)
    {
        return object.fields.get(name).cloned().unwrap_or(Value::Null);
    }
    Value::Null
}

pub(crate) fn set_field(vm: &mut Vm<'_>, object: &Value, name: &str, value: Value) {
    if let Ok(reference) = reference(object)
        && let Some(HeapEntry::Object(object)) = vm.heap_mut().get_mut(reference)
    {
        object.fields.insert(name.into(), value);
    }
}

fn default_font(vm: &Vm<'_>) -> Value {
    vm.native_state::<RasterState>()
        .map_or(Value::Null, |state| state.default_font.clone())
}

pub(crate) fn string(vm: &Vm<'_>, value: &Value) -> Result<String, InterpError> {
    match vm.heap().get(reference(value)?) {
        Some(HeapEntry::String(text)) => Ok(text.clone()),
        Some(HeapEntry::Object(object)) => {
            string(vm, object.fields.get("value").unwrap_or(&Value::Null))
        }
        _ => Err(error("expected Java string")),
    }
}

pub(crate) fn array(vm: &Vm<'_>, value: &Value, kind: ArrayKind) -> Result<Vec<i32>, InterpError> {
    match vm.heap().get(reference(value)?) {
        Some(HeapEntry::Array(array)) if array.kind == kind => array
            .elements
            .iter()
            .map(|v| v.as_int().map_err(error))
            .collect(),
        _ => Err(error("unexpected Java array kind")),
    }
}

pub(crate) fn range(
    vm: &mut Vm<'_>,
    size: usize,
    offset: i32,
    length: i32,
    string: bool,
) -> Result<std::ops::Range<usize>, InterpError> {
    if offset < 0 || length < 0 || i64::from(offset) + i64::from(length) > size as i64 {
        return Err(java_error(
            vm,
            if string {
                "java/lang/StringIndexOutOfBoundsException"
            } else {
                "java/lang/ArrayIndexOutOfBoundsException"
            },
        ));
    }
    Ok(offset as usize..offset as usize + length as usize)
}

fn text_range(
    vm: &mut Vm<'_>,
    args: &[Value],
    is_string: bool,
    subset: bool,
    start: usize,
) -> Result<Vec<u16>, InterpError> {
    let text: Vec<u16> = if is_string {
        string(vm, &args[start])?.encode_utf16().collect()
    } else {
        array(vm, &args[start], ArrayKind::Char)?
            .into_iter()
            .map(|c| c as u16)
            .collect()
    };
    if !subset {
        return Ok(text);
    }
    let selection = range(
        vm,
        text.len(),
        int(args, start + 1)?,
        int(args, start + 2)?,
        is_string,
    )?;
    Ok(text[selection].to_vec())
}

pub(super) fn new_graphics(
    vm: &mut Vm<'_>,
    state: Graphics,
    target: ImageData,
    owner: Value,
) -> NativeResult {
    let object = vm.new_object(GRAPHICS)?;
    vm.attach_native(
        reference(&object)?,
        Rc::new(RefCell::new(GraphicsTarget {
            state,
            target,
            active: true,
        })),
    );
    // Java edges keep image/font owners alive while the Graphics is reachable.
    set_field(vm, &object, "$target", owner);
    set_field(vm, &object, "$font", default_font(vm));
    Ok(object)
}
