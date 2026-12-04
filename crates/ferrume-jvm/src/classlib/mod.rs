//! Clean-room classlib CLDC 1.1 / MIDP 2.0 subset (issue #7).
//!
//! Written from the public API shape and documented observable contracts; no
//! Java/phoneME/MicroEmulator source is copied. Classes are emitted as class
//! files and method bodies are native Rust entry points in this VM.
//!
//! # Scope
//! `java.lang`: Object, String, StringBuffer, Math, System, Thread, Throwable
//! and CLDC exception hierarchy; `java.util`: Vector, Hashtable, Stack, Random,
//! Date, Timer (+ TimerTask/Enumeration support); `java.io`: InputStream,
//! OutputStream, DataInputStream, DataOutputStream (+ CLDC I/O interfaces and
//! exceptions). No MIDP LCDUI, RMS, media, networking or green-thread
//! scheduler (#9). GC mark-sweep thế hệ đơn (#8) xem `interpreter::heap`.
//!
//! # VM-created exceptions (#6 -> #7)
//! Converted to catchable Java exceptions through `Code.exception_table`:
//! `ArithmeticException`, `ArrayIndexOutOfBoundsException`, `ArrayStoreException`,
//! `ClassCastException`, `NegativeArraySizeException`, `NullPointerException`,
//! `IllegalMonitorStateException`, and `athrow null` -> `NullPointerException`.
//! Hết heap (trần arena) -> `java/lang/OutOfMemoryError` (issue #8), catchable.
//! Still `InterpError` (not Java-catchable): unsupported opcode, no code,
//! malformed bytecode, operand-stack underflow/overflow, constant-pool/class
//! loading/method/field resolution, type mismatch not mapped above, security
//! monitor protocol details not representable without #9, VM exit, and
//! `InterpError::UncaughtException`. `java.io.*` failures are thrown as Java
//! `IOException` subclasses by classlib methods. `IllegalArgumentException`,
//! `IndexOutOfBoundsException`, `StringIndexOutOfBoundsException`,
//! `IllegalStateException`, `IllegalThreadStateException`, `InterruptedException`
//! thrown by classlib methods are Java exceptions. The exact list above is
//! authoritative in `interpreter/dispatch.rs::vm_exception`.
//!
//! # No-op APIs due to #9
//! `Object.wait/notify/notifyAll`, `Thread.start/yield/sleep/join` retain
//! API/signature but do not schedule threads. `Timer.schedule*` validates
//! arguments and records cancellation where applicable but does not run tasks
//! without a scheduler. `Thread.printStackTrace` output has no backtrace.
//! `System.gc` (issue #8) không no-op: đánh dấu; GC mark-sweep chạy ở điểm an
//! toàn kế tiếp.

pub mod io;
pub mod lang;
pub mod util;

pub(crate) use crate::interpreter::NativeFn;
use crate::interpreter::ObjRef;
use crate::interpreter::heap::HeapEntry;
use crate::interpreter::{InterpError, InvokeKindKind, Value, Vm};

pub(crate) const OBJECT: &str = "java/lang/Object";
pub(crate) const STRING: &str = "java/lang/String";
pub(crate) const STRING_BUFFER: &str = "java/lang/StringBuffer";
pub(crate) const NULL_POINTER: &str = "java/lang/NullPointerException";
pub(crate) const ILLEGAL_ARGUMENT: &str = "java/lang/IllegalArgumentException";
pub(crate) const ILLEGAL_STATE: &str = "java/lang/IllegalStateException";
pub(crate) const INDEX_OUT_OF_BOUNDS: &str = "java/lang/IndexOutOfBoundsException";
pub(crate) const ARRAY_INDEX_OUT_OF_BOUNDS: &str = "java/lang/ArrayIndexOutOfBoundsException";
pub(crate) const STRING_INDEX_OUT_OF_BOUNDS: &str = "java/lang/StringIndexOutOfBoundsException";
pub(crate) const ILLEGAL_MONITOR_STATE: &str = "java/lang/IllegalMonitorStateException";
pub(crate) const ILLEGAL_THREAD_STATE: &str = "java/lang/IllegalThreadStateException";
pub(crate) const NO_SUCH_ELEMENT: &str = "java/util/NoSuchElementException";
pub(crate) const EMPTY_STACK: &str = "java/util/EmptyStackException";
pub(crate) const IO_EXCEPTION: &str = "java/io/IOException";
pub(crate) const EOF_EXCEPTION: &str = "java/io/EOFException";
pub(crate) const UTF_DATA_FORMAT: &str = "java/io/UTFDataFormatException";
pub(crate) const UNSUPPORTED_ENCODING: &str = "java/io/UnsupportedEncodingException";

pub(crate) type NativeResult = Result<Value, InterpError>;

