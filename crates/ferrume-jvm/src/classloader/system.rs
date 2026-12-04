//! Tầng 1: class hệ thống từ classlib **đóng gói** (bundled).
//!
//! Classlib đóng gói ở mức tối thiểu issue #4: chỉ các class hệ thống cần để
//! loader hoạt động + nạp được class hệ thống. Viết classlib CLDC 1.1/MIDP 2.0
//! đầy đủ là việc riêng (xem docs/DECISIONS.md mục 2); issue #4 KHÔNG tự quyết
//! ngoài phạm vi.
//!
//! Nguyên tắc tầng: **system trước app** (parent-first). Class app trùng tên
//! class hệ thống KHÔNG được che class hệ thống. Xem [`super::ClassLoader`].

use std::collections::BTreeMap;

use super::classgen::{ACC_PUBLIC, ACC_SUPER, MinimalClass, emit_minimal_class};

/// Tên class gốc `java.lang.Object`.
pub const JAVA_LANG_OBJECT: &str = "java/lang/Object";

/// Classlib hệ thống đóng gói: bảng tên class hệ thống → bytes class file.
#[derive(Clone, Debug, Default)]
pub struct SystemClassLib {
    classes: BTreeMap<String, Vec<u8>>,
}

impl SystemClassLib {
    /// Classlib đóng gói mặc định.
    ///
    /// Tích hợp classlib sạch-room CLDC 1.1/MIDP 2.0 (issue #7): mọi class
    /// trong [`crate::classlib::class_names`] được sinh bằng
    /// [`crate::classlib::system_class`]. `java/lang/Object` issue #4 vẫn
    /// được seed trước rồi ghi đè bởi classlib #7 (`Object.<init>` thật).
    #[must_use]
    pub fn bundled() -> Self {
        let mut lib = Self::default();
        lib.insert(JAVA_LANG_OBJECT, emit_object_class());
        for name in crate::classlib::class_names() {
            if let Some(bytes) = crate::classlib::system_class(name) {
                lib.insert(name, bytes);
            }
        }
        lib
    }

    /// Classlib rỗng (không có class hệ thống nào).
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Thêm/ghi đè một class hệ thống (bytes class file hợp lệ).
    pub fn insert(&mut self, name: &str, class_file_bytes: Vec<u8>) {
        self.classes.insert(name.to_owned(), class_file_bytes);
    }

    /// Lấy bytes class file của class hệ thống theo tên internal `a/b/C`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.classes.get(name).map(Vec::as_slice)
    }

    /// Class hệ thống có tồn tại không.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.classes.contains_key(name)
    }

    /// Tên các class hệ thống (dạng internal).
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.classes.keys().map(String::as_str)
    }
}

/// `java.lang.Object` tối thiểu: public + `ACC_SUPER`, không super, không
/// field/method/`<clinit>`. Sinh bằng [`emit_minimal_class`], parse bằng
/// parser class file issue #3. Không copy code Java.
fn emit_object_class() -> Vec<u8> {
    emit_minimal_class(&MinimalClass {
        name: JAVA_LANG_OBJECT.to_owned(),
        super_name: None,
        clinit_code: None,
        access_flags: ACC_PUBLIC | ACC_SUPER,
    })
}
