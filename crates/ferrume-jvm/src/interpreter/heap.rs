//! Heap tối thiểu cho object/array (issue #5). **KHÔNG GC** — heap arena +
//! mark-sweep là issue #8. Mỗi [`HeapEntry`] cấp phát mới push vào `Vec`, không
//! free. Không `unsafe`.
//!
//! Object instance field keyed theo **tên field**. Array element 1 slot/value.

use std::collections::BTreeMap;

use super::value::{ObjRef, Value};

/// Object instance: tên class + instance field.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// Tên class internal `a/b/C`.
    pub class_name: String,
    /// Instance field (keyed tên) — giá trị hiện tại.
    pub fields: BTreeMap<String, Value>,
}

/// Loại phần tử mảng (JVMS `newarray` type + `anewarray` reference).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrayKind {
    /// `boolean`.
    Boolean,
    /// `byte`.
    Byte,
    /// `char`.
    Char,
    /// `short`.
    Short,
    /// `int`.
    Int,
    /// `long`.
    Long,
    /// `float`.
    Float,
    /// `double`.
    Double,
    /// Reference/array; `component` = tên class hoặc descriptor mảng con.
    Reference,
}

/// Object mảng.
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    /// Loại phần tử.
    pub kind: ArrayKind,
    /// Tên class component nếu `Reference` (vd `java/lang/Object`, `I`, `[I`).
    pub component: Option<String>,
    /// Phần tử; default theo kind khi cấp phát.
    pub elements: Vec<Value>,
}

/// Một ô heap.
#[derive(Clone, Debug, PartialEq)]
pub enum HeapEntry {
    /// Object instance.
    Object(Object),
    /// Mảng.
    Array(Array),
    /// `java/lang/String` constant (không có classlib đầy đủ; field không dùng).
    String(String),
}

/// Heap arena đơn giản.
#[derive(Clone, Debug, Default)]
pub struct Heap {
    entries: Vec<HeapEntry>,
}

impl Heap {
    /// Heap rỗng.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Số ô đã cấp phát.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Rỗng?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Lấy ô.
    #[must_use]
    pub fn get(&self, r: ObjRef) -> Option<&HeapEntry> {
        self.entries.get(r.0)
    }

    /// Lấy ô mutable.
    pub fn get_mut(&mut self, r: ObjRef) -> Option<&mut HeapEntry> {
        self.entries.get_mut(r.0)
    }

    /// Tất cả ô (để test/inspect).
    #[must_use]
    pub fn entries(&self) -> &[HeapEntry] {
        &self.entries
    }

    /// Cấp phát object.
    pub fn alloc_object(&mut self, class_name: String, fields: BTreeMap<String, Value>) -> ObjRef {
        let r = ObjRef(self.entries.len());
        self.entries
            .push(HeapEntry::Object(Object { class_name, fields }));
        r
    }

    /// Cấp phát mảng.
    pub fn alloc_array(
        &mut self,
        kind: ArrayKind,
        component: Option<String>,
        elements: Vec<Value>,
    ) -> ObjRef {
        let r = ObjRef(self.entries.len());
        self.entries.push(HeapEntry::Array(Array {
            kind,
            component,
            elements,
        }));
        r
    }

    /// Cấp phát string constant.
    pub fn alloc_string(&mut self, s: String) -> ObjRef {
        let r = ObjRef(self.entries.len());
        self.entries.push(HeapEntry::String(s));
        r
    }

    /// Tên class runtime của reference; `None` nếu null; string → `java/lang/String`.
    #[must_use]
    pub fn class_name_of(&self, r: ObjRef) -> Option<String> {
        match self.entries.get(r.0)? {
            HeapEntry::Object(o) => Some(o.class_name.clone()),
            HeapEntry::Array(_) => None, // array type xử lý riêng ở instanceof
            HeapEntry::String(_) => Some("java/lang/String".to_owned()),
        }
    }
}

/// Giá trị default của field/array element theo loại (JVMS §2.3).
#[must_use]
pub fn default_value(kind: &ArrayKind) -> Value {
    match kind {
        ArrayKind::Boolean
        | ArrayKind::Byte
        | ArrayKind::Char
        | ArrayKind::Short
        | ArrayKind::Int => Value::Int(0),
        ArrayKind::Long => Value::Long(0),
        ArrayKind::Float => Value::Float(0.0),
        ArrayKind::Double => Value::Double(0.0),
        ArrayKind::Reference => Value::Null,
    }
}
