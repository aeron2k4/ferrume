//! Attributes (JVMS §4.7).
//!
//! - **Mọi** attribute đọc `name_index`, `attribute_length`, payload bounds-checked;
//!   **không drop gì**: raw payload luôn giữ ở [`AttributeInfo::raw`].
//! - Attribute không biết → `AttributeKind::Unknown`, raw vẫn giữ.
//! - Đã biết + parse được → `AttributeKind` typed (vẫn giữ raw).
//! - **giữ StackMap** (CLDC `StackMap`, JVMS `StackMapTable`) typed cho kiểm tra
//!   kiểu sau này; KHÔNG kiểm tra bytecode đầy đủ.
//!
//! `Code` attribute parse cấu trúc (max_stack/max_locals/code/exception_table/
//! nested attributes); bytecode `code` giữ raw, KHÔNG verify/thực thi.

use crate::classfile::constant_pool::ConstantPool;
use crate::classfile::error::ClassFileError;
use crate::classfile::interner::Symbol;
use crate::classfile::reader::Reader;
use crate::classfile::stack_map::{StackMapAttribute, StackMapTableAttribute};

/// Tên attribute `Code`.
pub const ATTR_CODE: &str = "Code";
/// Tên attribute `ConstantValue`.
pub const ATTR_CONSTANT_VALUE: &str = "ConstantValue";
/// Tên attribute `Exceptions`.
pub const ATTR_EXCEPTIONS: &str = "Exceptions";
/// Tên attribute CLDC 1.1 `StackMap`.
pub const ATTR_STACK_MAP: &str = "StackMap";
/// Tên attribute JVMS `StackMapTable`.
pub const ATTR_STACK_MAP_TABLE: &str = "StackMapTable";

/// Một attribute đã đọc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributeInfo {
    /// `name_index` → `CONSTANT_Utf8`.
    pub name_index: u16,
    /// Tên attribute đã intern.
    pub name: Symbol,
    /// Payload raw (`attribute_length` byte), không discard; không verify nội dung nếu `Unknown`.
    pub raw: Vec<u8>,
    /// View typed nếu attribute đã biết; raw vẫn giữ ở `raw`.
    pub kind: AttributeKind,
}

/// View typed của attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttributeKind {
    /// `Code` (method).
    Code(CodeAttribute),
    /// `ConstantValue` (field) — `constantvalue_index`.
    ConstantValue {
        /// index constant pool (Integer/Float/Long/Double/String).
        constantvalue_index: u16,
    },
    /// `Exceptions` (method) — `exception_index_table` → `CONSTANT_Class`.
    Exceptions {
        /// class index table.
        exception_index_table: Vec<u16>,
    },
    /// CLDC 1.1 `StackMap`. **Giữ cho kiểm tra kiểu sau này.**
    StackMap(StackMapAttribute),
    /// JVMS `StackMapTable`. **Giữ cho kiểm tra kiểu sau này.**
    StackMapTable(StackMapTableAttribute),
    /// Attribute không biết; raw vẫn giữ.
    Unknown,
}

/// `Code` attribute (JVMS §4.7.3). Bytecode `code` raw; KHÔNG verify/thực thi.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeAttribute {
    /// `max_stack`.
    pub max_stack: u16,
    /// `max_locals`.
    pub max_locals: u16,
    /// bytecode raw (không kiểm tra đầy đủ).
    pub code: Vec<u8>,
    /// `exception_table`.
    pub exception_table: Vec<ExceptionHandler>,
    /// nested attributes (gồm StackMap/StackMapTable/LineNumberTable/...).
    pub attributes: Vec<AttributeInfo>,
}

/// `exception_table` entry trong `Code`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExceptionHandler {
    /// `start_pc`.
    pub start_pc: u16,
    /// `end_pc`.
    pub end_pc: u16,
    /// `handler_pc`.
    pub handler_pc: u16,
    /// `catch_type`: 0 = any, hoặc `CONSTANT_Class` index.
    pub catch_type: u16,
}

impl CodeAttribute {
    /// Tìm nested `StackMap` (CLDC) trong Code, nếu có.
    #[must_use]
    pub fn stack_map(&self) -> Option<&StackMapAttribute> {
        self.attributes.iter().find_map(|a| match &a.kind {
            AttributeKind::StackMap(s) if a.name.as_str() == ATTR_STACK_MAP => Some(s),
            _ => None,
        })
    }

    /// Tìm nested `StackMapTable` (JVMS) trong Code, nếu có.
    #[must_use]
    pub fn stack_map_table(&self) -> Option<&StackMapTableAttribute> {
        self.attributes.iter().find_map(|a| match &a.kind {
            AttributeKind::StackMapTable(s) if a.name.as_str() == ATTR_STACK_MAP_TABLE => Some(s),
            _ => None,
        })
    }
}

/// Đọc `attributes_count` + attributes (recursive cho `Code`). Bounds-checked.
pub(crate) fn read_attributes(
    r: &mut Reader<'_>,
    cp: &ConstantPool,
    context: &'static str,
) -> Result<Vec<AttributeInfo>, ClassFileError> {
    let count = r.u16(context)?;
    let mut out = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        out.push(read_one_attribute(r, cp)?);
    }
    Ok(out)
}

