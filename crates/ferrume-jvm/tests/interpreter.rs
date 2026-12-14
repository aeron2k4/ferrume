//! Test interpreter issue #5: bytecode viết tay (kiểm tra stack + local sau
//! chạy) + method Java đơn giản biên dịch `javac --release 8` (số học, vòng
//! lặp, gọi method). Class file mẫu nhúng hex (không commit binary).

use ferrume_jvm::classloader::classgen::{MinimalClass, emit_minimal_class};
use ferrume_jvm::classloader::{ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::{Value, Vm, opcode as op};

// ---------------------------------------------------------------------------
// helper
// ---------------------------------------------------------------------------

const SIMPLE_HEX: &str = include_str!("interpreter_simple.hex.txt");

fn hex_decode(hex: &str) -> Vec<u8> {
    let hex: Vec<u8> = hex.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    assert!(hex.len().is_multiple_of(2), "hex length even");
    hex.as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let hi = hex_val(pair[0]);
            let lo = hex_val(pair[1]);
            (hi << 4) | lo
        })
        .collect()
}

fn hex_val(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => panic!("invalid hex digit"),
    }
}

/// Loader với class `T` tối thiểu đã nạp (cho CP + class context).
fn loader_with_empty(name: &str) -> ClassLoader {
    let bytes = emit_minimal_class(&MinimalClass::app(name));
    let mut lib = SystemClassLib::bundled();
    lib.insert(name, bytes);
    let mut loader = ClassLoader::new(lib);
    loader.load(name).unwrap();
    loader
}

// ---------------------------------------------------------------------------
// bytecode viết tay: so trạng thái stack + biến cục bộ
// ---------------------------------------------------------------------------

#[test]
fn execution_timeout_is_opt_in_and_resets_between_dispatches() {
    use ferrume_jvm::interpreter::InterpError;
    use std::time::Duration;

    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    let code = vec![op::NOP; 100_000];
    vm.run_code("T", code.clone(), vec![], 1).unwrap();
    vm.set_execution_timeout(Duration::ZERO);
    assert!(matches!(
        vm.run_code("T", code, vec![], 1),
        Err(InterpError::ExecutionTimeout)
    ));
    vm.set_execution_timeout(Duration::from_secs(1));
    vm.run_code("T", vec![op::RETURN], vec![], 1).unwrap();
}

#[test]
fn handwritten_arithmetic_stack_and_locals() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // iload_0; iload_1; iadd; istore_2; iload_2; iconst_1; iadd  (no return -> natural end)
    let code = vec![
        op::ILOAD_0,
        op::ILOAD_1,
        op::IADD,
        op::ISTORE_2, // local2 = a+b
        op::ILOAD_2,
        op::ICONST_1,
        op::IADD, // push local2 + 1
    ];
    let locals = vec![Some(Value::Int(10)), Some(Value::Int(5)), None];
    let exec = vm.run_code("T", code, locals, 8).unwrap();

    // locals[0]=10, locals[1]=5, locals[2]=15
    assert_eq!(exec.frame.locals[0], Some(Value::Int(10)));
    assert_eq!(exec.frame.locals[1], Some(Value::Int(5)));
    assert_eq!(exec.frame.locals[2], Some(Value::Int(15)));
    // operand stack cuối: [16]
    assert_eq!(exec.frame.operand_stack, vec![Value::Int(16)]);
    assert_eq!(exec.return_value, None);
}

#[test]
fn handwritten_constants_and_branch() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // constants: iconst_3; bipush 200; sipush 256
    let exec = vm
        .run_code(
            "T",
            vec![op::ICONST_3, op::BIPUSH, 200u8, op::SIPUSH, 0x01, 0x00],
            vec![],
            8,
        )
        .unwrap();
    assert_eq!(
        exec.frame.operand_stack,
        vec![Value::Int(3), Value::Int(-56), Value::Int(256)]
    );

    // branch: iconst_0; ifeq -> push iconst_1 ; else iconst_2
    let mut loader2 = loader_with_empty("T");
    let mut vm2 = Vm::new(&mut loader2);
    let code = vec![
        op::ICONST_0, // 0
        op::IFEQ,
        0x00,
        0x07,         // 1..3 -> 8
        op::ICONST_2, // 4
        op::GOTO,
        0x00,
        0x03, // 5..7 -> 8
        op::ICONST_1, // 8
              // 9 end
    ];
    let exec = vm2.run_code("T", code, vec![], 8).unwrap();
    assert_eq!(exec.frame.operand_stack, vec![Value::Int(1)]);
}

