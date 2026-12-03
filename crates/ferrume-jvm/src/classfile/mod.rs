//! Parser class file Java + constant pool (issue #3, ferrume-jvm).
//!
//! Phạm vi (KHÔNG làm thực thi bytecode, class loader, kiểm tra bytecode đầy đủ):
//! - đọc **magic** (`0xCAFEBABE`), **version** (minor/major);
//! - đọc **constant pool** (mọi tag JVMS chuẩn; CLDC 1.1/MIDP 2.0 là tập con);
//! - đọc **fields**, **methods**, **attributes** (không drop; raw giữ lại);
//! - **intern** chuỗi/tên ([`Symbol`]); **lazy resolution** ([`ConstantPool`]);
//! - **kiểm tra biên mọi lần đọc**; **lỗi có kiểu** ([`ClassFileError`]); **không panic**;
//! - **giữ StackMap** (CLDC `StackMap` + JVMS `StackMapTable`) cho kiểm tra kiểu sau này.
//!
//! Classlib target CLDC 1.1 / MIDP 2.0 (docs/DECISIONS.md); parser đọc class file
//! thật bất kể version, không verify bytecode.
//!
//! ```no_run
//! use ferrume_jvm::classfile::ClassFile;
//! let bytes = std::fs::read("Foo.class").unwrap();
//! let class = ClassFile::parse(&bytes).unwrap();
//! let name = class.this_class_name().unwrap();
//! println!("class {name} version {}.{}", class.major_version, class.minor_version);
//! ```

pub mod attribute;
pub mod constant_pool;
pub mod error;
pub mod flags;
pub mod interner;
pub mod mutf8;
pub mod reader;
pub mod stack_map;

pub use attribute::{AttributeInfo, AttributeKind, CodeAttribute, ExceptionHandler};
pub use constant_pool::{ConstantPool, CpEntry, MemberRef, MemberRefKind, NameAndType};
pub use error::ClassFileError;
pub use flags::{ClassAccessFlags, FieldAccessFlags, MethodAccessFlags};
pub use interner::{Interner, Symbol};
pub use stack_map::{
    StackMapAttribute, StackMapFrame, StackMapTableAttribute, StackMapTableFrame, VerificationType,
};

use crate::classfile::attribute::read_attributes;
use crate::classfile::constant_pool::ConstantPool as Cp;
use crate::classfile::reader::Reader;

/// Magic number class file: `0xCAFEBABE`.
pub const CLASS_FILE_MAGIC: u32 = 0xCAFE_BABE;

/// Class file đã phân tích. Structure; không thực thi/class loader.
#[derive(Clone, Debug)]
pub struct ClassFile {
    /// `minor_version`.
    pub minor_version: u16,
    /// `major_version`.
    pub major_version: u16,
    /// Constant pool (đã intern, validate biên; lazy resolution).
    pub constant_pool: ConstantPool,
    /// Class access flags.
    pub access_flags: ClassAccessFlags,
    /// `this_class` index → `CONSTANT_Class`.
    pub this_class: u16,
    /// `super_class` index → `CONSTANT_Class`; `None` khi `super_class == 0`
    /// (ví dụ `java.lang.Object`, hoặc module).
    pub super_class: Option<u16>,
    /// `interfaces` — `CONSTANT_Class` index table.
    pub interfaces: Vec<u16>,
    /// `fields`.
    pub fields: Vec<FieldInfo>,
    /// `methods`.
    pub methods: Vec<MethodInfo>,
    /// class-level `attributes`.
    pub attributes: Vec<AttributeInfo>,
}

/// `field_info`.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldInfo {
    /// Field access flags.
    pub access_flags: FieldAccessFlags,
    /// `name_index` → `CONSTANT_Utf8`.
    pub name_index: u16,
    /// `descriptor_index` → `CONSTANT_Utf8`.
    pub descriptor_index: u16,
    /// field attributes.
    pub attributes: Vec<AttributeInfo>,
}

impl FieldInfo {
    /// Tên field đã intern (lazy resolution qua pool).
    pub fn name<'a>(&self, cp: &'a ConstantPool) -> Result<&'a Symbol, ClassFileError> {
        cp.utf8(self.name_index)
    }
    /// Field descriptor đã intern.
    pub fn descriptor<'a>(&self, cp: &'a ConstantPool) -> Result<&'a Symbol, ClassFileError> {
        cp.utf8(self.descriptor_index)
    }
}

/// `method_info`.
#[derive(Clone, Debug, PartialEq)]
pub struct MethodInfo {
    /// Method access flags.
    pub access_flags: MethodAccessFlags,
    /// `name_index` → `CONSTANT_Utf8`.
    pub name_index: u16,
    /// `descriptor_index` → `CONSTANT_Utf8`.
    pub descriptor_index: u16,
    /// method attributes (gồm `Code`, `Exceptions`, ...).
    pub attributes: Vec<AttributeInfo>,
}

