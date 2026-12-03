//! Chạy `<clinit>` ở **mức tối thiểu** (issue #4): KHÔNG phải interpreter đầy đủ
//! (đó là issue #5), KHÔNG kiểm tra bytecode (verifier tách riêng).
//!
//! Tập opcode hỗ trợ (subset an toàn, không có effect lên stack frame ngoài
//! stack đẩy/đẩy ra đơn giản + `putstatic`/`getstatic` trên chính class):
//! - `nop`, `return` (kết thúc `<clinit>`)
//! - `aconst_null`, `iconst_*`, `lconst_*`, `fconst_*`, `dconst_*`
//! - `bipush`, `sipush`
//! - `ldc`, `ldc_w`, `ldc2_w`
//! - `pop`, `pop2`
//! - `putstatic` / `getstatic` chỉ trên field static của **chính class**
//!   (own-class); target class khác → [`ClinitError::UnsupportedStaticTarget`].
//!
//! Bất kỳ opcode nào ngoài subset → [`ClinitError::UnsupportedOpcode`]; KHÔNG
//! âm thầm bỏ qua. Operand thiếu/tràn → [`ClinitError::Malformed`]. Constant pool
//! lỗi → [`ClinitError::ConstantPool`]. Không panic.

use std::collections::BTreeMap;

use crate::classfile::{ClassFile, ClassFileError, CpEntry, MemberRefKind};

use super::classgen::{CLINIT_DESCRIPTOR, CLINIT_NAME};

// Opcodes (JVMS §6) hỗ trợ subset.
const OP_NOP: u8 = 0x00;
const OP_ACONST_NULL: u8 = 0x01;
const OP_ICONST_M1: u8 = 0x02;
const OP_ICONST_0: u8 = 0x03;
const OP_ICONST_5: u8 = 0x08;
const OP_LCONST_0: u8 = 0x09;
const OP_LCONST_1: u8 = 0x0a;
const OP_FCONST_0: u8 = 0x0b;
const OP_FCONST_2: u8 = 0x0d;
const OP_DCONST_0: u8 = 0x0e;
const OP_DCONST_1: u8 = 0x0f;
const OP_BIPUSH: u8 = 0x10;
const OP_SIPUSH: u8 = 0x11;
const OP_LDC: u8 = 0x12;
const OP_LDC_W: u8 = 0x13;
const OP_LDC2_W: u8 = 0x14;
const OP_GETSTATIC: u8 = 0xb2;
const OP_PUTSTATIC: u8 = 0xb3;
const OP_POP: u8 = 0x57;
const OP_POP2: u8 = 0x58;
const OP_RETURN: u8 = 0xb1;

/// Giá trị runtime tối thiểu trên stack / static field trong `<clinit>`.
#[derive(Clone, Debug, PartialEq)]
pub enum ClinitValue {
    /// `int`/`boolean`/`byte`/`short`/`char`.
    Int(i32),
    /// `long`.
    Long(i64),
    /// `float`.
    Float(f32),
    /// `double`.
    Double(f64),
    /// Reference (tên class dạng internal hoặc string).
    Reference(String),
    /// `null`.
    Null,
}

/// Lỗi khi chạy `<clinit>` mức tối thiểu. Không panic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClinitError {
    /// Opcode ngoài subset hỗ trợ (không phải kiểm tra bytecode; chỉ cho biết
    /// không chạy được ở mức tối thiểu).
    UnsupportedOpcode {
        /// Mã opcode.
        opcode: u8,
        /// Vị trí byte trong `code`.
        pc: usize,
    },
    /// Operand thiếu / tràn / constant sai kiểu ở mức tối thiểu.
    Malformed {
        /// Mô tả.
        message: String,
    },
    /// Lỗi constant pool khi resolve.
    ConstantPool(ClassFileError),
    /// `putstatic`/`getstatic` trỏ field của class khác (ngoài phạm vi tối thiểu).
    UnsupportedStaticTarget {
        /// Class target.
        target: String,
    },
}

