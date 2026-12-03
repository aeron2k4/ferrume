//! Constant pool (JVMS §4.4).
//!
//! - Mọi lần đọc kiểm tra biên; tag không hợp lệ trả lỗi có kiểu, không panic.
//! - Chuỗi `CONSTANT_Utf8` (modified UTF-8) **intern** thành [`Symbol`].
//! - Entry lưu **raw index**; **lazy resolution**: không dựng object đã resolve
//!   khi đọc; chỉ validate biên/kiểu, resolve theo yêu cầu qua các method
//!   `class_name`, `name_and_type`, `member_ref`, `string_value`, ...
//!
//! CLDC 1.1 / MIDP 2.0 chỉ dùng tập con (không `InvokeDynamic`/`Module`/...),
//! nhưng parser đọc được mọi tag JVMS chuẩn; không từ chối class chỉ vì tag.

use crate::classfile::error::ClassFileError;
use crate::classfile::interner::{Interner, Symbol};
use crate::classfile::mutf8::decode_modified_utf8;
use crate::classfile::reader::Reader;

/// Một slot constant pool.
#[derive(Clone, Debug, PartialEq)]
pub enum CpEntry {
    /// Slot rỗng: index 0, hoặc nửa sau của `long`/`double`.
    Empty,
    /// `CONSTANT_Utf8` — chuỗi modified UTF-8 đã giải mã + intern.
    Utf8(Symbol),
    /// `CONSTANT_Integer`
    Integer(i32),
    /// `CONSTANT_Float`
    Float(f32),
    /// `CONSTANT_Long`
    Long(i64),
    /// `CONSTANT_Double`
    Double(f64),
    /// `CONSTANT_Class` — `name_index` → `CONSTANT_Utf8` (tên class, dạng internal).
    Class {
        /// index `CONSTANT_Utf8`.
        name_index: u16,
    },
    /// `CONSTANT_String` — `string_index` → `CONSTANT_Utf8`.
    String {
        /// index `CONSTANT_Utf8`.
        string_index: u16,
    },
    /// `CONSTANT_Fieldref`
    Fieldref {
        /// `CONSTANT_Class` index.
        class_index: u16,
        /// `CONSTANT_NameAndType` index.
        name_and_type_index: u16,
    },
    /// `CONSTANT_Methodref`
    Methodref {
        /// `CONSTANT_Class` index.
        class_index: u16,
        /// `CONSTANT_NameAndType` index.
        name_and_type_index: u16,
    },
    /// `CONSTANT_InterfaceMethodref`
    InterfaceMethodref {
        /// `CONSTANT_Class` index.
        class_index: u16,
        /// `CONSTANT_NameAndType` index.
        name_and_type_index: u16,
    },
    /// `CONSTANT_NameAndType`
    NameAndType {
        /// name → `CONSTANT_Utf8`.
        name_index: u16,
        /// descriptor → `CONSTANT_Utf8`.
        descriptor_index: u16,
    },
    /// `CONSTANT_MethodHandle`
    MethodHandle {
        /// `reference_kind` 1..=9.
        reference_kind: u8,
        /// index entry được trỏ tới.
        reference_index: u16,
    },
    /// `CONSTANT_MethodType` — `descriptor_index` → `CONSTANT_Utf8`.
    MethodType {
        /// index `CONSTANT_Utf8`.
        descriptor_index: u16,
    },
    /// `CONSTANT_Dynamic`
    Dynamic {
        /// index trong `BootstrapMethods`.
        bootstrap_method_attr_index: u16,
        /// `CONSTANT_NameAndType` index.
        name_and_type_index: u16,
    },
    /// `CONSTANT_InvokeDynamic`
    InvokeDynamic {
        /// index trong `BootstrapMethods`.
        bootstrap_method_attr_index: u16,
        /// `CONSTANT_NameAndType` index.
        name_and_type_index: u16,
    },
    /// `CONSTANT_Module` — `name_index` → `CONSTANT_Utf8`.
    Module {
        /// index `CONSTANT_Utf8`.
        name_index: u16,
    },
    /// `CONSTANT_Package` — `name_index` → `CONSTANT_Utf8`.
    Package {
        /// index `CONSTANT_Utf8`.
        name_index: u16,
    },
}

