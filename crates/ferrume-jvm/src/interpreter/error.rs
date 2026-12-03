//! Lỗi interpreter. **Không panic**; không sập tiến trình. Không exception
//! table / unwinding (issue #6); không native method registry (issue #6).

use std::fmt;

use crate::classfile::ClassFileError;
use crate::classloader::LoaderError;

/// Lỗi khi chạy bytecode.
#[derive(Debug)]
pub enum InterpError {
    /// Opcode ngoài tập CLDC hỗ trợ (không phải verifier). Vd `athrow`/`jsr`
    /// (exception issue #6), `invokedynamic`.
    UnsupportedOpcode {
        /// Mã opcode.
        opcode: u8,
        /// Địa chỉ byte trong `code`.
        pc: usize,
    },
    /// Opcode native method không có Code / abstract → không chạy (native
    /// registry issue #6).
    NoCode {
        /// Class.
        class: String,
        /// Method.
        name: String,
        /// Descriptor.
        descriptor: String,
    },
    /// Bytecode hỏng (operand thiếu/tràn, branch ngoài, local ngoài, ...).
    Malformed {
        /// Mô tả.
        message: String,
    },
    /// Operand stack thiếu phần tử.
    StackUnderflow {
        /// Địa chỉ byte.
        pc: usize,
    },
    /// Operand stack tràn `max_stack`. Không verifier → vẫn kiểm tra runtime.
    StackOverflow {
        /// Địa chỉ byte.
        pc: usize,
    },
    /// Lỗi constant pool khi resolve.
    ConstantPool(ClassFileError),
    /// Không tìm thấy class.
    ClassNotFound {
        /// Tên class internal.
        name: String,
    },
    /// Không tìm thấy method.
    MethodNotFound {
        /// Class.
        class: String,
        /// Method.
        name: String,
        /// Descriptor.
        descriptor: String,
    },
    /// Không tìm thấy field.
    FieldNotFound {
        /// Class.
        class: String,
        /// Field.
        name: String,
    },
    /// Sai kiểu runtime.
    TypeMismatch {
        /// Mô tả.
        message: String,
    },
    /// Null reference khi cần object.
    NullReference {
        /// Địa chỉ byte.
        pc: usize,
    },
    /// Lỗi số học (vd chia 0).
    Arithmetic {
        /// Mô tả.
        message: String,
    },
    /// Chỉ số mảng ngoài khoảng.
    ArrayIndexOutOfBounds {
        /// index.
        index: i32,
        /// length.
        length: usize,
    },
    /// Cấp phát mảng kích thước âm.
    NegativeArraySize {
        /// size.
        size: i32,
    },
    /// Ghi phần tử sai kiểu vào mảng.
    ArrayStore {
        /// Mô tả.
        message: String,
    },
    /// `checkcast` thất bại.
    ClassCast {
        /// Mô tả.
        message: String,
    },
    /// Lỗi từ class loader (issue #4).
    Loader(LoaderError),
    /// Monitor lỗi (vd `monitorexit` không khớp `monitorenter`, null).
    Monitor {
        /// Mô tả.
        message: String,
    },
}

impl fmt::Display for InterpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InterpError::UnsupportedOpcode { opcode, pc } => {
                write!(f, "unsupported opcode 0x{opcode:02x} at pc {pc}")
            }
            InterpError::NoCode {
                class,
                name,
                descriptor,
            } => write!(f, "no code (native/abstract): {class}.{name}{descriptor}"),
            InterpError::Malformed { message } => write!(f, "malformed bytecode: {message}"),
            InterpError::StackUnderflow { pc } => write!(f, "operand stack underflow at pc {pc}"),
            InterpError::StackOverflow { pc } => write!(f, "operand stack overflow at pc {pc}"),
            InterpError::ConstantPool(e) => write!(f, "constant pool error: {e}"),
            InterpError::ClassNotFound { name } => write!(f, "class not found: {name}"),
            InterpError::MethodNotFound {
                class,
                name,
                descriptor,
            } => write!(f, "method not found: {class}.{name}{descriptor}"),
            InterpError::FieldNotFound { class, name } => {
                write!(f, "field not found: {class}.{name}")
            }
            InterpError::TypeMismatch { message } => write!(f, "type mismatch: {message}"),
            InterpError::NullReference { pc } => write!(f, "null reference at pc {pc}"),
            InterpError::Arithmetic { message } => write!(f, "arithmetic error: {message}"),
            InterpError::ArrayIndexOutOfBounds { index, length } => {
                write!(f, "array index {index} out of bounds for length {length}")
            }
            InterpError::NegativeArraySize { size } => write!(f, "negative array size {size}"),
            InterpError::ArrayStore { message } => write!(f, "array store error: {message}"),
            InterpError::ClassCast { message } => write!(f, "class cast error: {message}"),
            InterpError::Loader(e) => write!(f, "class loader error: {e}"),
            InterpError::Monitor { message } => write!(f, "monitor error: {message}"),
        }
    }
}

impl std::error::Error for InterpError {}

impl From<ClassFileError> for InterpError {
    fn from(e: ClassFileError) -> Self {
        InterpError::ConstantPool(e)
    }
}

impl From<LoaderError> for InterpError {
    fn from(e: LoaderError) -> Self {
        InterpError::Loader(e)
    }
}
