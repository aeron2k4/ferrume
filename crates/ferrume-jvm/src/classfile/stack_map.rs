//! StackMap (CLDC 1.1, attribute `StackMap`) + StackMapTable (JVMS §4.7.4,
//! attribute `StackMapTable`).
//!
//! **Không** kiểm tra bytecode đầy đủ; chỉ parse CẤU TRÚC stack map để **giữ lại
//! cho kiểm tra kiểu sau này**. Mọi lần đọc kiểm tra biên; lỗi có kiểu, không panic.
//!
//! - CLDC 1.1 `StackMap`: full frames, mỗi frame có `offset` + locals + stack.
//! - JVMS `StackMapTable`: frame compact (`same`, `chop`, `append`, `full`, ...)
//!   với `offset_delta`.
//!
//! `verification_type_info` tag 7 (`ITEM_Object`) → index `CONSTANT_Class`
//! (lazy resolution qua [`ConstantPool::class_name`]); tag 8 (`ITEM_Uninitialized`)
//! → `offset`.

use crate::classfile::constant_pool::ConstantPool;
use crate::classfile::error::ClassFileError;
use crate::classfile::reader::Reader;

/// `ITEM_Top`
pub const ITEM_TOP: u8 = 0;
/// `ITEM_Integer`
pub const ITEM_INTEGER: u8 = 1;
/// `ITEM_Float`
pub const ITEM_FLOAT: u8 = 2;
/// `ITEM_Double`
pub const ITEM_DOUBLE: u8 = 3;
/// `ITEM_Long`
pub const ITEM_LONG: u8 = 4;
/// `ITEM_Null`
pub const ITEM_NULL: u8 = 5;
/// `ITEM_UninitializedThis`
pub const ITEM_UNINITIALIZED_THIS: u8 = 6;
/// `ITEM_Object`
pub const ITEM_OBJECT: u8 = 7;
/// `ITEM_Uninitialized`
pub const ITEM_UNINITIALIZED: u8 = 8;

/// `verification_type_info` (JVMS §4.7.2 / CLDC StackMap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerificationType {
    /// `ITEM_Top` (0)
    Top,
    /// `ITEM_Integer` (1)
    Integer,
    /// `ITEM_Float` (2)
    Float,
    /// `ITEM_Double` (3)
    Double,
    /// `ITEM_Long` (4)
    Long,
    /// `ITEM_Null` (5)
    Null,
    /// `ITEM_UninitializedThis` (6)
    UninitializedThis,
    /// `ITEM_Object` (7) — `cpool_index` → `CONSTANT_Class` (lazy resolution).
    Object {
        /// index `CONSTANT_Class`.
        class_index: u16,
    },
    /// `ITEM_Uninitialized` (8) — `offset` trong bytecode.
    Uninitialized {
        /// offset.
        offset: u16,
    },
}

impl VerificationType {
    fn read(r: &mut Reader<'_>, cp: &ConstantPool) -> Result<VerificationType, ClassFileError> {
        let tag = r.u8("verification_type tag")?;
        match tag {
            ITEM_TOP => Ok(VerificationType::Top),
            ITEM_INTEGER => Ok(VerificationType::Integer),
            ITEM_FLOAT => Ok(VerificationType::Float),
            ITEM_DOUBLE => Ok(VerificationType::Double),
            ITEM_LONG => Ok(VerificationType::Long),
            ITEM_NULL => Ok(VerificationType::Null),
            ITEM_UNINITIALIZED_THIS => Ok(VerificationType::UninitializedThis),
            ITEM_OBJECT => {
                let class_index = r.u16("ITEM_Object cpool_index")?;
                cp.require_class_index(class_index)?;
                Ok(VerificationType::Object { class_index })
            }
            ITEM_UNINITIALIZED => {
                let offset = r.u16("ITEM_Uninitialized offset")?;
                Ok(VerificationType::Uninitialized { offset })
            }
            _ => Err(ClassFileError::InvalidVerificationTypeTag { tag }),
        }
    }
}

// ---------------------------------------------------------------------------
// CLDC 1.1 StackMap
// ---------------------------------------------------------------------------

/// CLDC 1.1 `StackMap` attribute (name `"StackMap"`, nested trong `Code`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StackMapAttribute {
    /// Các stack map frame (full frames).
    pub entries: Vec<StackMapFrame>,
}

/// CLDC `stack_map_frame`: full frame tại `offset`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackMapFrame {
    /// `offset` — vị trí bytecode trong `Code.code`.
    pub offset: u16,
    /// Local verification types.
    pub locals: Vec<VerificationType>,
    /// Operand stack verification types.
    pub stack: Vec<VerificationType>,
}

impl StackMapAttribute {
    pub(crate) fn parse(
        data: &[u8],
        cp: &ConstantPool,
        attribute_name: &str,
    ) -> Result<StackMapAttribute, ClassFileError> {
        let mut r = Reader::new(data);
        let number_of_entries = r.u16("StackMap number_of_entries")?;
        let mut entries = Vec::with_capacity(usize::from(number_of_entries));
        for _ in 0..number_of_entries {
            let offset = r.u16("StackMap frame offset")?;
            let number_of_locals = r.u16("StackMap number_of_locals")?;
            let mut locals = Vec::with_capacity(usize::from(number_of_locals));
            for _ in 0..number_of_locals {
                locals.push(VerificationType::read(&mut r, cp)?);
            }
            let number_of_stack = r.u16("StackMap number_of_stack_items")?;
            let mut stack = Vec::with_capacity(usize::from(number_of_stack));
            for _ in 0..number_of_stack {
                stack.push(VerificationType::read(&mut r, cp)?);
            }
            entries.push(StackMapFrame {
                offset,
                locals,
                stack,
            });
        }
        require_consumed(&r, attribute_name)?;
        Ok(StackMapAttribute { entries })
    }
}