/// Register every native method in the clean-room classlib.
pub fn register_natives(vm: &mut Vm<'_>) {
    lang::register(vm);
    util::register(vm);
    io::register(vm);
}

/// Find a bundled system class by internal name.
#[must_use]
pub fn system_class(name: &str) -> Option<Vec<u8>> {
    lang::system_class(name)
        .or_else(|| util::system_class(name))
        .or_else(|| io::system_class(name))
}

/// Names of bundled system classes.
#[must_use]
pub fn class_names() -> Vec<&'static str> {
    let mut names = Vec::new();
    names.extend_from_slice(lang::CLASS_NAMES);
    names.extend_from_slice(util::CLASS_NAMES);
    names.extend_from_slice(io::CLASS_NAMES);
    names
}

pub(crate) fn throw_java(vm: &mut Vm<'_>, class: &str, message: Option<String>) -> InterpError {
    InterpError::Java(vm.new_java_exception(class, message))
}

pub(crate) fn native_error(message: impl Into<String>) -> InterpError {
    InterpError::TypeMismatch {
        message: message.into(),
    }
}

pub(crate) fn string_value(vm: &Vm<'_>, value: &Value) -> Result<String, InterpError> {
    match value {
        Value::Reference(r) => match vm.heap().get(*r) {
            Some(HeapEntry::String(s)) => Ok(s.clone()),
            Some(HeapEntry::Object(o)) if o.class_name == STRING => {
                if let Some(v) = o.fields.get("value") {
                    string_value(vm, v)
                } else {
                    Ok(String::new())
                }
            }
            _ => Err(InterpError::NullReference { pc: 0 }),
        },
        _ => Err(InterpError::NullReference { pc: 0 }),
    }
}

pub(crate) fn string_arg(vm: &Vm<'_>, args: &[Value], index: usize) -> Result<String, InterpError> {
    let value = args
        .get(index)
        .ok_or(InterpError::NullReference { pc: 0 })?;
    if matches!(value, Value::Null) {
        return Err(InterpError::NullReference { pc: 0 });
    }
    string_value(vm, value)
}

pub(crate) fn alloc_string(vm: &mut Vm<'_>, s: impl Into<String>) -> NativeResult {
    Ok(Value::Reference(vm.heap_mut().alloc_string(s.into())?))
}

pub(crate) fn set_string_field(
    vm: &mut Vm<'_>,
    obj: &Value,
    name: &str,
    s: impl Into<String>,
) -> Result<(), InterpError> {
    let text = alloc_string(vm, s)?;
    set_field(vm, obj, name, text);
    Ok(())
}

pub(crate) fn set_heap_string(vm: &mut Vm<'_>, obj: &Value, s: impl Into<String>) {
    if let Value::Reference(r) = obj
        && let Some(slot) = vm.heap_mut().get_mut(*r)
    {
        *slot = HeapEntry::String(s.into());
    }
}

pub(crate) fn receiver(args: &[Value]) -> Result<Value, InterpError> {
    args.first()
        .cloned()
        .ok_or(InterpError::NullReference { pc: 0 })
}

pub(crate) fn reference_arg(args: &[Value], index: usize) -> Result<Value, InterpError> {
    let value = args.get(index).cloned().unwrap_or(Value::Null);
    if matches!(value, Value::Null) {
        return Err(InterpError::NullReference { pc: 0 });
    }
    Ok(value)
}

pub(crate) fn int_arg(args: &[Value], index: usize) -> Result<i32, InterpError> {
    args.get(index)
        .and_then(|v| v.as_int().ok())
        .ok_or_else(|| native_error("expected int argument"))
}

pub(crate) fn long_arg(args: &[Value], index: usize) -> Result<i64, InterpError> {
    args.get(index)
        .and_then(|v| v.as_long().ok())
        .ok_or_else(|| native_error("expected long argument"))
}

pub(crate) fn float_arg(args: &[Value], index: usize) -> Result<f32, InterpError> {
    args.get(index)
        .and_then(|v| v.as_float().ok())
        .ok_or_else(|| native_error("expected float argument"))
}

pub(crate) fn double_arg(args: &[Value], index: usize) -> Result<f64, InterpError> {
    args.get(index)
        .and_then(|v| v.as_double().ok())
        .ok_or_else(|| native_error("expected double argument"))
}

pub(crate) fn bool_arg(args: &[Value], index: usize) -> bool {
    args.get(index).and_then(|v| v.as_int().ok()).unwrap_or(0) != 0
}

pub(crate) fn obj_ref(value: &Value) -> Result<ObjRef, InterpError> {
    value
        .as_reference()
        .map_err(native_error)?
        .ok_or(InterpError::NullReference { pc: 0 })
}

