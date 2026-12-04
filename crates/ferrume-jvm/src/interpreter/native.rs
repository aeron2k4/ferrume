//! Native method registry (issue #6).
//!
//! Đăng ký code native Rust theo **class + method + signature**. Khi `invoke*`
//! resolve method không có `Code` (hoặc `ACC_NATIVE`), registry được tra trước
//! → chạy native thay vì [`InterpError::NoCode`].
//!
//! # Quy tắc kiến trúc: native method không được chặn VM
//!
//! Native handler là `fn` đồng bộ, trả về ngay: **không blocking I/O, không
//! async, không await, không giữ VM chờ resource bên ngoài**. Native không
//! được spawn thread chờ hoặc lock thứ gì giữ VM. Native được `&mut Vm` để
//! truy cập heap/cấp phát; native reentrant (gọi lại VM) chỉ khi tự kiểm tra
//! trạng thái, nhưng không được giữ borrow qua callback.
//!
//! Scope #6: chỉ [`register_minimal_natives`] tối thiểu đủ Hello World MIDlet
//! chạy headless qua `ferrume-cli`. Classlib đầy đủ CLDC/MIDP = issue #7.
//! `java.lang.Object.<init>` shim no-op issue #5 giữ nguyên (không thay bằng
//! native); `Object.<init>` thật tới issue #7.

use std::collections::BTreeMap;
use std::io::Write;

use super::InterpError;
use super::Vm;
use super::heap::HeapEntry;
use super::value::Value;
use crate::classloader::classgen::{
    ACC_NATIVE, ACC_PROTECTED, ACC_PUBLIC, ACC_STATIC, ClassField, ClassMethod,
    emit_class_with_methods, emit_native_class,
};