impl MethodInfo {
    /// Tên method đã intern.
    pub fn name<'a>(&self, cp: &'a ConstantPool) -> Result<&'a Symbol, ClassFileError> {
        cp.utf8(self.name_index)
    }
    /// Method descriptor đã intern.
    pub fn descriptor<'a>(&self, cp: &'a ConstantPool) -> Result<&'a Symbol, ClassFileError> {
        cp.utf8(self.descriptor_index)
    }
    /// `Code` attribute, nếu có (method abstract/native không có).
    #[must_use]
    pub fn code(&self) -> Option<&CodeAttribute> {
        self.attributes.iter().find_map(|a| match &a.kind {
            AttributeKind::Code(c) if a.name.as_str() == attribute::ATTR_CODE => Some(c),
            _ => None,
        })
    }
}

impl ClassFile {
    /// Parse class file từ bytes. Kiểm tra biên mọi lần đọc; không panic;
    /// magic sai/file hỏng/cắt ngắn → [`ClassFileError`].
    pub fn parse(bytes: &[u8]) -> Result<ClassFile, ClassFileError> {
        let mut interner = Interner::new();
        Self::parse_with_interner(bytes, &mut interner)
    }

    /// Như [`ClassFile::parse`] nhưng dùng [`Interner`] chung (intern xuyên class).
    pub fn parse_with_interner(
        bytes: &[u8],
        interner: &mut Interner,
    ) -> Result<ClassFile, ClassFileError> {
        let mut r = Reader::new(bytes);

        let magic = r.u32("magic")?;
        if magic != CLASS_FILE_MAGIC {
            return Err(ClassFileError::InvalidMagic { found: magic });
        }
        let minor_version = r.u16("minor_version")?;
        let major_version = r.u16("major_version")?;

        let constant_pool = Cp::read(&mut r, interner)?;

        let access_flags = ClassAccessFlags(r.u16("access_flags")?);
        let this_class = r.u16("this_class")?;
        constant_pool.require_class_index(this_class)?;

        let super_class_raw = r.u16("super_class")?;
        let super_class = if super_class_raw == 0 {
            None
        } else {
            constant_pool.require_class_index(super_class_raw)?;
            Some(super_class_raw)
        };

        let interfaces_count = r.u16("interfaces_count")?;
        let mut interfaces = Vec::with_capacity(usize::from(interfaces_count));
        for _ in 0..interfaces_count {
            let idx = r.u16("interfaces")?;
            constant_pool.require_class_index(idx)?;
            interfaces.push(idx);
        }

        let fields_count = r.u16("fields_count")?;
        let mut fields = Vec::with_capacity(usize::from(fields_count));
        for _ in 0..fields_count {
            let access_flags = FieldAccessFlags(r.u16("field access_flags")?);
            let name_index = r.u16("field name_index")?;
            let descriptor_index = r.u16("field descriptor_index")?;
            constant_pool.require_utf8_index(name_index)?;
            constant_pool.require_utf8_index(descriptor_index)?;
            let attributes = read_attributes(&mut r, &constant_pool, "field attributes_count")?;
            fields.push(FieldInfo {
                access_flags,
                name_index,
                descriptor_index,
                attributes,
            });
        }

        let methods_count = r.u16("methods_count")?;
        let mut methods = Vec::with_capacity(usize::from(methods_count));
        for _ in 0..methods_count {
            let access_flags = MethodAccessFlags(r.u16("method access_flags")?);
            let name_index = r.u16("method name_index")?;
            let descriptor_index = r.u16("method descriptor_index")?;
            constant_pool.require_utf8_index(name_index)?;
            constant_pool.require_utf8_index(descriptor_index)?;
            let attributes = read_attributes(&mut r, &constant_pool, "method attributes_count")?;
            methods.push(MethodInfo {
                access_flags,
                name_index,
                descriptor_index,
                attributes,
            });
        }

        let attributes = read_attributes(&mut r, &constant_pool, "attributes_count")?;

        // Không còn byte thừa: class file kết thúc đúng sau attributes.
        if r.remaining() != 0 {
            return Err(ClassFileError::TrailingBytes {
                context: "class file",
                remaining: r.remaining(),
            });
        }

        Ok(ClassFile {
            minor_version,
            major_version,
            constant_pool,
            access_flags,
            this_class,
            super_class,
            interfaces,
            fields,
            methods,
            attributes,
        })
    }

    /// Tên class (`this_class`) đã intern, dạng internal `a/b/C`. (lazy resolution)
    pub fn this_class_name(&self) -> Result<&Symbol, ClassFileError> {
        self.constant_pool.class_name(self.this_class)
    }

    /// Tên super class đã intern; `None` nếu `super_class == 0`. (lazy resolution)
    pub fn super_class_name(&self) -> Result<Option<&Symbol>, ClassFileError> {
        match self.super_class {
            None => Ok(None),
            Some(idx) => Ok(Some(self.constant_pool.class_name(idx)?)),
        }
    }

    /// Tên các interface đã intern. (lazy resolution)
    pub fn interface_names(&self) -> Result<Vec<&Symbol>, ClassFileError> {
        self.interfaces
            .iter()
            .map(|&idx| self.constant_pool.class_name(idx))
            .collect()
    }
}