pub(crate) fn set_field(vm: &mut Vm<'_>, obj: &Value, name: &str, value: Value) {
    if let Value::Reference(r) = obj
        && let Some(HeapEntry::Object(o)) = vm.heap_mut().get_mut(*r)
    {
        o.fields.insert(name.to_owned(), value);
    }
}

pub(crate) fn get_field(vm: &Vm<'_>, obj: &Value, name: &str) -> Value {
    if let Value::Reference(r) = obj
        && let Some(HeapEntry::Object(o)) = vm.heap().get(*r)
    {
        return o.fields.get(name).cloned().unwrap_or(Value::Null);
    }
    Value::Null
}

pub(crate) fn get_int(vm: &Vm<'_>, obj: &Value, name: &str) -> i32 {
    get_field(vm, obj, name).as_int().unwrap_or(0)
}

pub(crate) fn get_long(vm: &Vm<'_>, obj: &Value, name: &str) -> i64 {
    get_field(vm, obj, name).as_long().unwrap_or(0)
}

pub(crate) fn class_name(vm: &Vm<'_>, value: &Value) -> String {
    match value {
        Value::Reference(r) => vm
            .heap()
            .class_name_of(*r)
            .unwrap_or_else(|| OBJECT.to_owned()),
        Value::Null => "null".to_owned(),
        Value::Int(_) => "int".to_owned(),
        Value::Long(_) => "long".to_owned(),
        Value::Float(_) => "float".to_owned(),
        Value::Double(_) => "double".to_owned(),
    }
}

pub(crate) fn identity_hash(vm: &Vm<'_>, value: &Value) -> i32 {
    match value {
        Value::Reference(r) => {
            let _ = vm.heap().get(*r);
            r.0 as i32
        }
        Value::Null => 0,
        Value::Int(v) => *v,
        Value::Long(v) => (*v ^ (*v >> 32)) as i32,
        Value::Float(v) => v.to_bits() as i32,
        Value::Double(v) => (v.to_bits() ^ (v.to_bits() >> 32)) as i32,
    }
}

pub(crate) fn java_equals(vm: &mut Vm<'_>, a: &Value, b: &Value) -> Result<bool, InterpError> {
    if a == b {
        return Ok(true);
    }
    if matches!(a, Value::Null) || matches!(b, Value::Null) {
        return Ok(false);
    }
    if !matches!(a, Value::Reference(_)) {
        return Ok(false);
    }
    let class = class_name(vm, a);
    let result = vm.invoke_virtual(
        &class,
        "equals",
        "(Ljava/lang/Object;)Z",
        a.clone(),
        vec![b.clone()],
        InvokeKindKind::Virtual,
    )?;
    Ok(result.as_int().unwrap_or(0) != 0)
}

pub(crate) fn object_to_string(vm: &mut Vm<'_>, value: &Value) -> Result<String, InterpError> {
    match value {
        Value::Null => return Ok("null".to_owned()),
        Value::Reference(_) if class_name(vm, value) == STRING => return string_value(vm, value),
        _ => {}
    }
    let class = class_name(vm, value);
    let result = vm.invoke_virtual(
        &class,
        "toString",
        "()Ljava/lang/String;",
        value.clone(),
        Vec::new(),
        InvokeKindKind::Virtual,
    )?;
    string_value(vm, &result)
}

pub(crate) fn default_object_to_string(vm: &Vm<'_>, value: &Value) -> String {
    let class = class_name(vm, value);
    let hash = identity_hash(vm, value) as u32;
    format!("{class}@{hash:x}")
}

pub(crate) fn java_float_string(v: f32) -> String {
    java_floating_string(f64::from(v), true)
}

pub(crate) fn java_double_string(v: f64) -> String {
    java_floating_string(v, false)
}

fn java_floating_string(v: f64, _float: bool) -> String {
    if v.is_nan() {
        return "NaN".to_owned();
    }
    if v == f64::INFINITY {
        return "Infinity".to_owned();
    }
    if v == f64::NEG_INFINITY {
        return "-Infinity".to_owned();
    }
    if v == 0.0 {
        return if v.is_sign_negative() {
            "-0.0".to_owned()
        } else {
            "0.0".to_owned()
        };
    }
    let mut s = format!("{v:?}");
    if s.ends_with("inf") {
        s = if v.is_sign_negative() {
            "-Infinity".to_owned()
        } else {
            "Infinity".to_owned()
        };
    }
    if !s.contains(['.', 'e', 'E', 'n', 'i', 'N']) {
        s.push_str(".0");
    }
    s
}

pub(crate) fn java_chars(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

pub(crate) fn from_java_chars(chars: &[u16]) -> String {
    String::from_utf16_lossy(chars)
}

pub(crate) fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

pub(crate) fn utf16_at(s: &str, index: usize) -> Option<u16> {
    s.encode_utf16().nth(index)
}
