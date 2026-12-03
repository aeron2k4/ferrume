//! Access flags cho class/field/method (JVMS §4.1/§4.5/§4.6).
//!
//! Giữ nguyên raw bits; bit không biết vẫn được giữ; không panic.

/// Access flags của class (`ACC_*`, JVMS §4.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClassAccessFlags(pub u16);

impl ClassAccessFlags {
    /// `ACC_PUBLIC`
    pub const PUBLIC: u16 = 0x0001;
    /// `ACC_FINAL`
    pub const FINAL: u16 = 0x0010;
    /// `ACC_SUPER`
    pub const SUPER: u16 = 0x0020;
    /// `ACC_INTERFACE`
    pub const INTERFACE: u16 = 0x0200;
    /// `ACC_ABSTRACT`
    pub const ABSTRACT: u16 = 0x0400;
    /// `ACC_SYNTHETIC`
    pub const SYNTHETIC: u16 = 0x1000;
    /// `ACC_ANNOTATION`
    pub const ANNOTATION: u16 = 0x2000;
    /// `ACC_ENUM`
    pub const ENUM: u16 = 0x4000;
    /// `ACC_MODULE`
    pub const MODULE: u16 = 0x8000;

    /// Raw bits.
    #[must_use]
    pub fn bits(self) -> u16 {
        self.0
    }
    /// `ACC_PUBLIC`
    #[must_use]
    pub fn is_public(self) -> bool {
        self.0 & Self::PUBLIC != 0
    }
    /// `ACC_FINAL`
    #[must_use]
    pub fn is_final(self) -> bool {
        self.0 & Self::FINAL != 0
    }
    /// `ACC_SUPER`
    #[must_use]
    pub fn is_super(self) -> bool {
        self.0 & Self::SUPER != 0
    }
    /// `ACC_INTERFACE`
    #[must_use]
    pub fn is_interface(self) -> bool {
        self.0 & Self::INTERFACE != 0
    }
    /// `ACC_ABSTRACT`
    #[must_use]
    pub fn is_abstract(self) -> bool {
        self.0 & Self::ABSTRACT != 0
    }
    /// `ACC_SYNTHETIC`
    #[must_use]
    pub fn is_synthetic(self) -> bool {
        self.0 & Self::SYNTHETIC != 0
    }
    /// `ACC_ANNOTATION`
    #[must_use]
    pub fn is_annotation(self) -> bool {
        self.0 & Self::ANNOTATION != 0
    }
    /// `ACC_ENUM`
    #[must_use]
    pub fn is_enum(self) -> bool {
        self.0 & Self::ENUM != 0
    }
    /// `ACC_MODULE`
    #[must_use]
    pub fn is_module(self) -> bool {
        self.0 & Self::MODULE != 0
    }
}

/// Access flags của field (JVMS §4.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FieldAccessFlags(pub u16);

impl FieldAccessFlags {
    /// `ACC_PUBLIC`
    pub const PUBLIC: u16 = 0x0001;
    /// `ACC_PRIVATE`
    pub const PRIVATE: u16 = 0x0002;
    /// `ACC_PROTECTED`
    pub const PROTECTED: u16 = 0x0004;
    /// `ACC_STATIC`
    pub const STATIC: u16 = 0x0008;
    /// `ACC_FINAL`
    pub const FINAL: u16 = 0x0010;
    /// `ACC_VOLATILE`
    pub const VOLATILE: u16 = 0x0040;
    /// `ACC_TRANSIENT`
    pub const TRANSIENT: u16 = 0x0080;
    /// `ACC_SYNTHETIC`
    pub const SYNTHETIC: u16 = 0x1000;
    /// `ACC_ENUM`
    pub const ENUM: u16 = 0x4000;