impl CpEntry {
    /// Tên kiểu entry (cho error message + CLI).
    #[must_use]
    pub fn kind_name(&self) -> &'static str {
        match self {
            CpEntry::Empty => "Empty",
            CpEntry::Utf8(_) => "CONSTANT_Utf8",
            CpEntry::Integer(_) => "CONSTANT_Integer",
            CpEntry::Float(_) => "CONSTANT_Float",
            CpEntry::Long(_) => "CONSTANT_Long",
            CpEntry::Double(_) => "CONSTANT_Double",
            CpEntry::Class { .. } => "CONSTANT_Class",
            CpEntry::String { .. } => "CONSTANT_String",
            CpEntry::Fieldref { .. } => "CONSTANT_Fieldref",
            CpEntry::Methodref { .. } => "CONSTANT_Methodref",
            CpEntry::InterfaceMethodref { .. } => "CONSTANT_InterfaceMethodref",
            CpEntry::NameAndType { .. } => "CONSTANT_NameAndType",
            CpEntry::MethodHandle { .. } => "CONSTANT_MethodHandle",
            CpEntry::MethodType { .. } => "CONSTANT_MethodType",
            CpEntry::Dynamic { .. } => "CONSTANT_Dynamic",
            CpEntry::InvokeDynamic { .. } => "CONSTANT_InvokeDynamic",
            CpEntry::Module { .. } => "CONSTANT_Module",
            CpEntry::Package { .. } => "CONSTANT_Package",
        }
    }
}

/// `CONSTANT_NameAndType` đã resolve: name + descriptor (đã intern).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameAndType {
    /// Tên (method/field name hoặc `<init>`/`<clinit>`).
    pub name: Symbol,
    /// Descriptor JVMS (field/method descriptor).
    pub descriptor: Symbol,
}

/// Loại member reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberRefKind {
    /// `CONSTANT_Fieldref`
    Field,
    /// `CONSTANT_Methodref`
    Method,
    /// `CONSTANT_InterfaceMethodref`
    InterfaceMethod,
}

/// `CONSTANT_Fieldref`/`CONSTANT_Methodref`/`CONSTANT_InterfaceMethodref` đã
/// lazy-resolve thành tên class + name + descriptor (đã intern).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberRef {
    /// Loại reference.
    pub kind: MemberRefKind,
    /// Tên class (dạng internal, `a/b/C`).
    pub class_name: Symbol,
    /// Tên member.
    pub name: Symbol,
    /// Descriptor.
    pub descriptor: Symbol,
}

/// Constant pool đã đọc + validate biên; resolution là lazy.
#[derive(Clone, Debug, Default)]
pub struct ConstantPool {
    /// `entries[0]` luôn `Empty`; `len == constant_pool_count`.
    entries: Vec<CpEntry>,
}

impl ConstantPool {
    /// Độ dài pool (`constant_pool_count`, kể cả slot rỗng index 0 / nửa long-double).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Pool rỗng?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Truy cập slot raw theo index; kiểm tra biên + slot rỗng.
    pub fn entry(&self, index: u16) -> Result<&CpEntry, ClassFileError> {
        let idx = usize::from(index);
        match self.entries.get(idx) {
            None => Err(ClassFileError::ConstantPoolIndexOutOfBounds {
                index,
                len: self.entries.len(),
            }),
            Some(CpEntry::Empty) => Err(ClassFileError::ConstantPoolEntryEmpty { index }),
            Some(e) => Ok(e),
        }
    }