#[test]
fn handwritten_branch_loop_locals() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // sum=0; while(n>0){ sum+=n; n--; } ; push sum
    let code = vec![
        op::ICONST_0, // 0
        op::ISTORE_1, // 1
        op::ILOAD_0,  // 2
        op::IFLE,
        0x00,
        13,           // 3..5 -> 16
        op::ILOAD_1,  // 6
        op::ILOAD_0,  // 7
        op::IADD,     // 8
        op::ISTORE_1, // 9
        op::IINC,
        0x00,
        0xff, // 10..12 n--
        op::GOTO,
        0xff,
        0xf5,        // off=-11
        op::ILOAD_1, // 16
    ];
    // fix goto bytes
    let mut code = code;
    let off: i16 = 2 - 13;
    code[14] = ((off as u16) >> 8) as u8;
    code[15] = (off as u16 & 0xff) as u8;
    let exec = vm
        .run_code("T", code, vec![Some(Value::Int(5)), None], 16)
        .unwrap();
    assert_eq!(exec.frame.locals[1], Some(Value::Int(15)));
    assert_eq!(exec.frame.operand_stack, vec![Value::Int(15)]);
}

#[test]
fn handwritten_dup_and_pop_stack_ops() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // bipush 7; dup; pop -> [7]; iconst_3; dup_x1 -> [3,7,3]
    let exec = vm
        .run_code(
            "T",
            vec![op::BIPUSH, 7, op::DUP, op::POP, op::ICONST_3, op::DUP_X1],
            vec![],
            8,
        )
        .unwrap();
    assert_eq!(
        exec.frame.operand_stack,
        vec![Value::Int(3), Value::Int(7), Value::Int(3)]
    );
}

// ---------------------------------------------------------------------------
// method Java đơn giản biên dịch javac --release 8
// ---------------------------------------------------------------------------

fn loader_with_simple() -> ClassLoader {
    let bytes = hex_decode(SIMPLE_HEX);
    let mut lib = SystemClassLib::bundled();
    lib.insert("Simple", bytes);
    ClassLoader::new(lib)
}

#[test]
fn javac_compiled_arithmetic() {
    let mut loader = loader_with_simple();
    let mut vm = Vm::new(&mut loader);
    let r = vm
        .invoke_static("Simple", "add", "(II)I", vec![Value::Int(7), Value::Int(9)])
        .unwrap();
    assert_eq!(r, Value::Int(16));
}

#[test]
fn javac_compiled_loop() {
    let mut loader = loader_with_simple();
    let mut vm = Vm::new(&mut loader);
    // sum(100) = 4950
    let r = vm
        .invoke_static("Simple", "sum", "(I)I", vec![Value::Int(100)])
        .unwrap();
    assert_eq!(r, Value::Int(4950));
    // sum(0)=0
    let r = vm
        .invoke_static("Simple", "sum", "(I)I", vec![Value::Int(0)])
        .unwrap();
    assert_eq!(r, Value::Int(0));
}

#[test]
fn javac_compiled_method_call_recursion() {
    let mut loader = loader_with_simple();
    let mut vm = Vm::new(&mut loader);
    let r = vm
        .invoke_static("Simple", "fact", "(I)I", vec![Value::Int(5)])
        .unwrap();
    assert_eq!(r, Value::Int(120));
    let r = vm
        .invoke_static("Simple", "fact", "(I)I", vec![Value::Int(0)])
        .unwrap();
    assert_eq!(r, Value::Int(1));
}

// ---------------------------------------------------------------------------
// tạo object / mảng / field / monitor (phạm vi issue #5)
// ---------------------------------------------------------------------------

use ferrume_jvm::interpreter::{HeapEntry, InvokeKindKind};

const COUNTER_HEX: &str = include_str!("interpreter_counter.hex.txt");

fn loader_with_counter() -> ClassLoader {
    let bytes = hex_decode(COUNTER_HEX);
    let mut lib = SystemClassLib::bundled();
    lib.insert("Counter", bytes);
    ClassLoader::new(lib)
}

#[test]
fn handwritten_new_object_and_instanceof() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // new T  -> object ref
    let exec = vm
        .run_code("T", vec![op::NEW, 0x00, 0x02], vec![], 8)
        .unwrap();
    assert_eq!(exec.frame.operand_stack.len(), 1);
    assert!(matches!(exec.frame.operand_stack[0], Value::Reference(_)));
    assert!(
        vm.heap()
            .entries()
            .iter()
            .any(|e| matches!(e, HeapEntry::Object(o) if o.class_name=="T"))
    );
}

#[test]
fn handwritten_arrays() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // iconst_3; newarray INT; dup; iconst_0; bipush 42; iastore; iconst_0; iaload; arraylength...
    let code = vec![
        op::ICONST_3,
        op::NEWARRAY,
        op::T_INT, // arr len3
        op::DUP,
        op::ICONST_0,
        op::BIPUSH,
        42,
        op::IASTORE, // arr[0]=42
        op::DUP,
        op::ICONST_0,
        op::IALOAD, // push arr[0]=42 -> [arr,42]
    ];
    let exec = vm.run_code("T", code, vec![], 16).unwrap();
    assert_eq!(exec.frame.operand_stack.last(), Some(&Value::Int(42)));
    // arraylength
    let mut loader2 = loader_with_empty("T");
    let mut vm2 = Vm::new(&mut loader2);
    let exec = vm2
        .run_code(
            "T",
            vec![op::ICONST_3, op::NEWARRAY, op::T_INT, op::ARRAYLENGTH],
            vec![],
            8,
        )
        .unwrap();
    assert_eq!(exec.frame.operand_stack, vec![Value::Int(3)]);
}

