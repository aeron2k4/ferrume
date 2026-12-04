//! Sinh class file tối thiểu hợp lệ (JVMS §4), dùng cho classlib hệ thống đóng
//! gói và cho test. Không phải trình biên dịch Java; chỉ tạo class rỗng,
//! không field/method, tùy chọn `<clinit>` bytecode raw.
//!
//! Không kiểm tra bytecode (đó là việc verifier, issue khác); caller chịu trách
//! nhiệm `<clinit>` hợp lệ ở mức tối thiểu của [`super::clinit`].

/// `ACC_PUBLIC`.
pub const ACC_PUBLIC: u16 = 0x0001;
/// `ACC_PROTECTED`.
pub const ACC_PROTECTED: u16 = 0x0004;
/// `ACC_STATIC`.
pub const ACC_STATIC: u16 = 0x0008;
/// `ACC_SUPER`.
pub const ACC_SUPER: u16 = 0x0020;
/// `ACC_FINAL`.
pub const ACC_FINAL: u16 = 0x0010;
/// `ACC_NATIVE` (không có `Code`; chạy qua native registry issue #6).
pub const ACC_NATIVE: u16 = 0x0100;
/// `ACC_INTERFACE`.
pub const ACC_INTERFACE: u16 = 0x0200;
/// `ACC_ABSTRACT`.
pub const ACC_ABSTRACT: u16 = 0x0400;
/// `ACC_STATIC` (cho `<clinit>`).
const ACC_STATIC_METHOD: u16 = 0x0008;

/// Tên method khởi tạo tĩnh (JVMS §2.9).
pub const CLINIT_NAME: &str = "<clinit>";
/// Descriptor `<clinit>` luôn `()V`.
pub const CLINIT_DESCRIPTOR: &str = "()V";
/// `Code` attribute name.
const ATTR_CODE: &str = "Code";

/// Thông số class tối thiểu.
#[derive(Clone, Debug)]
pub struct MinimalClass {
    /// Tên class dạng internal `a/b/C`.
    pub name: String,
    /// Super class dạng internal; `None` = không super (`super_class == 0`, vd `java/lang/Object`).
    pub super_name: Option<String>,
    /// Bytecode `<clinit>` raw; `None` = không có `<clinit>`.
    pub clinit_code: Option<Vec<u8>>,
    /// Class access flags.
    pub access_flags: u16,
}

impl MinimalClass {
    /// Class app tối thiểu: public, kế thừa `java/lang/Object`, không `<clinit>`.
    #[must_use]
    pub fn app(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            super_name: Some("java/lang/Object".to_owned()),
            clinit_code: None,
            access_flags: ACC_PUBLIC | ACC_SUPER,
        }
    }
}

/// Sinh bytes class file hợp lệ tối thiểu.
#[must_use]
pub fn emit_minimal_class(spec: &MinimalClass) -> Vec<u8> {
    let mut methods = Vec::new();
    // <clinit> method (tùy chọn).
    if let Some(code) = &spec.clinit_code {
        methods.push(ClassMethod {
            name: CLINIT_NAME.to_owned(),
            descriptor: CLINIT_DESCRIPTOR.to_owned(),
            access_flags: ACC_STATIC_METHOD,
            code: Some(ClassCode::simple(code.clone())),
        });
    }
    emit_class_with_methods(
        &spec.name,
        spec.super_name.as_deref(),
        spec.access_flags,
        &[],
        &methods,
    )
}

/// Field trong class sinh tự động.
#[derive(Clone, Debug)]
pub struct ClassField {
    /// Tên field.
    pub name: String,
    /// Field descriptor.
    pub descriptor: String,
    /// Access flags.
    pub access_flags: u16,
    /// Optional `ConstantValue` attribute.
    pub constant_value: Option<ConstantValue>,
}

/// Giá trị `ConstantValue` hợp lệ cho field tĩnh.
#[derive(Clone, Debug)]
pub enum ConstantValue {
    /// `int`/`boolean`/`byte`/`short`/`char`.
    Int(i32),
    /// `long`.
    Long(i64),
    /// `float`.
    Float(f32),
    /// `double`.
    Double(f64),
    /// `String`.
    String(String),
}

/// Method trong class sinh tự động.
#[derive(Clone, Debug)]
pub struct ClassMethod {
    /// Tên method.
    pub name: String,
    /// Method descriptor.
    pub descriptor: String,
    /// Access flags.
    pub access_flags: u16,
    /// Bytecode `Code`; `None` = method `native`/`abstract` không có Code.
    pub code: Option<ClassCode>,
}

