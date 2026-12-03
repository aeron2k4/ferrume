//! Test với **class file mẫu thật**: `Sample.class` được `javac 21 --release 8`
//! compile từ `Sample.java`, nhúng dạng hex text (không commit binary).
//!
//! ```java
//! public class Sample {
//!     public static final int MAX = 10;
//!     private int count;
//!     public String name;
//!     public int add(int a, int b) { int c = a + b; if (c > MAX) { return MAX; } return c; }
//!     public static String greet(String who) { return "hello " + who; }
//!     public int total(int n) { int sum = 0; for (int i = 0; i < n; i++) { sum += i; } return sum; }
//! }
//! ```

use ferrume_jvm::classfile::{
    AttributeKind, CLASS_FILE_MAGIC, ClassFile, CpEntry, MemberRefKind, StackMapTableFrame,
    VerificationType,
};

const SAMPLE_CLASS_HEX: &str = include_str!("sample_class.hex.txt");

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

fn sample_class_bytes() -> Vec<u8> {
    hex_decode(SAMPLE_CLASS_HEX)
}

#[test]
fn real_sample_class_parses() {
    let bytes = sample_class_bytes();
    assert_eq!(&bytes[0..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
    let class = ClassFile::parse(&bytes).expect("real class file must parse");

    // magic + version
    assert_eq!(CLASS_FILE_MAGIC, 0xCAFE_BABE);
    assert_eq!(class.major_version, 52); // Java 8
    assert_eq!(class.minor_version, 0);

    // this/super
    assert_eq!(class.this_class_name().unwrap().as_str(), "Sample");
    assert_eq!(
        class.super_class_name().unwrap().unwrap().as_str(),
        "java/lang/Object"
    );
    assert!(class.interfaces.is_empty());

    // access flags
    assert!(class.access_flags.is_public());
    assert!(class.access_flags.is_super());

    // constant pool non-empty + interning
    assert!(class.constant_pool.len() > 10);
    // đã intern: hai entry Utf8 cùng nội dung trỏ cùng Arc. ("I" xuất hiện nhiều lần?)
    // Ở đây kiểm interning qua helper riêng; ở đây chỉ check truy vấn được.
    let cp = &class.constant_pool;

    // fields
    let field_names: Vec<&str> = class
        .fields
        .iter()
        .map(|f| f.name(cp).unwrap().as_str())
        .collect();
    assert!(field_names.contains(&"MAX"));
    assert!(field_names.contains(&"count"));
    assert!(field_names.contains(&"name"));
    assert_eq!(class.fields.len(), 3);

    // ConstantValue attribute trên field MAX
    let max_field = class
        .fields
        .iter()
        .find(|f| f.name(cp).unwrap().as_str() == "MAX")
        .unwrap();
    let cv = max_field
        .attributes
        .iter()
        .find(|a| a.name.as_str() == "ConstantValue")
        .unwrap();
    match &cv.kind {
        AttributeKind::ConstantValue {
            constantvalue_index,
        } => match cp.entry(*constantvalue_index).unwrap() {
            CpEntry::Integer(v) => assert_eq!(*v, 10),
            other => panic!("ConstantValue expected Integer, got {other:?}"),
        },
        other => panic!("expected ConstantValue, got {other:?}"),
    }

    // methods
    let method_names: Vec<&str> = class
        .methods
        .iter()
        .map(|m| m.name(cp).unwrap().as_str())
        .collect();
    assert!(method_names.contains(&"<init>"));
    assert!(method_names.contains(&"add"));
    assert!(method_names.contains(&"greet"));
    assert!(method_names.contains(&"total"));

    // method descriptor + Code
    let add = class
        .methods
        .iter()
        .find(|m| m.name(cp).unwrap().as_str() == "add")
        .unwrap();
    assert_eq!(add.descriptor(cp).unwrap().as_str(), "(II)I");
    let code = add.code().expect("add has Code");
    assert!(!code.code.is_empty()); // bytecode raw, not verified
    assert!(code.max_stack >= 1);

    // giữ StackMap cho kiểm tra kiểu sau này: 'total' có StackMapTable (javac emit).
    let total = class
        .methods
        .iter()
        .find(|m| m.name(cp).unwrap().as_str() == "total")
        .unwrap();
    let total_code = total.code().unwrap();
    let smt = total_code
        .stack_map_table()
        .expect("javac emits StackMapTable");
    assert!(!smt.entries.is_empty());
    // attribute raw vẫn giữ
    let smt_attr = total_code
        .attributes
        .iter()
        .find(|a| a.name.as_str() == "StackMapTable")
        .unwrap();
    assert!(!smt_attr.raw.is_empty());

    // class-level attribute SourceFile đọc được + raw giữ
    assert!(
        class
            .attributes
            .iter()
            .any(|a| a.name.as_str() == "SourceFile")
    );

    // lazy resolution: member_ref resolve class+name+descriptor
    let mref = class
        .constant_pool
        .iter()
        .find_map(|(_, e)| match e {
            CpEntry::Methodref { .. } => Some(e),
            _ => None,
        })
        .unwrap();
    // resolve qua index: tìm index của mref
    let (idx, _) = class
        .constant_pool
        .iter()
        .find(|(_, e)| std::ptr::eq(*e, mref))
        .unwrap();
    let resolved = class
        .constant_pool
        .member_ref(u16::try_from(idx).unwrap())
        .unwrap();
    assert_eq!(resolved.kind, MemberRefKind::Method);
    assert!(!resolved.class_name.is_empty());
    assert!(!resolved.name.is_empty());
    assert!(!resolved.descriptor.is_empty());
}

#[test]
fn constant_pool_kinds_in_real_class() {
    let class = ClassFile::parse(&sample_class_bytes()).unwrap();
    let mut saw_utf8 = false;
    let mut saw_class = false;
    let mut saw_methodref = false;
    let mut saw_name_and_type = false;
    let mut saw_integer = false;
    let mut saw_string = false;
    for (_, e) in class.constant_pool.iter() {
        match e {
            CpEntry::Utf8(_) => saw_utf8 = true,
            CpEntry::Class { .. } => saw_class = true,
            CpEntry::Methodref { .. } => saw_methodref = true,
            CpEntry::NameAndType { .. } => saw_name_and_type = true,
            CpEntry::Integer(_) => saw_integer = true,
            CpEntry::String { .. } => saw_string = true,
            _ => {}
        }
    }
    assert!(
        saw_utf8 && saw_class && saw_methodref && saw_name_and_type && saw_integer && saw_string
    );
}

// ---------------------------------------------------------------------------
// file hỏng / cắt ngắn / magic sai → lỗi có kiểu, KHÔNG panic
// ---------------------------------------------------------------------------

#[test]
fn bad_magic_typed_error_no_panic() {
    let mut bytes = sample_class_bytes();
    bytes[0] = 0x00; // phá magic
    let err = ClassFile::parse(&bytes).unwrap_err();
    match err {
        ferrume_jvm::classfile::ClassFileError::InvalidMagic { found } => {
            assert_ne!(found, CLASS_FILE_MAGIC);
        }
        other => panic!("expected InvalidMagic, got {other:?}"),
    }
}

#[test]
fn wrong_magic_explicit() {
    let bytes = [0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x00, 0x00, 0x34];
    match ClassFile::parse(&bytes).unwrap_err() {
        ferrume_jvm::classfile::ClassFileError::InvalidMagic { found } => {
            assert_eq!(found, 0xDEAD_BEEF);
        }
        other => panic!("expected InvalidMagic, got {other:?}"),
    }
}

#[test]
fn truncated_at_every_prefix_typed_error_no_panic() {
    let full = sample_class_bytes();
    // Mọi độ cắt ngắn: không panic; hoặc Err. (không cắt ở 0 byte rồi check magic...)
    for len in 0..full.len() {
        let truncated = &full[..len];
        // Không được panic. Kết quả: Err (vì thiếu byte). len==0..3 → EOF; len>=4 → có thể InvalidMagic.
        let result = std::panic::catch_unwind(|| ClassFile::parse(truncated));
        let result = result.expect("parser must not panic on truncated input");
        assert!(
            result.is_err(),
            "truncated to {len} bytes must be Err, got Ok"
        );
    }
}

#[test]
fn corrupted_bytes_no_panic() {
    let full = sample_class_bytes();
    // lật byte ở nhiều vị trí; parser không panic (có thể Ok hoặc Err tuỳ corruption).
    let mut checked = 0usize;
    for pos in (0..full.len()).step_by(7) {
        let mut bytes = full.clone();
        bytes[pos] ^= 0xFF;
        let result = std::panic::catch_unwind(|| ClassFile::parse(&bytes));
        assert!(result.is_ok(), "parser panicked on corrupted byte at {pos}");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn random_garbage_no_panic() {
    for seed in 0..200u32 {
        let n = (seed as usize % 64) + 1;
        let bytes: Vec<u8> = (0..n)
            .map(|i| (seed.wrapping_mul(2654435761).wrapping_add(i as u32) & 0xFF) as u8)
            .collect();
        let result = std::panic::catch_unwind(|| ClassFile::parse(&bytes));
        assert!(result.is_ok(), "parser panicked on garbage (seed {seed})");
    }
}

#[test]
fn empty_and_tiny_inputs_typed_error() {
    assert!(matches!(
        ClassFile::parse(&[]).unwrap_err(),
        ferrume_jvm::classfile::ClassFileError::UnexpectedEof { .. }
    ));
    assert!(ClassFile::parse(&[0xCA, 0xFE, 0xBA, 0xBE]).is_err()); // magic ok nhưng thiếu version
    assert!(ClassFile::parse(&[0xCA, 0xFE]).is_err()); // magic cắt ngắn → EOF, không InvalidMagic... không panic
}

// ---------------------------------------------------------------------------
// CLDC 1.1 `StackMap` attribute (name "StackMap") — giữ + parse typed
// ---------------------------------------------------------------------------

/// Dựng class file tối thiểu: 1 method `m()V`, Code chứa nested `StackMap`.
fn minimal_class_with_cldc_stack_map(stack_map_payload: &[u8]) -> Vec<u8> {
    fn u16v(out: &mut Vec<u8>, v: u16) {
        out.extend_from_slice(&v.to_be_bytes());
    }
    fn u32v(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_be_bytes());
    }
    fn utf8(out: &mut Vec<u8>, s: &str) {
        out.push(1);
        u16v(out, s.len() as u16);
        out.extend_from_slice(s.as_bytes());
    }

    // constant pool (count=9: index 0 + 8 entries)
    let mut pool = Vec::new();
    // #1 CONSTANT_Class name_index=2
    pool.push(7);
    u16v(&mut pool, 2);
    // #2 Utf8 "C"
    utf8(&mut pool, "C");
    // #3 CONSTANT_Class name_index=4
    pool.push(7);
    u16v(&mut pool, 4);
    // #4 Utf8 "java/lang/Object"
    utf8(&mut pool, "java/lang/Object");
    // #5 Utf8 "m"
    utf8(&mut pool, "m");
    // #6 Utf8 "()V"
    utf8(&mut pool, "()V");
    // #7 Utf8 "Code"
    utf8(&mut pool, "Code");
    // #8 Utf8 "StackMap"
    utf8(&mut pool, "StackMap");

    // Code payload: max_stack,max_locals,code_length,code,exc,attrs[StackMap]
    let mut code_payload = Vec::new();
    u16v(&mut code_payload, 0); // max_stack
    u16v(&mut code_payload, 0); // max_locals
    u32v(&mut code_payload, 1); // code_length
    code_payload.push(0xB1); // return
    u16v(&mut code_payload, 0); // exception_table_length
    u16v(&mut code_payload, 1); // attributes_count (nested)
    u16v(&mut code_payload, 8); // name_index -> "StackMap"
    u32v(&mut code_payload, stack_map_payload.len() as u32);
    code_payload.extend_from_slice(stack_map_payload);

    let mut out = Vec::new();
    u32v(&mut out, CLASS_FILE_MAGIC);
    u16v(&mut out, 0); // minor
    u16v(&mut out, 45); // major (CLDC-style 1.1 = 45; parser không reject)
    u16v(&mut out, 9); // constant_pool_count
    out.extend_from_slice(&pool);
    u16v(&mut out, 0x0001); // access_flags
    u16v(&mut out, 1); // this_class
    u16v(&mut out, 3); // super_class
    u16v(&mut out, 0); // interfaces_count
    u16v(&mut out, 0); // fields_count
    u16v(&mut out, 1); // methods_count
    // method m()V
    u16v(&mut out, 0x0001);
    u16v(&mut out, 5); // name_index "m"
    u16v(&mut out, 6); // descriptor_index "()V"
    u16v(&mut out, 1); // attributes_count
    u16v(&mut out, 7); // name_index "Code"
    u32v(&mut out, code_payload.len() as u32);
    out.extend_from_slice(&code_payload);
    u16v(&mut out, 0); // class attributes_count
    out
}

#[test]
fn cldc_stack_map_kept_and_parsed() {
    // number_of_entries=1; offset=0; num_locals=0; num_stack=1; tag=ITEM_Integer
    let payload = [0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x01];
    let bytes = minimal_class_with_cldc_stack_map(&payload);
    let class = ClassFile::parse(&bytes).expect("minimal CLDC-style class parses");
    assert_eq!(class.major_version, 45);
    assert_eq!(class.this_class_name().unwrap().as_str(), "C");

    let m = &class.methods[0];
    let code = m.code().expect("Code");
    let sm = code.stack_map().expect("CLDC StackMap kept");
    assert_eq!(sm.entries.len(), 1);
    let frame = &sm.entries[0];
    assert_eq!(frame.offset, 0);
    assert!(frame.locals.is_empty());
    assert_eq!(frame.stack, vec![VerificationType::Integer]);
}

#[test]
fn cldc_stack_map_truncated_typed_error() {
    // number_of_entries=1 nhưng payload thiếu → lỗi có kiểu, không panic.
    let payload = [0x00, 0x01, 0x00]; // cắt ngắn
    let bytes = minimal_class_with_cldc_stack_map(&payload);
    let result = std::panic::catch_unwind(|| ClassFile::parse(&bytes));
    let result = result.expect("no panic");
    assert!(result.is_err());
}

// ---------------------------------------------------------------------------
// lazy resolution + interning
// ---------------------------------------------------------------------------

#[test]
fn lazy_resolution_bounds_checked() {
    let class = ClassFile::parse(&sample_class_bytes()).unwrap();
    let cp = &class.constant_pool;
    let len = u16::try_from(cp.len()).unwrap();
    // index vượt biên → lỗi có kiểu, không panic
    assert!(cp.entry(len).is_err());
    assert!(cp.utf8(len).is_err());
    assert!(cp.class_name(len).is_err());
    assert!(cp.name_and_type(len).is_err());
    assert!(cp.member_ref(len).is_err());
    assert!(cp.string_value(len).is_err());
    // index 0 (slot rỗng) → lỗi có kiểu
    assert!(cp.entry(0).is_err());
    // sai kiểu → lỗi có kiểu
    assert!(cp.utf8(class.this_class).is_err()); // this_class là CONSTANT_Class, không phải Utf8
    assert!(cp.class_name(1).is_err() || matches!(cp.entry(1), Ok(CpEntry::Class { .. })));
}

#[test]
fn interning_shares_one_allocation() {
    // Dùng Interner chung cho hai class cùng tên class → Symbol cùng Arc.
    let bytes = sample_class_bytes();
    let mut interner = ferrume_jvm::classfile::Interner::new();
    let a = ClassFile::parse_with_interner(&bytes, &mut interner).unwrap();
    let b = ClassFile::parse_with_interner(&bytes, &mut interner).unwrap();
    let na = a.this_class_name().unwrap().clone();
    let nb = b.this_class_name().unwrap().clone();
    assert!(ferrume_jvm::classfile::Symbol::ptr_eq(&na, &nb));
}

#[test]
fn stack_map_table_variants_recognized() {
    // 'total' có StackMapTable; check variant typed.
    let class = ClassFile::parse(&sample_class_bytes()).unwrap();
    let total = class
        .methods
        .iter()
        .find(|m| m.name(&class.constant_pool).unwrap().as_str() == "total")
        .unwrap();
    let code = total.code().unwrap();
    let smt = code.stack_map_table().unwrap();
    assert!(smt.entries.iter().any(|f| matches!(
        f,
        StackMapTableFrame::Append { .. } | StackMapTableFrame::Chop { .. }
    )));
    // không bịa nội dung: raw attribute giữ nguyên
    let raw_attr = code
        .attributes
        .iter()
        .find(|a| a.name.as_str() == "StackMapTable")
        .unwrap();
    assert!(matches!(raw_attr.kind, AttributeKind::StackMapTable(_)));
}