impl std::fmt::Display for ClinitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClinitError::UnsupportedOpcode { opcode, pc } => {
                write!(f, "unsupported clinit opcode 0x{opcode:02x} at pc {pc}")
            }
            ClinitError::Malformed { message } => write!(f, "malformed clinit: {message}"),
            ClinitError::ConstantPool(e) => write!(f, "clinit constant pool error: {e}"),
            ClinitError::UnsupportedStaticTarget { target } => {
                write!(f, "unsupported static target {target}")
            }
        }
    }
}

impl std::error::Error for ClinitError {}

impl From<ClassFileError> for ClinitError {
    fn from(e: ClassFileError) -> Self {
        ClinitError::ConstantPool(e)
    }
}

/// Tìm `<clinit>` (`()V`, không args). Trả `None` nếu class không có.
fn find_clinit(
    class_file: &ClassFile,
) -> Result<Option<&crate::classfile::MethodInfo>, ClinitError> {
    let cp = &class_file.constant_pool;
    for m in &class_file.methods {
        if m.name(cp)?.as_str() == CLINIT_NAME && m.descriptor(cp)?.as_str() == CLINIT_DESCRIPTOR {
            return Ok(Some(m));
        }
    }
    Ok(None)
}

/// Chạy `<clinit>` của `class_file` mức tối thiểu.
///
/// - `Ok(false)`: class không có `<clinit>` (không có gì để chạy).
/// - `Ok(true)`: có `<clinit>` và đã chạy subset hợp lệ đến `return`.
/// - `Err(..)`: `<clinit>` không chạy được ở mức tối thiểu (không âm thầm bỏ qua).
///
/// `statics`: bảng static field (theo tên) của chính class; `putstatic` own-class
/// ghi vào đây, `getstatic` own-class đọc từ đây.
pub fn execute_clinit_minimal(
    class_file: &ClassFile,
    self_name: &str,
    statics: &mut BTreeMap<String, ClinitValue>,
) -> Result<bool, ClinitError> {
    let Some(method) = find_clinit(class_file)? else {
        return Ok(false);
    };

    let cp = &class_file.constant_pool;
    // `<clinit>` luôn có Code (không abstract/native); nếu thiếu coi như không có
    // bytecode để chạy nhưng vẫn tính là đã có <clinit> chạy 1 lần.
    let Some(code_attr) = method.code() else {
        return Ok(true);
    };
    let code = &code_attr.code;

    let mut stack: Vec<ClinitValue> = Vec::new();
    let mut pc: usize = 0;

    while pc < code.len() {
        let op_pc = pc;
        let op = code[pc];
        pc += 1;
        match op {
            OP_RETURN => return Ok(true),
            OP_NOP => {}
            OP_ACONST_NULL => stack.push(ClinitValue::Null),
            OP_ICONST_M1..=OP_ICONST_5 => {
                let v = i32::from(op) - i32::from(OP_ICONST_0);
                stack.push(ClinitValue::Int(v));
            }
            OP_LCONST_0 => stack.push(ClinitValue::Long(0)),
            OP_LCONST_1 => stack.push(ClinitValue::Long(1)),
            OP_FCONST_0..=OP_FCONST_2 => {
                let v = f32::from(op - OP_FCONST_0);
                stack.push(ClinitValue::Float(v));
            }
            OP_DCONST_0 => stack.push(ClinitValue::Double(0.0)),
            OP_DCONST_1 => stack.push(ClinitValue::Double(1.0)),
            OP_BIPUSH => {
                let b = read_u8(code, &mut pc, op_pc)?;
                stack.push(ClinitValue::Int(i32::from(b as i8)));
            }
            OP_SIPUSH => {
                let v = read_u16(code, &mut pc, op_pc)?;
                stack.push(ClinitValue::Int(i32::from(v as i16)));
            }
            OP_LDC => {
                let idx = u16::from(read_u8(code, &mut pc, op_pc)?);
                let val = constant_to_value(cp, cp.entry(idx)?)?;
                stack.push(val);
            }
            OP_LDC_W => {
                let idx = read_u16(code, &mut pc, op_pc)?;
                let val = constant_to_value(cp, cp.entry(idx)?)?;
                stack.push(val);
            }
            OP_LDC2_W => {
                let idx = read_u16(code, &mut pc, op_pc)?;
                let val = constant_to_value(cp, cp.entry(idx)?)?;
                stack.push(val);
            }
            OP_POP => {
                stack.pop().ok_or_else(|| malformed("pop on empty stack"))?;
            }
            OP_POP2 => {
                // pop2: xử lý long/double (1 slot logic) hoặc 2 value; mức tối
                // thiểu chỉ cần pop 1 giá trị đã push; giữ đơn giản + không verify.
                stack
                    .pop()
                    .ok_or_else(|| malformed("pop2 on empty stack"))?;
            }
            OP_GETSTATIC => {
                let idx = read_u16(code, &mut pc, op_pc)?;
                let member = cp.member_ref(idx)?;
                ensure_own_static(self_name, &member)?;
                let value = statics
                    .get(member.name.as_str())
                    .cloned()
                    .unwrap_or(ClinitValue::Null);
                stack.push(value);
            }
            OP_PUTSTATIC => {
                let idx = read_u16(code, &mut pc, op_pc)?;
                let member = cp.member_ref(idx)?;
                ensure_own_static(self_name, &member)?;
                let value = stack
                    .pop()
                    .ok_or_else(|| malformed("putstatic on empty stack"))?;
                statics.insert(member.name.as_str().to_owned(), value);
            }
            other => {
                return Err(ClinitError::UnsupportedOpcode {
                    opcode: other,
                    pc: op_pc,
                });
            }
        }
    }

    // Kết thúc code mà không gặp `return`: JVM verifier sẽ từ chối; ở mức tối
    // thiểu báo malformed, không coi như đã chạy.
    Err(malformed("clinit ended without return"))
}