/// Nội dung `Code` attribute cho method sinh tự động.
#[derive(Clone, Debug, Default)]
pub struct ClassCode {
    /// `max_stack`.
    pub max_stack: u16,
    /// `max_locals`.
    pub max_locals: u16,
    /// Bytecode raw.
    pub code: Vec<u8>,
    /// `exception_table` (JVMS §4.7.3); sinh CONSTANT_Class cho catch type.
    pub exception_table: Vec<GenException>,
}

/// `exception_table` entry khi sinh class file: catch type = **tên class**
/// (`a/b/C`) thay vì CP index; `None` = 0 = any (`finally`).
#[derive(Clone, Debug)]
pub struct GenException {
    /// `start_pc`.
    pub start_pc: u16,
    /// `end_pc` (exclusive).
    pub end_pc: u16,
    /// `handler_pc`.
    pub handler_pc: u16,
    /// Tên class catch (`a/b/C`); `None` = any.
    pub catch_type: Option<String>,
}

impl ClassCode {
    /// Code đơn giản không exception table; `max_stack`/`max_locals` tối thiểu.
    #[must_use]
    pub fn simple(code: Vec<u8>) -> Self {
        Self {
            max_stack: 1,
            max_locals: 1,
            code,
            exception_table: Vec::new(),
        }
    }
}

/// Sinh class file hợp lệ với field + method tùy chọn (native không có `Code`).
#[must_use]
pub fn emit_class_with_methods(
    name: &str,
    super_name: Option<&str>,
    access_flags: u16,
    fields: &[ClassField],
    methods: &[ClassMethod],
) -> Vec<u8> {
    emit_class_with_methods_and_interfaces(name, super_name, access_flags, &[], fields, methods)
}