fn read_one_attribute(
    r: &mut Reader<'_>,
    cp: &ConstantPool,
) -> Result<AttributeInfo, ClassFileError> {
    let name_index = r.u16("attribute_name_index")?;
    cp.require_utf8_index(name_index)?;
    let name = cp.utf8(name_index)?.clone();
    let attribute_length = r.u32("attribute_length")?;
    // Bounds-check trước khi cấp phát; không allocate theo length chưa chắc tồn tại.
    let data = match r.take_len_u32(attribute_length, "attribute payload") {
        Ok(d) => d,
        Err(_) => {
            return Err(ClassFileError::InvalidAttributeLength {
                attribute: name.to_string(),
                declared: attribute_length,
                available: r.remaining(),
            });
        }
    };
    let raw = data.to_vec();
    let kind = AttributeKind::parse(name.as_str(), &raw, cp)?;
    Ok(AttributeInfo {
        name_index,
        name,
        raw,
        kind,
    })
}

impl AttributeKind {
    fn parse(name: &str, raw: &[u8], cp: &ConstantPool) -> Result<AttributeKind, ClassFileError> {
        match name {
            ATTR_CODE => Ok(AttributeKind::Code(CodeAttribute::parse(raw, cp, name)?)),
            ATTR_CONSTANT_VALUE => {
                let mut r = Reader::new(raw);
                let constantvalue_index = r.u16("ConstantValue constantvalue_index")?;
                // ConstantValue phải trỏ đúng kiểu constant (Integer/Float/Long/Double/String).
                require_constant_value(cp, constantvalue_index, name)?;
                require_consumed(&r, name)?;
                Ok(AttributeKind::ConstantValue {
                    constantvalue_index,
                })
            }
            ATTR_EXCEPTIONS => {
                let mut r = Reader::new(raw);
                let number_of_exceptions = r.u16("Exceptions number_of_exceptions")?;
                let mut table = Vec::with_capacity(usize::from(number_of_exceptions));
                for _ in 0..number_of_exceptions {
                    let idx = r.u16("Exceptions exception_index_table")?;
                    cp.require_class_index(idx)?;
                    table.push(idx);
                }
                require_consumed(&r, name)?;
                Ok(AttributeKind::Exceptions {
                    exception_index_table: table,
                })
            }
            ATTR_STACK_MAP => Ok(AttributeKind::StackMap(StackMapAttribute::parse(
                raw, cp, name,
            )?)),
            ATTR_STACK_MAP_TABLE => Ok(AttributeKind::StackMapTable(
                StackMapTableAttribute::parse(raw, cp, name)?,
            )),
            _ => Ok(AttributeKind::Unknown),
        }
    }
}

impl CodeAttribute {
    fn parse(raw: &[u8], cp: &ConstantPool, name: &str) -> Result<CodeAttribute, ClassFileError> {
        let mut r = Reader::new(raw);
        let max_stack = r.u16("Code max_stack")?;
        let max_locals = r.u16("Code max_locals")?;
        let code_length = r.u32("Code code_length")?;
        let code = r.take_len_u32(code_length, "Code code")?.to_vec();
        let exception_table_length = r.u16("Code exception_table_length")?;
        let mut exception_table = Vec::with_capacity(usize::from(exception_table_length));
        for _ in 0..exception_table_length {
            let start_pc = r.u16("exception start_pc")?;
            let end_pc = r.u16("exception end_pc")?;
            let handler_pc = r.u16("exception handler_pc")?;
            let catch_type = r.u16("exception catch_type")?;
            // catch_type: 0 = any; ngược lại CONSTANT_Class. (không verify pc vào code — đó là kiểm tra bytecode.)
            if catch_type != 0 {
                cp.require_class_index(catch_type)?;
            }
            exception_table.push(ExceptionHandler {
                start_pc,
                end_pc,
                handler_pc,
                catch_type,
            });
        }
        let attributes = read_attributes(&mut r, cp, "Code attributes_count")?;
        require_consumed(&r, name)?;
        Ok(CodeAttribute {
            max_stack,
            max_locals,
            code,
            exception_table,
            attributes,
        })
    }
}

fn require_consumed(r: &Reader<'_>, attribute_name: &str) -> Result<(), ClassFileError> {
    if r.remaining() == 0 {
        Ok(())
    } else {
        Err(ClassFileError::InvalidAttribute {
            attribute: attribute_name.to_string(),
            reason: "trailing bytes inside attribute",
        })
    }
}

fn require_constant_value(
    cp: &ConstantPool,
    index: u16,
    attribute_name: &str,
) -> Result<(), ClassFileError> {
    use crate::classfile::constant_pool::CpEntry;
    match cp.entry(index) {
        Ok(
            CpEntry::Integer(_)
            | CpEntry::Float(_)
            | CpEntry::Long(_)
            | CpEntry::Double(_)
            | CpEntry::String { .. },
        ) => Ok(()),
        Ok(_) => Err(ClassFileError::InvalidAttribute {
            attribute: attribute_name.to_string(),
            reason: "ConstantValue does not point to Integer/Float/Long/Double/String",
        }),
        Err(e) => Err(e),
    }
}