    /// Raw bits.
    #[must_use]
    pub fn bits(self) -> u16 {
        self.0
    }
    /// `ACC_PUBLIC`
    #[must_use]
    pub fn is_public(self) -> bool {
        self.0 & Self::PUBLIC != 0
    }
    /// `ACC_PRIVATE`
    #[must_use]
    pub fn is_private(self) -> bool {
        self.0 & Self::PRIVATE != 0
    }
    /// `ACC_PROTECTED`
    #[must_use]
    pub fn is_protected(self) -> bool {
        self.0 & Self::PROTECTED != 0
    }
    /// `ACC_STATIC`
    #[must_use]
    pub fn is_static(self) -> bool {
        self.0 & Self::STATIC != 0
    }
    /// `ACC_FINAL`
    #[must_use]
    pub fn is_final(self) -> bool {
        self.0 & Self::FINAL != 0
    }
    /// `ACC_VOLATILE`
    #[must_use]
    pub fn is_volatile(self) -> bool {
        self.0 & Self::VOLATILE != 0
    }
    /// `ACC_TRANSIENT`
    #[must_use]
    pub fn is_transient(self) -> bool {
        self.0 & Self::TRANSIENT != 0
    }
    /// `ACC_SYNTHETIC`
    #[must_use]
    pub fn is_synthetic(self) -> bool {
        self.0 & Self::SYNTHETIC != 0
    }
    /// `ACC_ENUM`
    #[must_use]
    pub fn is_enum(self) -> bool {
        self.0 & Self::ENUM != 0
    }
}

/// Access flags của method (JVMS §4.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MethodAccessFlags(pub u16);

impl MethodAccessFlags {
    /// `ACC_PUBLIC`
    pub const PUBLIC: u16 = 0x0001;
    /// `ACC_PRIVATE`
    pub const PRIVATE: u16 = 0x0002;
    /// `ACC_PROTECTED`
    pub const PROTECTED: u16 = 0x0004;
    /// `ACC_STATIC`
    pub const STATIC: u16 = 0x0008;
    /// `ACC_FINAL`
    pub const FINAL: u16 = 0x0010;
    /// `ACC_SYNCHRONIZED`
    pub const SYNCHRONIZED: u16 = 0x0020;
    /// `ACC_BRIDGE`
    pub const BRIDGE: u16 = 0x0040;
    /// `ACC_VARARGS`
    pub const VARARGS: u16 = 0x0080;
    /// `ACC_NATIVE`
    pub const NATIVE: u16 = 0x0100;
    /// `ACC_ABSTRACT`
    pub const ABSTRACT: u16 = 0x0400;
    /// `ACC_STRICT`
    pub const STRICT: u16 = 0x0800;
    /// `ACC_SYNTHETIC`
    pub const SYNTHETIC: u16 = 0x1000;

    /// Raw bits.
    #[must_use]
    pub fn bits(self) -> u16 {
        self.0
    }
    /// `ACC_PUBLIC`
    #[must_use]
    pub fn is_public(self) -> bool {
        self.0 & Self::PUBLIC != 0
    }
    /// `ACC_PRIVATE`
    #[must_use]
    pub fn is_private(self) -> bool {
        self.0 & Self::PRIVATE != 0
    }
    /// `ACC_PROTECTED`
    #[must_use]
    pub fn is_protected(self) -> bool {
        self.0 & Self::PROTECTED != 0
    }
    /// `ACC_STATIC`
    #[must_use]
    pub fn is_static(self) -> bool {
        self.0 & Self::STATIC != 0
    }
    /// `ACC_FINAL`
    #[must_use]
    pub fn is_final(self) -> bool {
        self.0 & Self::FINAL != 0
    }
    /// `ACC_SYNCHRONIZED`
    #[must_use]
    pub fn is_synchronized(self) -> bool {
        self.0 & Self::SYNCHRONIZED != 0
    }
    /// `ACC_BRIDGE`
    #[must_use]
    pub fn is_bridge(self) -> bool {
        self.0 & Self::BRIDGE != 0
    }
    /// `ACC_VARARGS`
    #[must_use]
    pub fn is_varargs(self) -> bool {
        self.0 & Self::VARARGS != 0
    }
    /// `ACC_NATIVE`
    #[must_use]
    pub fn is_native(self) -> bool {
        self.0 & Self::NATIVE != 0
    }
    /// `ACC_ABSTRACT`
    #[must_use]
    pub fn is_abstract(self) -> bool {
        self.0 & Self::ABSTRACT != 0
    }
    /// `ACC_STRICT`
    #[must_use]
    pub fn is_strict(self) -> bool {
        self.0 & Self::STRICT != 0
    }
    /// `ACC_SYNTHETIC`
    #[must_use]
    pub fn is_synthetic(self) -> bool {
        self.0 & Self::SYNTHETIC != 0
    }
}