fn ensure_own_static(
    self_name: &str,
    member: &crate::classfile::MemberRef,
) -> Result<(), ClinitError> {
    if member.kind != MemberRefKind::Field {
        return Err(ClinitError::UnsupportedStaticTarget {
            target: member.class_name.as_str().to_owned(),
        });
    }
    if member.class_name.as_str() != self_name {
        return Err(ClinitError::UnsupportedStaticTarget {
            target: member.class_name.as_str().to_owned(),
        });
    }
    Ok(())
}

fn constant_to_value(
    cp: &crate::classfile::ConstantPool,
    entry: &CpEntry,
) -> Result<ClinitValue, ClinitError> {
    match entry {
        CpEntry::Integer(v) => Ok(ClinitValue::Int(*v)),
        CpEntry::Float(v) => Ok(ClinitValue::Float(*v)),
        CpEntry::Long(v) => Ok(ClinitValue::Long(*v)),
        CpEntry::Double(v) => Ok(ClinitValue::Double(*v)),
        CpEntry::String { string_index } => Ok(ClinitValue::Reference(
            cp.utf8(*string_index)?.as_str().to_owned(),
        )),
        CpEntry::Class { name_index } => Ok(ClinitValue::Reference(
            cp.utf8(*name_index)?.as_str().to_owned(),
        )),
        other => Err(malformed(&format!(
            "unsupported constant {} for clinit push",
            other.kind_name()
        ))),
    }
}

fn read_u8(code: &[u8], pc: &mut usize, op_pc: usize) -> Result<u8, ClinitError> {
    let b = *code
        .get(*pc)
        .ok_or_else(|| malformed(&format!("truncated operand at pc {op_pc}")))?;
    *pc += 1;
    Ok(b)
}

fn read_u16(code: &[u8], pc: &mut usize, op_pc: usize) -> Result<u16, ClinitError> {
    let hi = read_u8(code, pc, op_pc)?;
    let lo = read_u8(code, pc, op_pc)?;
    Ok((u16::from(hi) << 8) | u16::from(lo))
}

fn malformed(message: &str) -> ClinitError {
    ClinitError::Malformed {
        message: message.to_owned(),
    }
}