#[test]
fn handwritten_monitor_basic() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // new T; dup; monitorenter; monitorexit
    let exec = vm
        .run_code(
            "T",
            vec![
                op::NEW,
                0x00,
                0x02,
                op::DUP,
                op::MONITORENTER,
                op::MONITOREXIT,
            ],
            vec![],
            8,
        )
        .unwrap();
    assert!(exec.frame.operand_stack.is_empty());
    assert!(vm.monitors().is_empty(), "monitor released");
}

#[test]
fn handwritten_dup2_pop2_long() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // lconst_1; dup2 -> [1L,1L]; pop2 -> [1L]
    let exec = vm
        .run_code("T", vec![op::LCONST_1, op::DUP2, op::POP2], vec![], 8)
        .unwrap();
    assert_eq!(exec.frame.operand_stack, vec![Value::Long(1)]);
    // lconst_0; lconst_1; ladd
    let mut loader2 = loader_with_empty("T");
    let mut vm2 = Vm::new(&mut loader2);
    let exec = vm2
        .run_code("T", vec![op::LCONST_0, op::LCONST_1, op::LADD], vec![], 8)
        .unwrap();
    assert_eq!(exec.frame.operand_stack, vec![Value::Long(1)]);
}

#[test]
fn handwritten_tableswitch() {
    let mut loader = loader_with_empty("T");
    let mut vm = Vm::new(&mut loader);
    // key=1; tableswitch low=0 high=2; case1 -> bipush 11
    let base = 1usize; // op_pc of tableswitch
    let table_start = 4usize; // pad to 4-byte boundary after opcode
    let n_cases = 3;
    let table_len = 12 + 4 * n_cases; // default + low + high + cases
    let after = table_start + table_len;
    let mut code = vec![op::ICONST_1, op::TABLESWITCH, 0, 0];
    let mut table = Vec::new();
    table.extend_from_slice(&((after as i32 + 6) - base as i32).to_be_bytes()); // default -> case2+1 slot
    table.extend_from_slice(&0i32.to_be_bytes()); // low
    table.extend_from_slice(&2i32.to_be_bytes()); // high
    table.extend_from_slice(&((after as i32) - base as i32).to_be_bytes()); // case0
    table.extend_from_slice(&((after as i32 + 2) - base as i32).to_be_bytes()); // case1
    table.extend_from_slice(&((after as i32 + 4) - base as i32).to_be_bytes()); // case2
    code.extend_from_slice(&table);
    code.push(op::BIPUSH);
    code.push(10); // case0
    code.push(op::BIPUSH);
    code.push(11); // case1 <- key==1
    code.push(op::BIPUSH);
    code.push(12); // case2
    code.push(op::BIPUSH);
    code.push(13); // default
    let exec = vm.run_code("T", code, vec![], 16).unwrap();
    assert_eq!(
        exec.frame.operand_stack.first(),
        Some(&Value::Int(11)),
        "key==1 -> case1"
    );
}

// ---------------------------------------------------------------------------
// javac: objekt + invokevirtual + field
// ---------------------------------------------------------------------------

#[test]
fn javac_compiled_object_and_invokevirtual() {
    let mut loader = loader_with_counter();
    let mut vm = Vm::new(&mut loader);

    // construct Counter() -> inc -> get == 2
    let obj = vm.new_object("Counter").unwrap();
    // call <init>()V
    vm.invoke_virtual(
        "Counter",
        "<init>",
        "()V",
        obj.clone(),
        vec![],
        InvokeKindKind::Special,
    )
    .unwrap();
    vm.invoke_virtual(
        "Counter",
        "inc",
        "()V",
        obj.clone(),
        vec![],
        InvokeKindKind::Virtual,
    )
    .unwrap();
    let r = vm
        .invoke_virtual(
            "Counter",
            "get",
            "()I",
            obj.clone(),
            vec![],
            InvokeKindKind::Virtual,
        )
        .unwrap();
    assert_eq!(r, Value::Int(2)); // value=1 then inc -> 2

    // construct Counter(10) -> add(5)==15
    let obj2 = vm.new_object("Counter").unwrap();
    vm.invoke_virtual(
        "Counter",
        "<init>",
        "(I)V",
        obj2.clone(),
        vec![Value::Int(10)],
        InvokeKindKind::Special,
    )
    .unwrap();
    let r = vm
        .invoke_virtual(
            "Counter",
            "add",
            "(I)I",
            obj2.clone(),
            vec![Value::Int(5)],
            InvokeKindKind::Virtual,
        )
        .unwrap();
    assert_eq!(r, Value::Int(15));
}
