//! Reader bounds-checked: mọi lần đọc kiểm tra biên, không panic.

use crate::classfile::error::ClassFileError;

/// Cursor đọc tuần tự trên `&[u8]`; mọi phép đọc kiểm tra biên.
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Tạo reader trên buffer.
    #[must_use]
    pub fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }

    /// Số byte còn lại.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    /// Vị trí hiện tại.
    #[must_use]
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Kiểm tra còn đủ `n` byte (không tiến con trỏ). Lỗi có kiểu, không panic.
    pub fn need(&self, n: usize, context: &'static str) -> Result<(), ClassFileError> {
        match self.pos.checked_add(n) {
            Some(end) if end <= self.buf.len() => Ok(()),
            _ => Err(ClassFileError::UnexpectedEof {
                offset: self.pos,
                needed: n,
                available: self.remaining(),
                context,
            }),
        }
    }

    /// Đọc 1 byte `u8`.
    pub fn u8(&mut self, context: &'static str) -> Result<u8, ClassFileError> {
        self.need(1, context)?;
        let v = self.buf[self.pos];
        self.pos += 1;
        Ok(v)
    }

    /// Đọc `u16` big-endian.
    pub fn u16(&mut self, context: &'static str) -> Result<u16, ClassFileError> {
        self.need(2, context)?;
        let v = u16::from_be_bytes([self.buf[self.pos], self.buf[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    /// Đọc `u32` big-endian.
    pub fn u32(&mut self, context: &'static str) -> Result<u32, ClassFileError> {
        self.need(4, context)?;
        let v = u32::from_be_bytes([
            self.buf[self.pos],
            self.buf[self.pos + 1],
            self.buf[self.pos + 2],
            self.buf[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    /// Lấy slice `n` byte (bounds-checked); không tiến con trỏ thủ công ngoài hàm.
    pub fn take(&mut self, n: usize, context: &'static str) -> Result<&'a [u8], ClassFileError> {
        self.need(n, context)?;
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    /// Độ dài `u32` an toàn → `usize`, rồi `take`. Không cấp phát theo số đọc từ file
    /// khi chưa chắc byte tương ứng tồn tại.
    pub fn take_len_u32(
        &mut self,
        len: u32,
        context: &'static str,
    ) -> Result<&'a [u8], ClassFileError> {
        let n = usize::try_from(len).map_err(|_| ClassFileError::InvalidStructure {
            context,
            reason: "length does not fit in usize",
        })?;
        self.take(n, context)
    }
}
