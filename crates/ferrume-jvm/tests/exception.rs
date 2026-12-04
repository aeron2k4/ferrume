//! Test issue #6: exception table + unwind + `athrow`.
//!
//! Giới hạn ghi rõ: exception Java (`athrow`) match class hierarchy class đã
//! load; không frame nào có handler → `UncaughtException`; `athrow` null →
//! `NullReference`; **lỗi VM tự sinh (chia 0, null, index, cast sai...) GIỮ
//! NGUYÊN `InterpError`, KHÔNG catch được bằng exception table Java** (#6,
//! trước classlib `java.lang.*` issue #7).

use ferrume_jvm::classfile::attribute::ExceptionHandler;
use ferrume_jvm::classloader::classgen::{
    ACC_PUBLIC, ClassCode, ClassMethod, GenException, MinimalClass, emit_class_with_methods,
    emit_minimal_class,
};
use ferrume_jvm::classloader::{ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::opcode as op;
use ferrume_jvm::interpreter::{InterpError, Value, Vm};

// ---------------------------------------------------------------------------
// helper
// ---------------------------------------------------------------------------

const RETURN: u8 = 0xb1;
const ALOAD_0: u8 = 0x2a;
const ICONST_1: u8 = 0x04;
const ANEWARRAY: u8 = 0xbd;
const ATHROW: u8 = 0xbf;

fn loader_with_class(name: &str, bytes: Vec<u8>) -> ClassLoader {
    let mut lib = SystemClassLib::bundled();
    lib.insert(name, bytes);
    ClassLoader::new(lib)
}

/// CP class index của `java/lang/Object` trong class sinh (super).
const OBJECT_CP: u16 = 4; // CP: 1=name,2=this,3=superName,4=Object

/// Class `name extends base` + method `run()V`.
fn class_with_run(
    name: &str,
    base: Option<&str>,
    run_code: Vec<u8>,
    exception_table: Vec<GenException>,
    max_stack: u16,
    extra_methods: &[ClassMethod],
) -> Vec<u8> {
    let mut methods = vec![ClassMethod {
        name: "run".to_owned(),
        descriptor: "()V".to_owned(),
        access_flags: ACC_PUBLIC,
        code: Some(ClassCode {
            max_stack,
            max_locals: 1,
            code: run_code,
            exception_table,
        }),
    }];
    methods.extend_from_slice(extra_methods);
    emit_class_with_methods(
        name,
        base.or(Some("java/lang/Object")),
        ACC_PUBLIC,
        &[],
        &methods,
    )
}

// ---------------------------------------------------------------------------
// athrow + exception table trong cùng method
// ---------------------------------------------------------------------------

#[test]
fn athrow_caught_by_matching_handler_same_method() {
    // run: iconst_1; anewarray Object; athrow; handler(pop; return)
    // exception table [0, end) catch any -> handler
    // thrown = array (không cần class Throwable); catch_type 0 = any.
    let code = vec![
        ICONST_1, // 0
        ANEWARRAY,
        0x00,
        OBJECT_CP as u8, // 1..3
        ATHROW,          // 4
        // handler at 5:
        op::POP,
        RETURN,
    ];
    let exc = vec![GenException {
        start_pc: 0,
        end_pc: 5,
        handler_pc: 5,
        catch_type: None, // 0 = any
    }];
    let bytes = class_with_run("T", None, code, exc, 2, &[]);
    let mut loader = loader_with_class("T", bytes);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("T").unwrap();
    // không panic; handler chạy.
    vm.invoke_virtual(
        "T",
        "run",
        "()V",
        obj,
        vec![],
        ferrume_jvm::interpreter::InvokeKindKind::Virtual,
    )
    .unwrap();
}

#[test]
fn handler_pc_range_start_inclusive_end_exclusive() {
    // athrow pc=4; table [0,4) KHÔNG chứa 4 -> không khớp -> Uncaught.
    let code = vec![
        ICONST_1,
        ANEWARRAY,
        0x00,
        OBJECT_CP as u8,
        ATHROW,
        op::POP,
        RETURN,
    ];
    let exc = vec![GenException {
        start_pc: 0,
        end_pc: 4,
        handler_pc: 5,
        catch_type: None,
    }];
    let bytes = class_with_run("T", None, code, exc, 2, &[]);
    let mut loader = loader_with_class("T", bytes);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("T").unwrap();
    let err = vm
        .invoke_virtual(
            "T",
            "run",
            "()V",
            obj,
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual,
        )
        .unwrap_err();
    assert!(
        matches!(err, InterpError::UncaughtException { .. }),
        "got {err}"
    );
}

// ---------------------------------------------------------------------------
// class hierarchy matching (`this` thrown; handler catch base/subclass)
// ---------------------------------------------------------------------------

#[test]
fn handler_matches_class_hierarchy_subclass_thrown_catch_base() {
    // class Sub extends Base; run: aload_0; athrow; handler(pop; return)
    // catch type = Base (super class) -> khớp vì Sub instanceof Base.
    // CP class Base emitted. index: 1=name,2=Base,... find Base index.
    let name = "Sub";
    let base = "Base";
    // emit Base trước.
    let base_bytes = emit_minimal_class(&MinimalClass::app("Base"));
    let sub_bytes = class_with_run(
        name,
        Some(base),
        vec![ALOAD_0, ATHROW, op::POP, RETURN],
        vec![GenException {
            start_pc: 0,
            end_pc: 2,
            handler_pc: 2,
            catch_type: Some("Base".to_owned()), // khớp super
        }],
        1,
        &[],
    );
    let mut lib = SystemClassLib::bundled();
    lib.insert("Base", base_bytes);
    lib.insert("Sub", sub_bytes);
    let mut loader = ClassLoader::new(lib);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("Sub").unwrap();
    vm.invoke_virtual(
        "Sub",
        "run",
        "()V",
        obj,
        vec![],
        ferrume_jvm::interpreter::InvokeKindKind::Virtual,
    )
    .unwrap();
}

#[test]
fn handler_not_matching_class_falls_through_to_uncaught() {
    // thrown Sub; handler catch unrelated class Other -> không khớp.
    let sub_bytes = class_with_run(
        "Sub",
        Some("java/lang/Object"),
        vec![ALOAD_0, ATHROW, op::POP, RETURN],
        vec![GenException {
            start_pc: 0,
            end_pc: 2,
            handler_pc: 2,
            catch_type: Some("Other".to_owned()),
        }],
        1,
        &[],
    );
    let mut lib = SystemClassLib::bundled();
    lib.insert("Sub", sub_bytes);
    lib.insert("Other", emit_minimal_class(&MinimalClass::app("Other")));
    let mut loader = ClassLoader::new(lib);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("Sub").unwrap();
    let err = vm
        .invoke_virtual(
            "Sub",
            "run",
            "()V",
            obj,
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual,
        )
        .unwrap_err();
    match err {
        InterpError::UncaughtException { class, .. } => assert_eq!(class, "Sub"),
        other => panic!("got {other}"),
    }
}

// ---------------------------------------------------------------------------
// athrow null
// ---------------------------------------------------------------------------

#[test]
fn athrow_null_is_null_reference_not_crash() {
    let code = vec![op::ACONST_NULL, ATHROW];
    let bytes = class_with_run("T", None, code, vec![], 1, &[]);
    let mut loader = loader_with_class("T", bytes);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("T").unwrap();
    let err = vm
        .invoke_virtual(
            "T",
            "run",
            "()V",
            obj,
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual,
        )
        .unwrap_err();
    assert!(
        matches!(err, InterpError::NullReference { .. }),
        "got {err}"
    );
}

// ---------------------------------------------------------------------------
// không handler -> UncaughtException (class + message nếu lấy được)
// ---------------------------------------------------------------------------

#[test]
fn uncaught_exception_reports_class_no_crash() {
    let code = vec![ALOAD_0, ATHROW];
    let bytes = class_with_run("MyException", None, code, vec![], 1, &[]);
    let mut loader = loader_with_class("MyException", bytes);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("MyException").unwrap();
    let err = vm
        .invoke_virtual(
            "MyException",
            "run",
            "()V",
            obj,
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual,
        )
        .unwrap_err();
    match err {
        InterpError::UncaughtException { class, .. } => assert_eq!(class, "MyException"),
        other => panic!("got {other}"),
    }
}

// ---------------------------------------------------------------------------
// lỗi VM tự sinh KHÔNG catch được bằng exception table (giữ InterpError)
// ---------------------------------------------------------------------------

#[test]
fn vm_generated_arithmetic_error_not_catchable() {
    // run: iconst_1; iconst_0; idiv; pop; return — chia 0; table catch any.
    const IDIV: u8 = 0x6c;
    let code = vec![ICONST_1, op::ICONST_0, IDIV, op::POP, RETURN, RETURN];
    // handler = pc 5 (return); nhưng lỗi VM tự sinh KHÔNG match table.
    let exc = vec![GenException {
        start_pc: 0,
        end_pc: 3,
        handler_pc: 5,
        catch_type: None,
    }];
    let bytes = class_with_run("T", None, code, exc, 2, &[]);
    let mut loader = loader_with_class("T", bytes);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("T").unwrap();
    let err = vm
        .invoke_virtual(
            "T",
            "run",
            "()V",
            obj,
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual,
        )
        .unwrap_err();
    assert!(
        matches!(err, InterpError::Arithmetic { .. }),
        "VM error stays InterpError, got {err}"
    );
}

#[test]
fn vm_generated_null_reference_not_catchable() {
    // aload_0 replaced: null invoke... dùng array store null... đơn giản:
    // null; invokevirtual không... dùng getfield null -> NullReference, table any.
    // run: aconst_null; pop trick không; dùng arraylength null.
    const ARRAYLENGTH: u8 = 0xbe;
    let code = vec![op::ACONST_NULL, ARRAYLENGTH, op::POP, RETURN, RETURN];
    let exc = vec![GenException {
        start_pc: 0,
        end_pc: 2,
        handler_pc: 4,
        catch_type: None,
    }];
    let bytes = class_with_run("T", None, code, exc, 2, &[]);
    let mut loader = loader_with_class("T", bytes);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("T").unwrap();
    let err = vm
        .invoke_virtual(
            "T",
            "run",
            "()V",
            obj,
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual,
        )
        .unwrap_err();
    assert!(
        matches!(err, InterpError::NullReference { .. }),
        "got {err}"
    );
}

// ---------------------------------------------------------------------------
// finally-style: catch_type 0 khớp mọi
// ---------------------------------------------------------------------------

#[test]
fn catch_type_zero_matches_any() {
    let code = vec![ALOAD_0, ATHROW, op::POP, RETURN];
    let exc = vec![GenException {
        start_pc: 0,
        end_pc: 2,
        handler_pc: 2,
        catch_type: None,
    }];
    let bytes = class_with_run("Whatever", None, code, exc, 1, &[]);
    let mut loader = loader_with_class("Whatever", bytes);
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("Whatever").unwrap();
    vm.invoke_virtual(
        "Whatever",
        "run",
        "()V",
        obj,
        vec![],
        ferrume_jvm::interpreter::InvokeKindKind::Virtual,
    )
    .unwrap();
}

// ---------------------------------------------------------------------------
// `ExceptionHandler` từ classfile parser dùng thẳng (format JVMS)
// ---------------------------------------------------------------------------

#[test]
fn exception_handler_format_fields() {
    let h = ExceptionHandler {
        start_pc: 0,
        end_pc: 2,
        handler_pc: 3,
        catch_type: 0,
    };
    assert_eq!(h.start_pc, 0);
    assert_eq!(h.end_pc, 2);
    assert_eq!(h.handler_pc, 3);
    assert_eq!(h.catch_type, 0);
}

// keep imports used
#[allow(dead_code)]
fn _use(_: Value) {}

// ---------------------------------------------------------------------------
// unwinding across frames: callee throws, handler in caller
// ---------------------------------------------------------------------------

const INVOKEVIRTUAL: u8 = 0xb6;

/// Hand-assembled class `Cross` extends Object:
///   `thrower()V`: iconst_1; anewarray Object; athrow
///   `run()V`: aload_0; invokevirtual Cross.thrower()V; return
///      + exception table [0,3) any -> handler `pop; return`
fn emit_cross_frame_class() -> Vec<u8> {
    // CP indices:
    // 1 Utf8 Cross, 2 Class Cross, 3 Utf8 Object, 4 Class Object,
    // 5 Utf8 thrower, 6 Utf8 ()V, 7 NameAndType thrower ()V, 8 Methodref Cross.thrower,
    // 9 Utf8 run, 10 Utf8 Code
    fn utf8(out: &mut Vec<u8>, s: &str) {
        out.push(1);
        out.extend_from_slice(&(s.len() as u16).to_be_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    fn class(out: &mut Vec<u8>, name_index: u16) {
        out.push(7);
        out.extend_from_slice(&name_index.to_be_bytes());
    }

    let mut cp = Vec::new();
    utf8(&mut cp, "Cross"); // 1
    class(&mut cp, 1); // 2
    utf8(&mut cp, "java/lang/Object"); // 3
    class(&mut cp, 3); // 4
    utf8(&mut cp, "thrower"); // 5
    utf8(&mut cp, "()V"); // 6
    cp.push(12); // 7 NameAndType
    cp.extend_from_slice(&5u16.to_be_bytes());
    cp.extend_from_slice(&6u16.to_be_bytes());
    cp.push(10); // 8 Methodref
    cp.extend_from_slice(&2u16.to_be_bytes());
    cp.extend_from_slice(&7u16.to_be_bytes());
    utf8(&mut cp, "run"); // 9
    utf8(&mut cp, "Code"); // 10
    let cp_count = 11u16;

    let mut out = Vec::new();
    out.extend_from_slice(&0xCAFE_BABEu32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&48u16.to_be_bytes());
    out.extend_from_slice(&cp_count.to_be_bytes());
    out.extend_from_slice(&cp);
    out.extend_from_slice(&0x0021u16.to_be_bytes()); // ACC_PUBLIC|ACC_SUPER
    out.extend_from_slice(&2u16.to_be_bytes()); // this
    out.extend_from_slice(&4u16.to_be_bytes()); // super Object
    out.extend_from_slice(&0u16.to_be_bytes()); // interfaces
    out.extend_from_slice(&0u16.to_be_bytes()); // fields
    out.extend_from_slice(&2u16.to_be_bytes()); // methods

    // method thrower
    fn method(
        out: &mut Vec<u8>,
        name_index: u16,
        desc_index: u16,
        code_attr_name: u16,
        code: &[u8],
        max_stack: u16,
        exc: &[(u16, u16, u16, u16)],
    ) {
        out.extend_from_slice(&0x0001u16.to_be_bytes()); // public
        out.extend_from_slice(&name_index.to_be_bytes());
        out.extend_from_slice(&desc_index.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes()); // attributes
        out.extend_from_slice(&code_attr_name.to_be_bytes());
        let attr_len = 2 + 2 + 4 + (code.len() as u32) + 2 + (exc.len() as u32 * 8) + 2;
        out.extend_from_slice(&attr_len.to_be_bytes());
        out.extend_from_slice(&max_stack.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes()); // max_locals
        out.extend_from_slice(&(code.len() as u32).to_be_bytes());
        out.extend_from_slice(code);
        out.extend_from_slice(&(exc.len() as u16).to_be_bytes());
        for (s, e, h, c) in exc {
            out.extend_from_slice(&s.to_be_bytes());
            out.extend_from_slice(&e.to_be_bytes());
            out.extend_from_slice(&h.to_be_bytes());
            out.extend_from_slice(&c.to_be_bytes());
        }
        out.extend_from_slice(&0u16.to_be_bytes());
    }

    // thrower(): iconst_1; anewarray Object(4); athrow
    method(
        &mut out,
        5,
        6,
        10,
        &[ICONST_1, ANEWARRAY, 0x00, 0x04, ATHROW],
        1,
        &[],
    );
    // run(): aload_0; invokevirtual Cross.thrower(8); return; handler pop;return
    // invoke length 3 -> end_pc=3; handler at 4
    method(
        &mut out,
        9,
        6,
        10,
        &[ALOAD_0, INVOKEVIRTUAL, 0x00, 0x08, RETURN, op::POP, RETURN],
        1,
        &[(0, 3, 4, 0)],
    );

    out.extend_from_slice(&0u16.to_be_bytes()); // class attributes
    out
}

#[test]
fn exception_unwinds_across_frames_to_caller_handler() {
    let mut loader = loader_with_class("Cross", emit_cross_frame_class());
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("Cross").unwrap();
    vm.invoke_virtual(
        "Cross",
        "run",
        "()V",
        obj,
        vec![],
        ferrume_jvm::interpreter::InvokeKindKind::Virtual,
    )
    .unwrap();
}

#[test]
fn exception_unwinds_all_frames_when_no_handler() {
    // gọi thẳng `thrower` (không caller handler) -> Uncaught.
    let mut loader = loader_with_class("Cross", emit_cross_frame_class());
    let mut vm = Vm::new(&mut loader);
    let obj = vm.new_object("Cross").unwrap();
    let err = vm
        .invoke_virtual(
            "Cross",
            "thrower",
            "()V",
            obj,
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual,
        )
        .unwrap_err();
    assert!(
        matches!(err, InterpError::UncaughtException { .. }),
        "got {err}"
    );
}