    /// Lặp qua tất cả slot (kể cả `Empty`), kèm index.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &CpEntry)> {
        self.entries.iter().enumerate()
    }

    /// `CONSTANT_Utf8` tại `index` → `&Symbol`. (lazy resolution)
    pub fn utf8(&self, index: u16) -> Result<&Symbol, ClassFileError> {
        match self.entry(index)? {
            CpEntry::Utf8(s) => Ok(s),
            other => Err(ClassFileError::ConstantPoolWrongKind {
                index,
                expected: "CONSTANT_Utf8",
                found: other.kind_name(),
            }),
        }
    }

    /// `CONSTANT_Class` tại `class_index` → tên class đã intern (dạng internal `a/b/C`).
    pub fn class_name(&self, class_index: u16) -> Result<&Symbol, ClassFileError> {
        match self.entry(class_index)? {
            CpEntry::Class { name_index } => self.utf8(*name_index),
            other => Err(ClassFileError::ConstantPoolWrongKind {
                index: class_index,
                expected: "CONSTANT_Class",
                found: other.kind_name(),
            }),
        }
    }

    /// `CONSTANT_String` tại `string_index` → giá trị chuỗi đã intern.
    pub fn string_value(&self, string_index: u16) -> Result<&Symbol, ClassFileError> {
        match self.entry(string_index)? {
            CpEntry::String { string_index: idx } => self.utf8(*idx),
            other => Err(ClassFileError::ConstantPoolWrongKind {
                index: string_index,
                expected: "CONSTANT_String",
                found: other.kind_name(),
            }),
        }
    }

    /// `CONSTANT_NameAndType` tại `index` → [`NameAndType`] đã resolve. (lazy)
    pub fn name_and_type(&self, index: u16) -> Result<NameAndType, ClassFileError> {
        match self.entry(index)? {
            CpEntry::NameAndType {
                name_index,
                descriptor_index,
            } => Ok(NameAndType {
                name: self.utf8(*name_index)?.clone(),
                descriptor: self.utf8(*descriptor_index)?.clone(),
            }),
            other => Err(ClassFileError::ConstantPoolWrongKind {
                index,
                expected: "CONSTANT_NameAndType",
                found: other.kind_name(),
            }),
        }
    }

    /// Field/Method/InterfaceMethod ref tại `index` → [`MemberRef`] đã resolve. (lazy)
    pub fn member_ref(&self, index: u16) -> Result<MemberRef, ClassFileError> {
        let (kind, class_index, name_and_type_index) = match self.entry(index)? {
            CpEntry::Fieldref {
                class_index,
                name_and_type_index,
            } => (MemberRefKind::Field, *class_index, *name_and_type_index),
            CpEntry::Methodref {
                class_index,
                name_and_type_index,
            } => (MemberRefKind::Method, *class_index, *name_and_type_index),
            CpEntry::InterfaceMethodref {
                class_index,
                name_and_type_index,
            } => (
                MemberRefKind::InterfaceMethod,
                *class_index,
                *name_and_type_index,
            ),
            other => {
                return Err(ClassFileError::ConstantPoolWrongKind {
                    index,
                    expected: "CONSTANT_Fieldref/Methodref/InterfaceMethodref",
                    found: other.kind_name(),
                });
            }
        };
        let class_name = self.class_name(class_index)?.clone();
        let nt = self.name_and_type(name_and_type_index)?;
        Ok(MemberRef {
            kind,
            class_name,
            name: nt.name,
            descriptor: nt.descriptor,
        })
    }

    /// Đọc `constant_pool_count` + tất cả entry (bounds-checked), intern `CONSTANT_Utf8`,
    /// rồi `validate()`. Trả pool đã sẵn sàng cho lazy resolution.
    pub(crate) fn read(
        r: &mut Reader<'_>,
        interner: &mut Interner,
    ) -> Result<ConstantPool, ClassFileError> {
        let count = r.u16("constant_pool_count")?;
        // constant_pool_count >= 1 (index 0 không dùng); count==0 sai cấu trúc.
        if count == 0 {
            return Err(ClassFileError::InvalidStructure {
                context: "constant_pool_count",
                reason: "must be at least 1",
            });
        }
        let mut entries: Vec<CpEntry> = Vec::with_capacity(usize::from(count));
        entries.push(CpEntry::Empty); // index 0

        let mut index = 1usize;
        while index < usize::from(count) {
            let tag = r.u8("constant pool tag")?;
            let entry = match tag {
                1 => {
                    // CONSTANT_Utf8
                    let len = r.u16("CONSTANT_Utf8 length")?;
                    let raw = r.take(usize::from(len), "CONSTANT_Utf8 bytes")?;
                    let s = decode_modified_utf8(raw)?;
                    CpEntry::Utf8(interner.intern(&s))
                }
                3 => CpEntry::Integer(r.u32("CONSTANT_Integer")?.cast_signed()),
                4 => CpEntry::Float(f32::from_bits(r.u32("CONSTANT_Float")?)),
                5 => {
                    let v = r.take(8, "CONSTANT_Long")?;
                    let arr: [u8; 8] =
                        v.try_into().map_err(|_| ClassFileError::InvalidStructure {
                            context: "CONSTANT_Long",
                            reason: "need 8 bytes",
                        })?;
                    CpEntry::Long(i64::from_be_bytes(arr))
                }
                6 => {
                    let v = r.take(8, "CONSTANT_Double")?;
                    let arr: [u8; 8] =
                        v.try_into().map_err(|_| ClassFileError::InvalidStructure {
                            context: "CONSTANT_Double",
                            reason: "need 8 bytes",
                        })?;
                    CpEntry::Double(f64::from_be_bytes(arr))
                }
                7 => CpEntry::Class {
                    name_index: r.u16("CONSTANT_Class name_index")?,
                },
                8 => CpEntry::String {
                    string_index: r.u16("CONSTANT_String string_index")?,
                },
                9 => CpEntry::Fieldref {
                    class_index: r.u16("CONSTANT_Fieldref class_index")?,
                    name_and_type_index: r.u16("CONSTANT_Fieldref name_and_type_index")?,
                },
                10 => CpEntry::Methodref {
                    class_index: r.u16("CONSTANT_Methodref class_index")?,
                    name_and_type_index: r.u16("CONSTANT_Methodref name_and_type_index")?,
                },
                11 => CpEntry::InterfaceMethodref {
                    class_index: r.u16("CONSTANT_InterfaceMethodref class_index")?,
                    name_and_type_index: r
                        .u16("CONSTANT_InterfaceMethodref name_and_type_index")?,
                },
                12 => CpEntry::NameAndType {
                    name_index: r.u16("CONSTANT_NameAndType name_index")?,
                    descriptor_index: r.u16("CONSTANT_NameAndType descriptor_index")?,
                },
                15 => {
                    let reference_kind = r.u8("CONSTANT_MethodHandle reference_kind")?;
                    if !(1..=9).contains(&reference_kind) {
                        return Err(ClassFileError::InvalidReferenceKind {
                            kind: reference_kind,
                        });
                    }
                    CpEntry::MethodHandle {
                        reference_kind,
                        reference_index: r.u16("CONSTANT_MethodHandle reference_index")?,
                    }
                }
                16 => CpEntry::MethodType {
                    descriptor_index: r.u16("CONSTANT_MethodType descriptor_index")?,
                },
                17 => CpEntry::Dynamic {
                    bootstrap_method_attr_index: r
                        .u16("CONSTANT_Dynamic bootstrap_method_attr_index")?,
                    name_and_type_index: r.u16("CONSTANT_Dynamic name_and_type_index")?,
                },
                18 => CpEntry::InvokeDynamic {
                    bootstrap_method_attr_index: r
                        .u16("CONSTANT_InvokeDynamic bootstrap_method_attr_index")?,
                    name_and_type_index: r.u16("CONSTANT_InvokeDynamic name_and_type_index")?,
                },
                19 => CpEntry::Module {
                    name_index: r.u16("CONSTANT_Module name_index")?,
                },
                20 => CpEntry::Package {
                    name_index: r.u16("CONSTANT_Package name_index")?,
                },
                _ => {
                    return Err(ClassFileError::InvalidConstantPoolTag { tag, index });
                }
            };

            let extra_slot = matches!(entry, CpEntry::Long(_) | CpEntry::Double(_));
            entries.push(entry);
            index += 1;
            if extra_slot {
                // long/double chiếm 2 slot; slot kế tiếp rỗng.
                // Nếu count không đủ → vòng lặp kết thúc nhưng vec dài quá count → validate bắt.
                entries.push(CpEntry::Empty);
                index += 1;
            }
        }

        // Không cho pool dài quá count (long/double chiếm slot thừa).
        if entries.len() != usize::from(count) {
            return Err(ClassFileError::InvalidStructure {
                context: "constant_pool",
                reason: "long/double overflows constant_pool_count",
            });
        }

        let pool = ConstantPool { entries };
        pool.validate()?;
        Ok(pool)
    }

    /// Kiểm tra toàn vẹn tham chiếu nội bộ (biên + kiểu đích). Không resolve output.
    pub fn validate(&self) -> Result<(), ClassFileError> {
        for (index, e) in self.entries.iter().enumerate() {
            let idx = u16::try_from(index).unwrap_or(u16::MAX);
            match e {
                CpEntry::Empty => {}
                CpEntry::Utf8(_)
                | CpEntry::Integer(_)
                | CpEntry::Float(_)
                | CpEntry::Long(_)
                | CpEntry::Double(_) => {}
                CpEntry::Class { name_index } => {
                    self.require_utf8(*name_index, idx, "CONSTANT_Class name_index")?;
                }
                CpEntry::String { string_index } => {
                    self.require_utf8(*string_index, idx, "CONSTANT_String string_index")?;
                }
                CpEntry::Fieldref {
                    class_index,
                    name_and_type_index,
                }
                | CpEntry::Methodref {
                    class_index,
                    name_and_type_index,
                }
                | CpEntry::InterfaceMethodref {
                    class_index,
                    name_and_type_index,
                } => {
                    self.require_class(*class_index, idx)?;
                    self.require_name_and_type(*name_and_type_index, idx)?;
                }
                CpEntry::NameAndType {
                    name_index,
                    descriptor_index,
                } => {
                    self.require_utf8(*name_index, idx, "CONSTANT_NameAndType name_index")?;
                    self.require_utf8(
                        *descriptor_index,
                        idx,
                        "CONSTANT_NameAndType descriptor_index",
                    )?;
                }
                CpEntry::MethodHandle {
                    reference_kind,
                    reference_index,
                } => {
                    self.validate_method_handle(*reference_kind, *reference_index, idx)?;
                }
                CpEntry::MethodType { descriptor_index } => {
                    self.require_utf8(
                        *descriptor_index,
                        idx,
                        "CONSTANT_MethodType descriptor_index",
                    )?;
                }
                CpEntry::Dynamic {
                    name_and_type_index,
                    ..
                }
                | CpEntry::InvokeDynamic {
                    name_and_type_index,
                    ..
                } => {
                    self.require_name_and_type(*name_and_type_index, idx)?;
                }
                CpEntry::Module { name_index } | CpEntry::Package { name_index } => {
                    self.require_utf8(*name_index, idx, "name_index")?;
                }
            }
        }
        Ok(())
    }

    fn require_utf8(
        &self,
        target: u16,
        from: u16,
        detail: &'static str,
    ) -> Result<(), ClassFileError> {
        match self.raw(target)? {
            CpEntry::Utf8(_) => Ok(()),
            _ => Err(ClassFileError::InvalidConstantPoolReference {
                index: from,
                detail,
            }),
        }
    }

    fn require_class(&self, target: u16, from: u16) -> Result<(), ClassFileError> {
        match self.raw(target)? {
            CpEntry::Class { .. } => Ok(()),
            _ => Err(ClassFileError::InvalidConstantPoolReference {
                index: from,
                detail: "class_index does not point to CONSTANT_Class",
            }),
        }
    }

    fn require_name_and_type(&self, target: u16, from: u16) -> Result<(), ClassFileError> {
        match self.raw(target)? {
            CpEntry::NameAndType { .. } => Ok(()),
            _ => Err(ClassFileError::InvalidConstantPoolReference {
                index: from,
                detail: "name_and_type_index does not point to CONSTANT_NameAndType",
            }),
        }
    }

    fn validate_method_handle(
        &self,
        reference_kind: u8,
        reference_index: u16,
        from: u16,
    ) -> Result<(), ClassFileError> {
        // reference_kind đã kiểm 1..=9 lúc đọc; kiểm lại cho chắc.
        if !(1..=9).contains(&reference_kind) {
            return Err(ClassFileError::InvalidReferenceKind {
                kind: reference_kind,
            });
        }
        let ok = match reference_kind {
            1..=4 => matches!(self.raw(reference_index)?, CpEntry::Fieldref { .. }),
            5 | 8 => matches!(self.raw(reference_index)?, CpEntry::Methodref { .. }),
            6 | 7 => matches!(
                self.raw(reference_index)?,
                CpEntry::Methodref { .. } | CpEntry::InterfaceMethodref { .. }
            ),
            9 => matches!(
                self.raw(reference_index)?,
                CpEntry::InterfaceMethodref { .. }
            ),
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err(ClassFileError::InvalidConstantPoolReference {
                index: from,
                detail: "MethodHandle reference_index does not match reference_kind",
            })
        }
    }

    /// Raw slot không check `Empty` (dùng trong validate); vẫn check biên.
    fn raw(&self, index: u16) -> Result<&CpEntry, ClassFileError> {
        self.entries
            .get(usize::from(index))
            .ok_or(ClassFileError::ConstantPoolIndexOutOfBounds {
                index,
                len: self.entries.len(),
            })
    }

    /// Kiểm tra `index` trỏ vào kiểu `Class` (dùng cho field/method/this/super/interfaces...).
    pub fn require_class_index(&self, index: u16) -> Result<(), ClassFileError> {
        match self.raw(index)? {
            CpEntry::Class { .. } => Ok(()),
            _ => Err(ClassFileError::ConstantPoolWrongKind {
                index,
                expected: "CONSTANT_Class",
                found: self.raw(index)?.kind_name(),
            }),
        }
    }

    /// Kiểm tra `index` trỏ vào `CONSTANT_Utf8`.
    pub fn require_utf8_index(&self, index: u16) -> Result<(), ClassFileError> {
        match self.raw(index)? {
            CpEntry::Utf8(_) => Ok(()),
            other => Err(ClassFileError::ConstantPoolWrongKind {
                index,
                expected: "CONSTANT_Utf8",
                found: other.kind_name(),
            }),
        }
    }
}
