//! Stack frame (JVMS §2.6). Lưu trong **frame arena** ([`crate::interpreter::Vm`]
//! `frames: Vec<Frame>`); method call đẩy frame, return bỏ frame. Không đệ quy
//! Rust cho dispatch.
//!
//! **Local variable physical 2-slot**: `long`/`double` chiếm slot `n`,`n+1`;
//! upper slot = `None`. Operand stack 1 entry/value (xem [`super::value`]).

use super::value::Value;

/// Khóa monitor (monitor cơ bản; không threading issue #9).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MonitorKey {
    /// Object reference id.
    Object(usize),
    /// Class monitor (synchronized static / class).
    Class(String),
}

/// Một frame.
#[derive(Clone, Debug)]
pub struct Frame {
    /// Class nơi method được định nghĩa (cho CP + resolve).
    pub class_name: String,
    /// Tên method.
    pub method_name: String,
    /// Descriptor method.
    pub descriptor: String,
    /// Bytecode raw.
    pub code: Vec<u8>,
    /// Local variable (physical 2-slot; `None` = rỗng / upper-half).
    pub locals: Vec<Option<Value>>,
    /// Operand stack (1 entry/value).
    pub operand_stack: Vec<Value>,
    /// Program counter (byte offset trong `code`).
    pub pc: usize,
    /// `max_stack` từ Code (kiểm tra runtime; không verifier). `0` = không giới hạn.
    pub max_stack: usize,
    /// Monitor đang giữ (synchronized method / `monitorenter` khớp frame).
    pub monitor: Option<MonitorKey>,
}

impl Frame {
    /// Tạo frame mới.
    #[must_use]
    pub fn new(
        class_name: String,
        method_name: String,
        descriptor: String,
        code: Vec<u8>,
        locals: Vec<Option<Value>>,
        max_stack: usize,
    ) -> Self {
        Self {
            class_name,
            method_name,
            descriptor,
            code,
            locals,
            operand_stack: Vec::new(),
            pc: 0,
            max_stack,
            monitor: None,
        }
    }
}
