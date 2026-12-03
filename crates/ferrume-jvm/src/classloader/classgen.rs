//! Sinh class file tối thiểu hợp lệ (JVMS §4), dùng cho classlib hệ thống đóng
//! gói và cho test. Không phải trình biên dịch Java; chỉ tạo class rỗng,
//! không field/method, tùy chọn `<clinit>` bytecode raw.
//!
//! Không kiểm tra bytecode (đó là việc verifier, issue khác); caller chịu trách
//! nhiệm `<clinit>` hợp lệ ở mức tối thiểu của [`super::clinit`].

/// `ACC_PUBLIC`.
pub const ACC_PUBLIC: u16 = 0x0001;
/// `ACC_SUPER`.
pub const ACC_SUPER: u16 = 0x0020;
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
    let mut cp = CpBuilder::new();

    let name_utf = cp.utf8(&spec.name);
    let this_class = cp.class(name_utf);
    let super_class = match &spec.super_name {
        Some(super_name) => {
            let super_utf = cp.utf8(super_name);
            cp.class(super_utf)
        }
        None => 0,
    };

    // <clinit> method (tùy chọn).
    let mut methods = Vec::new();
    if let Some(code) = &spec.clinit_code {
        let clinit_name = cp.utf8(CLINIT_NAME);
        let clinit_desc = cp.utf8(CLINIT_DESCRIPTOR);
        let code_attr_name = cp.utf8(ATTR_CODE);
        methods.push(MethodOut {
            access_flags: ACC_STATIC_METHOD,
            name_index: clinit_name,
            descriptor_index: clinit_desc,
            code_attr_name,
            code: code.clone(),
        });
    }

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
    out.extend_from_slice(&spec.access_flags.to_be_bytes());
    out.extend_from_slice(&this_class.to_be_bytes());
    out.extend_from_slice(&super_class.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes()); // interfaces_count
    out.extend_from_slice(&0u16.to_be_bytes()); // fields_count
    // methods
    out.extend_from_slice(
        &u16::try_from(methods.len())
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    for m in &methods {
        m.write(&mut out);
    }
    out.extend_from_slice(&0u16.to_be_bytes()); // class attributes_count
    out
}

struct MethodOut {
    access_flags: u16,
    name_index: u16,
    descriptor_index: u16,
    code_attr_name: u16,
    code: Vec<u8>,
}

impl MethodOut {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.access_flags.to_be_bytes());
        out.extend_from_slice(&self.name_index.to_be_bytes());
        out.extend_from_slice(&self.descriptor_index.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes()); // attributes_count = 1 (Code)
        // Code attribute
        out.extend_from_slice(&self.code_attr_name.to_be_bytes());
        let code_len = u32::try_from(self.code.len()).unwrap_or(u32::MAX);
        // attribute_length = 2+2+4 + code_len + 2 + 2
        let attr_len = 2 + 2 + 4 + code_len + 2 + 2;
        out.extend_from_slice(&attr_len.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes()); // max_stack
        out.extend_from_slice(&0u16.to_be_bytes()); // max_locals
        out.extend_from_slice(&code_len.to_be_bytes()); // code_length
        out.extend_from_slice(&self.code);
        out.extend_from_slice(&0u16.to_be_bytes()); // exception_table_length
        out.extend_from_slice(&0u16.to_be_bytes()); // code attributes_count
    }
}

enum CpOut {
    Utf8(String),
    Class(u16),
}

impl CpOut {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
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

    fn finish(self) -> Vec<CpOut> {
        self.entries
    }
}