// ---------------------------------------------------------------------------
// JVMS StackMapTable
// ---------------------------------------------------------------------------

/// JVMS `StackMapTable` attribute (name `"StackMapTable"`, nested trong `Code`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StackMapTableAttribute {
    /// Các `stack_map_frame`.
    pub entries: Vec<StackMapTableFrame>,
}

/// JVMS `stack_map_frame` (đã normalize; `offset_delta` giữ nguyên).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StackMapTableFrame {
    /// `same_frame` / `same_frame_extended`: locals không đổi, stack rỗng.
    Same {
        /// `offset_delta`.
        offset_delta: u16,
    },
    /// `same_locals_1_stack_item_frame` (+ extended): locals không đổi, 1 stack item.
    SameLocals1StackItem {
        /// `offset_delta`.
        offset_delta: u16,
        /// stack item.
        stack: VerificationType,
    },
    /// `chop_frame`: cắt `k` local cuối (k=1..=3), stack rỗng.
    Chop {
        /// `offset_delta`.
        offset_delta: u16,
        /// số local bị cắt (frame_type 248→3, 249→2, 250→1).
        chopped: u8,
    },
    /// `append_frame`: thêm local, stack rỗng.
    Append {
        /// `offset_delta`.
        offset_delta: u16,
        /// local thêm.
        locals: Vec<VerificationType>,
    },
    /// `full_frame`.
    Full {
        /// `offset_delta`.
        offset_delta: u16,
        /// locals.
        locals: Vec<VerificationType>,
        /// stack.
        stack: Vec<VerificationType>,
    },
}

impl StackMapTableAttribute {
    pub(crate) fn parse(
        data: &[u8],
        cp: &ConstantPool,
        attribute_name: &str,
    ) -> Result<StackMapTableAttribute, ClassFileError> {
        let mut r = Reader::new(data);
        let number_of_entries = r.u16("StackMapTable number_of_entries")?;
        let mut entries = Vec::with_capacity(usize::from(number_of_entries));
        for _ in 0..number_of_entries {
            let frame_type = r.u8("stack_map_frame frame_type")?;
            let frame = match frame_type {
                // same_frame: frame_type 0..=63, offset_delta = frame_type
                0..=63 => StackMapTableFrame::Same {
                    offset_delta: u16::from(frame_type),
                },
                // same_locals_1_stack_item_frame: 64..=127, offset_delta = frame_type - 64
                64..=127 => {
                    let stack = VerificationType::read(&mut r, cp)?;
                    StackMapTableFrame::SameLocals1StackItem {
                        offset_delta: u16::from(frame_type - 64),
                        stack,
                    }
                }
                // same_locals_1_stack_item_frame_extended: 247
                247 => {
                    let offset_delta =
                        r.u16("same_locals_1_stack_item_frame_extended offset_delta")?;
                    let stack = VerificationType::read(&mut r, cp)?;
                    StackMapTableFrame::SameLocals1StackItem {
                        offset_delta,
                        stack,
                    }
                }
                // chop_frame: 248..=250, chopped = 251 - frame_type
                248..=250 => {
                    let offset_delta = r.u16("chop_frame offset_delta")?;
                    StackMapTableFrame::Chop {
                        offset_delta,
                        chopped: 251 - frame_type,
                    }
                }
                // same_frame_extended: 251
                251 => {
                    let offset_delta = r.u16("same_frame_extended offset_delta")?;
                    StackMapTableFrame::Same { offset_delta }
                }
                // append_frame: 252..=254, number_of_locals = frame_type - 251
                252..=254 => {
                    let offset_delta = r.u16("append_frame offset_delta")?;
                    let n = frame_type - 251;
                    let mut locals = Vec::with_capacity(usize::from(n));
                    for _ in 0..n {
                        locals.push(VerificationType::read(&mut r, cp)?);
                    }
                    StackMapTableFrame::Append {
                        offset_delta,
                        locals,
                    }
                }
                // full_frame: 255
                255 => {
                    let offset_delta = r.u16("full_frame offset_delta")?;
                    let number_of_locals = r.u16("full_frame number_of_locals")?;
                    let mut locals = Vec::with_capacity(usize::from(number_of_locals));
                    for _ in 0..number_of_locals {
                        locals.push(VerificationType::read(&mut r, cp)?);
                    }
                    let number_of_stack = r.u16("full_frame number_of_stack_items")?;
                    let mut stack = Vec::with_capacity(usize::from(number_of_stack));
                    for _ in 0..number_of_stack {
                        stack.push(VerificationType::read(&mut r, cp)?);
                    }
                    StackMapTableFrame::Full {
                        offset_delta,
                        locals,
                        stack,
                    }
                }
                _ => return Err(ClassFileError::InvalidStackMapFrameType { frame_type }),
            };
            entries.push(frame);
        }
        require_consumed(&r, attribute_name)?;
        Ok(StackMapTableAttribute { entries })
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