/// Native method signature: class + method + descriptor (JVMS) + native fn.
pub type NativeFn = fn(&mut Vm<'_>, &[Value]) -> Result<Value, InterpError>;

/// Khóa registry: `(class internal, method name, method descriptor)`.
pub type NativeKey = (String, String, String);

/// Bảng đăng ký native method.
#[derive(Default)]
pub struct NativeRegistry {
    map: BTreeMap<NativeKey, NativeFn>,
}

impl NativeRegistry {
    /// Registry rỗng.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Đăng ký native `class.name + descriptor`. Ghi đè nếu trùng khóa.
    pub fn register(&mut self, class: &str, name: &str, descriptor: &str, native: NativeFn) {
        self.map.insert(
            (class.to_owned(), name.to_owned(), descriptor.to_owned()),
            native,
        );
    }

    /// Tra native theo class + method + signature.
    #[must_use]
    pub fn get(&self, class: &str, name: &str, descriptor: &str) -> Option<NativeFn> {
        self.map
            .get(&(class.to_owned(), name.to_owned(), descriptor.to_owned()))
            .copied()
    }

    /// Số native đã đăng ký.
    #[must_use]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Rỗng?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Liệt kê khóa đã đăng ký.
    pub fn keys(&self) -> impl Iterator<Item = &NativeKey> {
        self.map.keys()
    }
}

/// Tên class `javax.microedition.midlet.MIDlet` (internal).
pub const MIDLET_CLASS: &str = "javax/microedition/midlet/MIDlet";
/// Tên class `java.lang.System`.
pub const SYSTEM_CLASS: &str = "java/lang/System";
/// Tên class `java.io.PrintStream`.
pub const PRINT_STREAM_CLASS: &str = "java/io/PrintStream";

/// Classlib tối thiểu sinh cho native registry (KHÔNG phải classlib #7):
/// `javax/microedition/midlet/MIDlet`, `java/lang/System` (`out`),
/// `java/io/PrintStream`. Gọi [`register_minimal_natives`] kèm nạp class.
#[must_use]
pub fn minimal_native_class(name: &str) -> Option<Vec<u8>> {
    match name {
        MIDLET_CLASS => Some(emit_native_class(
            MIDLET_CLASS,
            Some("java/lang/Object"),
            &[
                ClassMethod {
                    name: "<init>".to_owned(),
                    descriptor: "()V".to_owned(),
                    access_flags: ACC_PUBLIC | ACC_NATIVE,
                    code: None,
                },
                ClassMethod {
                    name: "startApp".to_owned(),
                    descriptor: "()V".to_owned(),
                    access_flags: ACC_PUBLIC | ACC_NATIVE,
                    code: None,
                },
                ClassMethod {
                    name: "pauseApp".to_owned(),
                    descriptor: "()V".to_owned(),
                    access_flags: ACC_PROTECTED | ACC_NATIVE,
                    code: None,
                },
                ClassMethod {
                    name: "destroyApp".to_owned(),
                    descriptor: "(Z)V".to_owned(),
                    access_flags: ACC_PUBLIC | ACC_NATIVE,
                    code: None,
                },
            ],
        )),
        SYSTEM_CLASS => Some(emit_class_with_methods(
            SYSTEM_CLASS,
            Some("java/lang/Object"),
            ACC_PUBLIC | 0x0020, // ACC_SUPER
            &[ClassField {
                name: "out".to_owned(),
                descriptor: format!("L{PRINT_STREAM_CLASS};"),
                access_flags: ACC_PUBLIC | ACC_STATIC | 0x0010, // ACC_FINAL
            }],
            &[],
        )),
        PRINT_STREAM_CLASS => Some(emit_native_class(
            PRINT_STREAM_CLASS,
            Some("java/lang/Object"),
            &[ClassMethod {
                name: "println".to_owned(),
                descriptor: "(Ljava/lang/String;)V".to_owned(),
                access_flags: ACC_PUBLIC | ACC_NATIVE,
                code: None,
            }],
        )),
        _ => None,
    }
}

/// Đăng ký **tối thiểu** (issue #6, KHÔNG phải classlib #7) đủ Hello World
/// MIDlet chạy headless qua `ferrume-cli`. Không làm thêm.
///
/// - `javax/microedition/midlet/MIDlet.<init>()V` no-op
/// - `javax/microedition/midlet/MIDlet.startApp()V` no-op
/// - `javax/microedition/midlet/MIDlet.pauseApp()V` no-op
/// - `javax/microedition/midlet/MIDlet.destroyApp(Z)V` no-op
/// - `java/io/PrintStream.println(Ljava/lang/String;)V` in log ra stdout
///   (`java.lang.System.out`; minimal shim native, classlib đầy đủ issue #7)
pub fn register_minimal_natives(vm: &mut Vm<'_>) {
    // Nạp class skeleton tối thiểu (không classlib đầy đủ issue #7).
    for name in [MIDLET_CLASS, SYSTEM_CLASS, PRINT_STREAM_CLASS] {
        if let Some(bytes) = minimal_native_class(name) {
            vm.loader_mut().insert_system_class(name, bytes);
        }
    }
    let reg = vm.native_registry_mut();
    reg.register(MIDLET_CLASS, "<init>", "()V", native_noop);
    reg.register(MIDLET_CLASS, "startApp", "()V", native_noop);
    reg.register(MIDLET_CLASS, "pauseApp", "()V", native_noop);
    reg.register(MIDLET_CLASS, "destroyApp", "(Z)V", native_noop);
    reg.register(
        PRINT_STREAM_CLASS,
        "println",
        "(Ljava/lang/String;)V",
        native_println,
    );
}

/// Native no-op trả void.
fn native_noop(_vm: &mut Vm<'_>, _args: &[Value]) -> Result<Value, InterpError> {
    Ok(Value::Null)
}

/// `PrintStream.println(String)` headless: in log ra **stdout** + newline.
/// Native không block VM ngoài việc ghi stdout ngắn đồng bộ.
fn native_println(vm: &mut Vm<'_>, args: &[Value]) -> Result<Value, InterpError> {
    // invokevirtual: args[0]=`this`, args[1]=String. Native không block VM.
    let arg = args.get(1).or_else(|| args.first());
    let text = match arg {
        Some(v) => value_to_string(vm, v)?.unwrap_or_default(),
        None => String::new(),
    };
    let mut out = std::io::stdout().lock();
    writeln!(out, "{text}").map_err(|e| InterpError::Malformed {
        message: format!("native println: {e}"),
    })?;
    Ok(Value::Null)
}

/// Chuỗi Rust từ value string nếu lấy được.
fn value_to_string(vm: &Vm<'_>, v: &Value) -> Result<Option<String>, InterpError> {
    match v {
        Value::Reference(r) => Ok(match vm.heap().get(*r) {
            Some(HeapEntry::String(s)) => Some(s.clone()),
            _ => None,
        }),
        _ => Ok(None),
    }
}
