//! Interning chuỗi/tên.
//!
//! [`Symbol`] là một chuỗi đã intern: mọi chuỗi có cùng nội dung chỉ giữ một
//! bản `Arc<str>` duy nhất; clone `Symbol` rẻ. [`Interner`] giữ bảng intern.
//!
//! Tên class, tên field/method, descriptor, chuỗi `CONSTANT_Utf8`... đều đi qua
//! interner. Tên trong constant pool **không** sao chép rời rạc; pool giữ
//! `Symbol`, và **lazy resolution** trả về `Symbol` (clone `Arc`, không resolve
//! lại khi không cần).

use std::collections::HashSet;
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

/// Chuỗi đã intern (so sánh theo nội dung; clone rẻ).
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(Arc<str>);

impl Symbol {
    /// Nội dung chuỗi.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Chỉ để test: hai `Symbol` trỏ cùng một `Arc` (đã intern cùng nơi)?
    #[must_use]
    pub fn ptr_eq(a: &Symbol, b: &Symbol) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
}

impl Deref for Symbol {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for Symbol {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Symbol({:?})", &*self.0)
    }
}

/// Bảng interning chuỗi.
#[derive(Debug, Default)]
pub struct Interner {
    set: HashSet<Arc<str>>,
}

impl Interner {
    /// Tạo interner rỗng.
    #[must_use]
    pub fn new() -> Self {
        Interner {
            set: HashSet::new(),
        }
    }

    /// Số chuỗi đã intern.
    #[must_use]
    pub fn len(&self) -> usize {
        self.set.len()
    }

    /// Chưa intern chuỗi nào?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    /// Intern `s`: trả `Symbol`; cùng nội dung → cùng `Arc`.
    pub fn intern(&mut self, s: &str) -> Symbol {
        if let Some(existing) = self.set.get(s) {
            return Symbol(existing.clone());
        }
        let arc: Arc<str> = Arc::from(s);
        self.set.insert(arc.clone());
        Symbol(arc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interns_same_content_to_same_arc() {
        let mut interner = Interner::new();
        let a = interner.intern("java/lang/Object");
        let b = interner.intern("java/lang/Object");
        assert!(Symbol::ptr_eq(&a, &b));
        assert_eq!(a.as_str(), "java/lang/Object");
        assert_eq!(interner.len(), 1);
    }

    #[test]
    fn distinct_content_distinct() {
        let mut interner = Interner::new();
        let a = interner.intern("a");
        let b = interner.intern("b");
        assert_ne!(a, b);
        assert_eq!(interner.len(), 2);
    }
}
