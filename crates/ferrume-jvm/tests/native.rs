//! Test issue #6: native method registry theo class + method + signature.
//!
//! Native method không được chặn VM. Minimal natives tối thiểu Hello World
//! MIDlet. `java/lang/Object.<init>` shim no-op issue #5 giữ nguyên.
//! Classlib đầy đủ CLDC/MIDP = issue #7, không làm ở đây.

use ferrume_jvm::classloader::classgen::{
    ACC_NATIVE, ACC_PUBLIC, ClassMethod, MinimalClass, emit_class_with_methods, emit_minimal_class,
};
use ferrume_jvm::classloader::{ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::native;
use ferrume_jvm::interpreter::{InterpError, Value, Vm};

fn loader_with(name: &str, bytes: Vec<u8>) -> ClassLoader {
    let mut lib = SystemClassLib::bundled();
    lib.insert(name, bytes);
    ClassLoader::new(lib)
}

/// Native: trả `a + b` cho `(II)I`; test args + return.
fn native_add(_vm: &mut Vm<'_>, args: &[Value]) -> Result<Value, InterpError> {
    let a = args.first().and_then(|v| v.as_int().ok()).unwrap_or(0);
    let b = args.get(1).and_then(|v| v.as_int().ok()).unwrap_or(0);
    Ok(Value::Int(a + b))
}

/// Native void no-op.
fn native_void(_vm: &mut Vm<'_>, _args: &[Value]) -> Result<Value, InterpError> {
    Ok(Value::Null)
}

/// Native không được chặn VM: đồng bộ, không blocking; trả ngay. Test native
/// được `&mut Vm` để cấp phát heap, không hold borrow.
fn native_make_string(vm: &mut Vm<'_>, args: &[Value]) -> Result<Value, InterpError> {
    let _ = args;
    // cấp phát string trên heap rồi trả về; native không block VM.
    let r = vm.heap_mut().alloc_string("from-native".to_owned())?;
    Ok(Value::Reference(r))
}

#[test]
fn native_registered_by_class_name_signature() {
    let bytes = emit_class_with_methods(
        "Nat",
        Some("java/lang/Object"),
        ACC_PUBLIC,
        &[],
        &[ClassMethod {
            name: "add".to_owned(),
            descriptor: "(II)I".to_owned(),
            access_flags: ACC_PUBLIC | ACC_NATIVE,
            code: None, // native không có Code
        }],
    );
    let mut loader = loader_with("Nat", bytes);
    let mut vm = Vm::new(&mut loader);
    vm.register_native("Nat", "add", "(II)I", native_add);

    let r = vm
        .invoke_static("Nat", "add", "(II)I", vec![Value::Int(2), Value::Int(3)])
        .unwrap();
    assert_eq!(r, Value::Int(5));
}

#[test]
fn native_registered_without_method_in_classfile() {
    // method không khai trong class file; registry vẫn khớp class+name+sig.
    let mut loader = loader_with("Nat", emit_minimal_class(&MinimalClass::app("Nat")));
    let mut vm = Vm::new(&mut loader);
    vm.register_native("Nat", "doIt", "()V", native_void);
    vm.invoke_static("Nat", "doIt", "()V", vec![]).unwrap();
}

#[test]
fn native_keyed_by_signature_not_just_name() {
    let bytes = emit_class_with_methods(
        "Nat",
        Some("java/lang/Object"),
        ACC_PUBLIC,
        &[],
        &[ClassMethod {
            name: "f".to_owned(),
            descriptor: "(II)I".to_owned(),
            access_flags: ACC_PUBLIC | ACC_NATIVE,
            code: None,
        }],
    );
    let mut loader = loader_with("Nat", bytes);
    let mut vm = Vm::new(&mut loader);
    // register sai signature `f(I)I` -> không khớp `f(II)I`; không Code -> NoCode.
    vm.register_native("Nat", "f", "(I)I", native_add);
    let err = vm
        .invoke_static("Nat", "f", "(II)I", vec![Value::Int(1), Value::Int(2)])
        .unwrap_err();
    assert!(matches!(err, InterpError::NoCode { .. }), "got {err}");
}

#[test]
fn native_not_registered_no_code_is_error_not_crash() {
    let bytes = emit_class_with_methods(
        "Nat",
        Some("java/lang/Object"),
        ACC_PUBLIC,
        &[],
        &[ClassMethod {
            name: "n".to_owned(),
            descriptor: "()V".to_owned(),
            access_flags: ACC_PUBLIC | ACC_NATIVE,
            code: None,
        }],
    );
    let mut loader = loader_with("Nat", bytes);
    let mut vm = Vm::new(&mut loader);
    let err = vm.invoke_static("Nat", "n", "()V", vec![]).unwrap_err();
    assert!(matches!(err, InterpError::NoCode { .. }), "got {err}");
}

#[test]
fn native_can_allocate_and_return() {
    let mut loader = loader_with("Nat", emit_minimal_class(&MinimalClass::app("Nat")));
    let mut vm = Vm::new(&mut loader);
    vm.register_native("Nat", "make", "()Ljava/lang/String;", native_make_string);
    let r = vm
        .invoke_static("Nat", "make", "()Ljava/lang/String;", vec![])
        .unwrap();
    let Value::Reference(obj) = r else {
        panic!("not a reference")
    };
    match vm.heap().get(obj) {
        Some(ferrume_jvm::interpreter::HeapEntry::String(s)) => assert_eq!(s, "from-native"),
        other => panic!("got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// minimal natives cho Hello World MIDlet (issue #6, KHÔNG classlib #7)
// ---------------------------------------------------------------------------

#[test]
fn register_minimal_natives_registers_required_set() {
    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    let mut vm = Vm::new(&mut loader);
    native::register_minimal_natives(&mut vm);
    let reg = vm.native_registry();
    // javax.microedition.midlet.MIDlet lifecycle
    assert!(
        reg.get("javax/microedition/midlet/MIDlet", "<init>", "()V")
            .is_some()
    );
    assert!(
        reg.get("javax/microedition/midlet/MIDlet", "startApp", "()V")
            .is_some()
    );
    assert!(
        reg.get("javax/microedition/midlet/MIDlet", "pauseApp", "()V")
            .is_some()
    );
    assert!(
        reg.get("javax/microedition/midlet/MIDlet", "destroyApp", "(Z)V")
            .is_some()
    );
    // `java/io/PrintStream.println` đã chuyển sang classlib #7 (`java.io`).
    assert!(
        reg.get("java/io/PrintStream", "println", "(Ljava/lang/String;)V")
            .is_some()
    );
}

// ---------------------------------------------------------------------------
// `java/lang/Object.<init>` shim issue #5 đã bỏ issue #7: Object `<init>` thật
// ---------------------------------------------------------------------------

#[test]
fn object_init_issue7_real_method_no_shim() {
    let mut loader = loader_with("T", emit_minimal_class(&MinimalClass::app("T")));
    let mut vm = Vm::new(&mut loader);
    // issue #7: classlib sẵn sinh java/lang/Object.<init>()V thật; không shim.
    // invokespecial java/lang/Object.<init>()V hoạt động, không panic.
    let obj = vm.new_object("T").unwrap();
    vm.invoke_virtual(
        "java/lang/Object",
        "<init>",
        "()V",
        obj,
        vec![],
        ferrume_jvm::interpreter::InvokeKindKind::Special,
    )
    .unwrap();
}

#[test]
fn native_payload_is_collected_with_owner_before_slot_reuse() {
    use std::cell::Cell;
    use std::rc::Rc;

    struct Payload(Rc<Cell<bool>>);
    impl Drop for Payload {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    let object = vm.new_object("java/lang/Object").unwrap();
    let reference = object.as_reference().unwrap().unwrap();
    let dropped = Rc::new(Cell::new(false));
    assert!(vm.attach_native(reference, Payload(dropped.clone())));
    vm.retain_external_root(&object);
    vm.collect_garbage();
    assert!(!dropped.get());
    vm.release_external_root(&object);
    vm.collect_garbage();
    assert!(dropped.get());
    assert!(vm.native_object::<Payload>(reference).is_none());
    let next = vm.new_object("java/lang/Object").unwrap();
    assert!(
        vm.native_object::<Payload>(next.as_reference().unwrap().unwrap())
            .is_none()
    );
}

#[test]
fn base_native_does_not_replace_java_override() {
    use ferrume_jvm::classloader::classgen::ClassCode;
    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.insert_system_class(
        "Base",
        emit_class_with_methods(
            "Base",
            Some("java/lang/Object"),
            ACC_PUBLIC,
            &[],
            &[ClassMethod {
                name: "value".into(),
                descriptor: "()I".into(),
                access_flags: ACC_PUBLIC | ACC_NATIVE,
                code: None,
            }],
        ),
    );
    loader.insert_system_class(
        "Child",
        emit_class_with_methods(
            "Child",
            Some("Base"),
            ACC_PUBLIC,
            &[],
            &[ClassMethod {
                name: "value".into(),
                descriptor: "()I".into(),
                access_flags: ACC_PUBLIC,
                code: Some(ClassCode::simple(vec![0x08, 0xac])),
            }],
        ),
    );
    let mut vm = Vm::new(&mut loader);
    vm.register_native("Base", "value", "()I", |_vm, _args| Ok(Value::Int(99)));
    let receiver = vm.new_object("Child").unwrap();
    assert_eq!(
        vm.invoke_virtual(
            "Base",
            "value",
            "()I",
            receiver,
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual
        )
        .unwrap(),
        Value::Int(5)
    );
}