/// Như [`emit_class_with_methods`], thêm interface list.
#[must_use]
pub fn emit_class_with_methods_and_interfaces(
    name: &str,
    super_name: Option<&str>,
    access_flags: u16,
    interfaces: &[&str],
    fields: &[ClassField],
    methods: &[ClassMethod],
) -> Vec<u8> {
    let mut cp = CpBuilder::new();

    let name_utf = cp.utf8(name);
    let this_class = cp.class(name_utf);
    let super_class = match super_name {
        Some(super_name) => {
            let super_utf = cp.utf8(super_name);
            cp.class(super_utf)
        }
        None => 0,
    };

    // fields
    let mut field_out = Vec::new();
    let constant_value_name = cp.utf8("ConstantValue");
    for f in fields {
        let name_index = cp.utf8(&f.name);
        let descriptor_index = cp.utf8(&f.descriptor);
        let constant_value_index = f.constant_value.as_ref().map(|value| match value {
            ConstantValue::Int(v) => cp.integer(*v),
            ConstantValue::Long(v) => cp.long(*v),
            ConstantValue::Float(v) => cp.float(*v),
            ConstantValue::Double(v) => cp.double(*v),
            ConstantValue::String(v) => cp.string(v),
        });
        field_out.push(FieldOut {
            access_flags: f.access_flags,
            name_index,
            descriptor_index,
            constant_value_name,
            constant_value_index,
        });
    }

    // methods
    let mut method_out = Vec::new();
    let code_attr_name = cp.utf8(ATTR_CODE);
    for m in methods {
        let name_index = cp.utf8(&m.name);
        let descriptor_index = cp.utf8(&m.descriptor);
        let code = m.code.clone().map(|c| {
            // exception table: catch type tên class → CONSTANT_Class CP index.
            let exception_table = c
                .exception_table
                .iter()
                .map(|e| {
                    let catch_type = match &e.catch_type {
                        None => 0,
                        Some(name) => {
                            let n = cp.utf8(name);
                            cp.class(n)
                        }
                    };
                    crate::classfile::attribute::ExceptionHandler {
                        start_pc: e.start_pc,
                        end_pc: e.end_pc,
                        handler_pc: e.handler_pc,
                        catch_type,
                    }
                })
                .collect();
            MethodCodeOut {
                max_stack: c.max_stack,
                max_locals: c.max_locals,
                code: c.code,
                exception_table,
                code_attr_name,
            }
        });
        method_out.push(MethodOut {
            access_flags: m.access_flags,
            name_index,
            descriptor_index,
            code,
        });
    }

    let interface_indices: Vec<u16> = interfaces
        .iter()
        .map(|name| {
            let name_index = cp.utf8(name);
            cp.class(name_index)
        })
        .collect();

    let cp_entries = cp.finish();
    let mut out = Vec::new();

    // header
    out.extend_from_slice(&0xCAFE_BABEu32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes()); // minor_version
    out.extend_from_slice(&48u16.to_be_bytes()); // major_version (CLDC 1.1 / Java 1.4)
    // constant pool
    out.extend_from_slice(
        &u16::try_from(cp_entries.len() + 1)
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    for entry in &cp_entries {
        entry.write(&mut out);
    }
    // class header
    out.extend_from_slice(&access_flags.to_be_bytes());
    out.extend_from_slice(&this_class.to_be_bytes());
    out.extend_from_slice(&super_class.to_be_bytes());
    out.extend_from_slice(
        &u16::try_from(interface_indices.len())
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    for &interface in &interface_indices {
        out.extend_from_slice(&interface.to_be_bytes());
    }
    // fields
    out.extend_from_slice(
        &u16::try_from(field_out.len())
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    for f in &field_out {
        f.write(&mut out);
    }
    // methods
    out.extend_from_slice(
        &u16::try_from(method_out.len())
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    for m in &method_out {
        m.write(&mut out);
    }
    out.extend_from_slice(&0u16.to_be_bytes()); // class attributes_count
    out
}

/// Sinh interface CLDC với method abstract không `Code`.
#[must_use]
pub fn emit_interface(name: &str, super_interfaces: &[&str], methods: &[ClassMethod]) -> Vec<u8> {
    let mut cp = CpBuilder::new();
    let name_utf = cp.utf8(name);
    let this_class = cp.class(name_utf);
    let object_utf = cp.utf8("java/lang/Object");
    let super_class = cp.class(object_utf);
    let mut method_out = Vec::new();
    for m in methods {
        let name_index = cp.utf8(&m.name);
        let descriptor_index = cp.utf8(&m.descriptor);
        method_out.push(MethodOut {
            access_flags: m.access_flags | ACC_PUBLIC | ACC_ABSTRACT,
            name_index,
            descriptor_index,
            code: None,
        });
    }
    let interface_indices: Vec<u16> = super_interfaces
        .iter()
        .map(|name| {
            let name_index = cp.utf8(name);
            cp.class(name_index)
        })
        .collect();
    let cp_entries = cp.finish();
    let mut out = Vec::new();
    out.extend_from_slice(&0xCAFE_BABEu32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&48u16.to_be_bytes());
    out.extend_from_slice(
        &u16::try_from(cp_entries.len() + 1)
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    for entry in &cp_entries {
        entry.write(&mut out);
    }
    out.extend_from_slice(&(ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT).to_be_bytes());
    out.extend_from_slice(&this_class.to_be_bytes());
    out.extend_from_slice(&super_class.to_be_bytes());
    out.extend_from_slice(
        &u16::try_from(interface_indices.len())
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    for &interface in &interface_indices {
        out.extend_from_slice(&interface.to_be_bytes());
    }
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(
        &u16::try_from(method_out.len())
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    for m in &method_out {
        m.write(&mut out);
    }
    out.extend_from_slice(&0u16.to_be_bytes());
    out
}

/// Sinh class native tối thiểu: mọi method `ACC_NATIVE`, không `Code`, không field.
/// Chạy qua native registry (issue #6); không copy classlib Java.
#[must_use]
pub fn emit_native_class(name: &str, super_name: Option<&str>, methods: &[ClassMethod]) -> Vec<u8> {
    emit_class_with_methods(name, super_name, ACC_PUBLIC | ACC_SUPER, &[], methods)
}

struct FieldOut {
    access_flags: u16,
    name_index: u16,
    descriptor_index: u16,
    constant_value_name: u16,
    constant_value_index: Option<u16>,
}

impl FieldOut {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.access_flags.to_be_bytes());
        out.extend_from_slice(&self.name_index.to_be_bytes());
        out.extend_from_slice(&self.descriptor_index.to_be_bytes());
        match self.constant_value_index {
            None => out.extend_from_slice(&0u16.to_be_bytes()),
            Some(index) => {
                out.extend_from_slice(&1u16.to_be_bytes());
                out.extend_from_slice(&self.constant_value_name.to_be_bytes());
                out.extend_from_slice(&2u32.to_be_bytes()); // attribute_length (u4) = 2
                out.extend_from_slice(&index.to_be_bytes());
            }
        }
    }
}

struct MethodCodeOut {
    max_stack: u16,
    max_locals: u16,
    code: Vec<u8>,
    exception_table: Vec<crate::classfile::attribute::ExceptionHandler>,
    code_attr_name: u16,
}

struct MethodOut {
    access_flags: u16,
    name_index: u16,
    descriptor_index: u16,
    code: Option<MethodCodeOut>,
}

impl MethodOut {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.access_flags.to_be_bytes());
        out.extend_from_slice(&self.name_index.to_be_bytes());
        out.extend_from_slice(&self.descriptor_index.to_be_bytes());
        match &self.code {
            // method `native`/`abstract`: không có `Code` attribute.
            None => out.extend_from_slice(&0u16.to_be_bytes()), // attributes_count
            Some(c) => {
                out.extend_from_slice(&1u16.to_be_bytes()); // attributes_count = 1 (Code)
                // Code attribute
                out.extend_from_slice(&c.code_attr_name.to_be_bytes());
                let code_len = u32::try_from(c.code.len()).unwrap_or(u32::MAX);
                let exc_len = u32::try_from(c.exception_table.len()).unwrap_or(u32::MAX);
                // attribute_length = 2+2+4 + code_len + 2 + exc*8 + 2
                let attr_len = 2 + 2 + 4 + code_len + 2 + exc_len * 8 + 2;
                out.extend_from_slice(&attr_len.to_be_bytes());
                out.extend_from_slice(&c.max_stack.to_be_bytes());
                out.extend_from_slice(&c.max_locals.to_be_bytes());
                out.extend_from_slice(&code_len.to_be_bytes()); // code_length
                out.extend_from_slice(&c.code);
                out.extend_from_slice(
                    &u16::try_from(c.exception_table.len())
                        .unwrap_or(u16::MAX)
                        .to_be_bytes(),
                );
                for e in &c.exception_table {
                    out.extend_from_slice(&e.start_pc.to_be_bytes());
                    out.extend_from_slice(&e.end_pc.to_be_bytes());
                    out.extend_from_slice(&e.handler_pc.to_be_bytes());
                    out.extend_from_slice(&e.catch_type.to_be_bytes());
                }
                out.extend_from_slice(&0u16.to_be_bytes()); // code attributes_count
            }
        }
    }
}
enum CpOut {
    Empty,
    Utf8(String),
    Class(u16),
    Integer(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(u16),
}

impl CpOut {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            CpOut::Empty => {}
            CpOut::Utf8(s) => {
                out.push(1); // CONSTANT_Utf8
                let bytes = s.as_bytes();
                out.extend_from_slice(
                    &u16::try_from(bytes.len()).unwrap_or(u16::MAX).to_be_bytes(),
                );
                out.extend_from_slice(bytes);
            }
            CpOut::Class(name_index) => {
                out.push(7); // CONSTANT_Class
                out.extend_from_slice(&name_index.to_be_bytes());
            }
            CpOut::Integer(v) => {
                out.push(3); // CONSTANT_Integer
                out.extend_from_slice(&v.to_be_bytes());
            }
            CpOut::Long(v) => {
                out.push(5); // CONSTANT_Long
                out.extend_from_slice(&v.to_be_bytes());
            }
            CpOut::Float(v) => {
                out.push(4); // CONSTANT_Float
                out.extend_from_slice(&v.to_bits().to_be_bytes());
            }
            CpOut::Double(v) => {
                out.push(6); // CONSTANT_Double
                out.extend_from_slice(&v.to_bits().to_be_bytes());
            }
            CpOut::String(string_index) => {
                out.push(8); // CONSTANT_String
                out.extend_from_slice(&string_index.to_be_bytes());
            }
        }
    }
}

struct CpBuilder {
    entries: Vec<CpOut>,
}

impl CpBuilder {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn utf8(&mut self, s: &str) -> u16 {
        self.entries.push(CpOut::Utf8(s.to_owned()));
        u16::try_from(self.entries.len()).unwrap_or(u16::MAX)
    }

    fn class(&mut self, name_index: u16) -> u16 {
        self.entries.push(CpOut::Class(name_index));
        u16::try_from(self.entries.len()).unwrap_or(u16::MAX)
    }

    fn integer(&mut self, v: i32) -> u16 {
        self.entries.push(CpOut::Integer(v));
        u16::try_from(self.entries.len()).unwrap_or(u16::MAX)
    }

    fn long(&mut self, v: i64) -> u16 {
        let index = u16::try_from(self.entries.len() + 1).unwrap_or(u16::MAX);
        self.entries.push(CpOut::Long(v));
        self.entries.push(CpOut::Empty);
        index
    }

    fn float(&mut self, v: f32) -> u16 {
        self.entries.push(CpOut::Float(v));
        u16::try_from(self.entries.len()).unwrap_or(u16::MAX)
    }

    fn double(&mut self, v: f64) -> u16 {
        let index = u16::try_from(self.entries.len() + 1).unwrap_or(u16::MAX);
        self.entries.push(CpOut::Double(v));
        self.entries.push(CpOut::Empty);
        index
    }

    fn string(&mut self, s: &str) -> u16 {
        let string_index = self.utf8(s);
        self.entries.push(CpOut::String(string_index));
        u16::try_from(self.entries.len()).unwrap_or(u16::MAX)
    }

    fn finish(self) -> Vec<CpOut> {
        self.entries
    }
}
