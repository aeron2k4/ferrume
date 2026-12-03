//! Lỗi có kiểu cho parser class file.
//!
//! Mọi lỗi đọc/parse trả về [`ClassFileError`]; parser không panic kể cả với
//! input hỏng, cắt ngắn hoặc sai magic. Không bao giờ `unwrap`/`expect`/`panic!`.

use std::fmt;

/// Lỗi khi đọc hoặc phân tích một class file.
///
/// Enum có kiểu riêng cho từng loại lỗi; không panic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassFileError {
    /// Hết byte giữa chừng (file cắt ngắn / hỏng). `context` nói đang đọc gì.
    UnexpectedEof {
        /// Vị trí byte đang cần đọc.
        offset: usize,
        /// Số byte cần đọc tiếp.
        needed: usize,
        /// Số byte còn lại trong buffer.
        available: usize,
        /// Đang đọc thành phần nào.
        context: &'static str,
    },
    /// Magic number sai (không phải `0xCAFEBABE`).
    InvalidMagic {
        /// 4 byte đầu đọc được.
        found: u32,
    },
    /// Tag constant pool không hợp lệ.
    InvalidConstantPoolTag {
        /// Tag đọc được.
        tag: u8,
        /// Vị trí constant pool (1-based) đang đọc.
        index: usize,
    },
    /// Index constant pool vượt biên.
    ConstantPoolIndexOutOfBounds {
        /// Index yêu cầu (đã đọc từ file hoặc truyền vào khi resolve).
        index: u16,
        /// Độ dài constant pool (số slot, kể cả slot rỗng).
        len: usize,
    },
    /// Index trỏ vào slot rỗng (index 0, hoặc nửa sau của `long`/`double`).
    ConstantPoolEntryEmpty {
        /// Index trỏ vào slot rỗng.
        index: u16,
    },
    /// Entry constant pool sai kiểu khi resolve/lazy resolution.
    ConstantPoolWrongKind {
        /// Index entry.
        index: u16,
        /// Kiểu mong đợi.
        expected: &'static str,
        /// Kiểu thực tế.
        found: &'static str,
    },
    /// Tham chiếu constant pool không hợp lệ (trỏ sai kiểu/sai chỗ).
    InvalidConstantPoolReference {
        /// Index chứa tham chiếu.
        index: u16,
        /// Mô tả ngắn lỗi.
        detail: &'static str,
    },
    /// `CONSTANT_MethodHandle` `reference_kind` không hợp lệ (ngoài 1..=9).
    InvalidReferenceKind {
        /// `reference_kind` đọc được.
        kind: u8,
    },
    /// Chuỗi modified UTF-8 (JVMS §4.4.7) hỏng.
    InvalidModifiedUtf8 {
        /// Vị trí byte trong chuỗi.
        offset: usize,
        /// Lý do.
        reason: &'static str,
    },
    /// `attribute_length` vượt số byte còn lại / không khớp nội dung.
    InvalidAttributeLength {
        /// Tên attribute.
        attribute: String,
        /// Độ dài khai báo trong file.
        declared: u32,
        /// Số byte thực sự còn lại.
        available: usize,
    },
    /// Attribute đã biết nhưng nội dung bên trong hỏng.
    InvalidAttribute {
        /// Tên attribute.
        attribute: String,
        /// Lý do.
        reason: &'static str,
    },
    /// Tag `verification_type_info` không hợp lệ trong StackMap/StackMapTable.
    InvalidVerificationTypeTag {
        /// Tag đọc được.
        tag: u8,
    },
    /// `frame_type` của `stack_map_frame` (StackMapTable) không hợp lệ.
    InvalidStackMapFrameType {
        /// `frame_type` đọc được.
        frame_type: u8,
    },
    /// Cấu trúc class file không hợp lệ (không rơi vào các loại trên).
    InvalidStructure {
        /// Đang đọc thành phần nào.
        context: &'static str,
        /// Lý do.
        reason: &'static str,
    },
    /// Còn byte thừa ở cuối (file không kết thúc đúng chỗ).
    TrailingBytes {
        /// Đang đọc thành phần nào.
        context: &'static str,
        /// Số byte thừa.
        remaining: usize,
    },
}

impl fmt::Display for ClassFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClassFileError::UnexpectedEof {
                offset,
                needed,
                available,
                context,
            } => write!(
                f,
                "unexpected end of file while reading {context} at offset {offset}: \
                 need {needed} byte(s), {available} available"
            ),
            ClassFileError::InvalidMagic { found } => {
                write!(
                    f,
                    "invalid class file magic: 0x{found:08X} (expected 0xCAFEBABE)"
                )
            }
            ClassFileError::InvalidConstantPoolTag { tag, index } => {
                write!(f, "invalid constant pool tag {tag} at index {index}")
            }
            ClassFileError::ConstantPoolIndexOutOfBounds { index, len } => {
                write!(
                    f,
                    "constant pool index {index} out of bounds (pool length {len})"
                )
            }
            ClassFileError::ConstantPoolEntryEmpty { index } => {
                write!(f, "constant pool index {index} refers to an empty slot")
            }
            ClassFileError::ConstantPoolWrongKind {
                index,
                expected,
                found,
            } => write!(
                f,
                "constant pool index {index}: expected {expected}, found {found}"
            ),
            ClassFileError::InvalidConstantPoolReference { index, detail } => {
                write!(
                    f,
                    "invalid constant pool reference at index {index}: {detail}"
                )
            }
            ClassFileError::InvalidReferenceKind { kind } => {
                write!(
                    f,
                    "invalid MethodHandle reference_kind {kind} (expected 1..=9)"
                )
            }
            ClassFileError::InvalidModifiedUtf8 { offset, reason } => {
                write!(f, "invalid modified UTF-8 at offset {offset}: {reason}")
            }
            ClassFileError::InvalidAttributeLength {
                attribute,
                declared,
                available,
            } => write!(
                f,
                "attribute {attribute}: declared length {declared} exceeds {available} available byte(s)"
            ),
            ClassFileError::InvalidAttribute { attribute, reason } => {
                write!(f, "attribute {attribute}: {reason}")
            }
            ClassFileError::InvalidVerificationTypeTag { tag } => {
                write!(f, "invalid verification_type tag {tag}")
            }
            ClassFileError::InvalidStackMapFrameType { frame_type } => {
                write!(f, "invalid stack_map_frame frame_type {frame_type}")
            }
            ClassFileError::InvalidStructure { context, reason } => {
                write!(f, "invalid class file structure in {context}: {reason}")
            }
            ClassFileError::TrailingBytes { context, remaining } => {
                write!(f, "{remaining} trailing byte(s) after {context}")
            }
        }
    }
}

impl std::error::Error for ClassFileError {}
