//! Giá trị runtime trên operand stack / local variable / field (JVMS §2.4).
//!
//! **Mô hình 1 slot/value trên operand stack**: `long`/`double` chiếm 1 phần
//! tử (khác JVMS 2 slot vật lý); không verifier. **Local variable physical
//! 2-slot** để tương thích bytecode `javac` (`lstore n` chiếm `n`,`n+1`).
//!
//! Reference trỏ vào [`crate::interpreter::heap::Heap`] bằng index. `Null`
//! riêng. Không có `Class` object / `String` object đầy đủ (classlib issue #7);
//! `ldc CONSTANT_String` sinh object `java/lang/String` rỗng-field trong heap.

use std::fmt;

/// Tham chiếu object trong heap (index). `Copy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjRef(pub usize);

impl fmt::Display for ObjRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Giá trị runtime.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `int`/`boolean`/`byte`/`short`/`char`.
    Int(i32),
    /// `long`.
    Long(i64),
    /// `float`.
    Float(f32),
    /// `double`.
    Double(f64),
    /// `null`.
    Null,
    /// Reference object/array/string trong heap.
    Reference(ObjRef),
}

impl Value {
    /// Category JVMS: `true` = category-2 (`long`/`double`).
    #[must_use]
    pub fn is_category_two(&self) -> bool {
        matches!(self, Value::Long(_) | Value::Double(_))
    }

    /// Lấy `int` (không coerce tự động; verifier tách riêng). Lỗi nếu sai kiểu.
    pub fn as_int(&self) -> Result<i32, &'static str> {
        match self {
            Value::Int(v) => Ok(*v),
            _ => Err("expected int"),
        }
    }

    /// Lấy `long`.
    pub fn as_long(&self) -> Result<i64, &'static str> {
        match self {
            Value::Long(v) => Ok(*v),
            _ => Err("expected long"),
        }
    }

    /// Lấy `float`.
    pub fn as_float(&self) -> Result<f32, &'static str> {
        match self {
            Value::Float(v) => Ok(*v),
            _ => Err("expected float"),
        }
    }

    /// Lấy `double`.
    pub fn as_double(&self) -> Result<f64, &'static str> {
        match self {
            Value::Double(v) => Ok(*v),
            _ => Err("expected double"),
        }
    }

    /// Lấy reference; `Null` → `Ok(None)`. Lỗi nếu không phải reference.
    pub fn as_reference(&self) -> Result<Option<ObjRef>, &'static str> {
        match self {
            Value::Reference(r) => Ok(Some(*r)),
            Value::Null => Ok(None),
            _ => Err("expected reference"),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(v) => write!(f, "int {v}"),
            Value::Long(v) => write!(f, "long {v}"),
            Value::Float(v) => write!(f, "float {v}"),
            Value::Double(v) => write!(f, "double {v}"),
            Value::Null => write!(f, "null"),
            Value::Reference(r) => write!(f, "ref {r}"),
        }
    }
}
