//! Parse field/method descriptor (JVMS §4.3). Không verifier; trả lỗi typed.

use super::error::InterpError;
use super::heap::ArrayKind;

/// Loại field/param.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    /// `B`.
    Byte,
    /// `C`.
    Char,
    /// `D`.
    Double,
    /// `F`.
    Float,
    /// `I`.
    Int,
    /// `J`.
    Long,
    /// `S`.
    Short,
    /// `Z`.
    Boolean,
    /// `Lname;`.
    Reference(String),
    /// `[...`.
    Array(Box<Type>),
}

impl Type {
    /// Giá trị default (JVMS §2.3) cho field/array.
    #[must_use]
    pub fn default_value(&self) -> super::value::Value {
        use super::value::Value;
        match self {
            Type::Double => Value::Double(0.0),
            Type::Float => Value::Float(0.0),
            Type::Long => Value::Long(0),
            Type::Reference(_) | Type::Array(_) => Value::Null,
            _ => Value::Int(0),
        }
    }

    /// Map sang [`ArrayKind`] cho `newarray`/array field.
    #[must_use]
    pub fn array_kind(&self) -> ArrayKind {
        match self {
            Type::Boolean => ArrayKind::Boolean,
            Type::Byte => ArrayKind::Byte,
            Type::Char => ArrayKind::Char,
            Type::Short => ArrayKind::Short,
            Type::Int => ArrayKind::Int,
            Type::Long => ArrayKind::Long,
            Type::Float => ArrayKind::Float,
            Type::Double => ArrayKind::Double,
            Type::Reference(_) | Type::Array(_) => ArrayKind::Reference,
        }
    }

    /// `true` nếu reference/array (không phải primitive).
    #[must_use]
    pub fn is_reference(&self) -> bool {
        matches!(self, Type::Reference(_) | Type::Array(_))
    }
}

/// Return type method.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReturnType {
    /// `V`.
    Void,
    /// Loại trả về.
    Type(Type),
}

/// Method descriptor đã parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodDescriptor {
    /// Param.
    pub params: Vec<Type>,
    /// Return.
    pub returns: ReturnType,
}

/// Parse một field type tại `s[pos]`; trả `(type, next_pos)`.
fn parse_type(s: &[u8], pos: usize) -> Result<(Type, usize), InterpError> {
    let b = *s
        .get(pos)
        .ok_or_else(|| malformed("unexpected end in type"))?;
    match b {
        b'B' => Ok((Type::Byte, pos + 1)),
        b'C' => Ok((Type::Char, pos + 1)),
        b'D' => Ok((Type::Double, pos + 1)),
        b'F' => Ok((Type::Float, pos + 1)),
        b'I' => Ok((Type::Int, pos + 1)),
        b'J' => Ok((Type::Long, pos + 1)),
        b'S' => Ok((Type::Short, pos + 1)),
        b'Z' => Ok((Type::Boolean, pos + 1)),
        b'[' => {
            let (inner, next) = parse_type(s, pos + 1)?;
            Ok((Type::Array(Box::new(inner)), next))
        }
        b'L' => {
            let mut i = pos + 1;
            let start = i;
            while i < s.len() && s[i] != b';' {
                i += 1;
            }
            if i >= s.len() {
                return Err(malformed("unterminated object type"));
            }
            let name = std::str::from_utf8(&s[start..i])
                .map_err(|_| malformed("non-utf8 class name in descriptor"))?
                .to_owned();
            Ok((Type::Reference(name), i + 1))
        }
        other => Err(malformed(&format!("unknown type byte 0x{other:02x}"))),
    }
}

/// Parse field descriptor đầy đủ.
pub fn parse_field_type(s: &str) -> Result<Type, InterpError> {
    let (t, next) = parse_type(s.as_bytes(), 0)?;
    if next != s.len() {
        return Err(malformed("trailing bytes in field descriptor"));
    }
    Ok(t)
}

/// Parse method descriptor `(params)ret`.
pub fn parse_method_descriptor(s: &str) -> Result<MethodDescriptor, InterpError> {
    let bytes = s.as_bytes();
    if bytes.first() != Some(&b'(') {
        return Err(malformed("method descriptor must start with '('"));
    }
    let mut params = Vec::new();
    let mut i = 1;
    while i < bytes.len() && bytes[i] != b')' {
        let (t, next) = parse_type(bytes, i)?;
        params.push(t);
        i = next;
    }
    if i >= bytes.len() || bytes[i] != b')' {
        return Err(malformed("method descriptor missing ')'"));
    }
    i += 1;
    let returns = if i >= bytes.len() {
        return Err(malformed("method descriptor missing return type"));
    } else if bytes[i] == b'V' {
        if i + 1 != bytes.len() {
            return Err(malformed("trailing bytes after void return"));
        }
        ReturnType::Void
    } else {
        let (t, next) = parse_type(bytes, i)?;
        if next != bytes.len() {
            return Err(malformed("trailing bytes after return type"));
        }
        ReturnType::Type(t)
    };
    Ok(MethodDescriptor { params, returns })
}

/// Số param (không kể `this`).
pub fn param_count(s: &str) -> Result<usize, InterpError> {
    Ok(parse_method_descriptor(s)?.params.len())
}

fn malformed(message: &str) -> InterpError {
    InterpError::Malformed {
        message: message.to_owned(),
    }
}
