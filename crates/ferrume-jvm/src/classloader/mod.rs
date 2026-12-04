//! Class loader **2 tầng** + khởi tạo tĩnh (issue #4).
//!
//! # Tầng
//! - **Tầng 1 (system)**: nạp class hệ thống từ **classlib đóng gói**
//!   ([`SystemClassLib`]). Tối thiểu issue #4: `java/lang/Object`.
//! - **Tầng 2 (application)**: nạp class ứng dụng từ **JAR** ([`AppJar`]).
//!
//! **Parent-first**: tầng system được hỏi trước tầng application. **Class
//! ứng dụng trùng tên class hệ thống KHÔNG được che class hệ thống.**
//!
//! # Mỗi instance tách biệt
//! Mỗi [`ClassLoader`] có **bảng class riêng** + trạng thái khởi tạo riêng +
//! nhật ký `<clinit>` riêng. Không có state global; hai instance độc lập.
//!
//! # Khởi tạo tĩnh (`<clinit>`)
//! Mỗi class **chạy `<clinit>` đúng 1 lần trong một instance**, **theo thứ tự
//! phụ thuộc**: superclass (+ interface) khởi tạo trước class. Khi `load`
//! nhiều lần cùng class, lần sau không chạy lại `<clinit>`. Guard reentrant
//! (class đang khởi tạo thì trả về trạng thái hiện tại).
//!
//! `<clinit>` chạy **mức tối thiểu** ([`clinit`]); KHÔNG thực thi bytecode đầy
//! đủ (issue #5), KHÔNG kiểm tra bytecode, KHÔNG tối ưu tốc độ nạp. `<clinit>`
//! lỗi → class đánh dấu `Failed`, KHÔNG chạy lại.
//!
//! # Dùng
//! ```no_run
//! use ferrume_jvm::classloader::{ClassLoader, ClassLayer};
//! let mut loader = ClassLoader::with_bundled_system_lib();
//! loader.set_application_jar("app.jar").unwrap();
//! let obj = loader.load("java/lang/Object").unwrap();
//! assert_eq!(obj.layer(), ClassLayer::System);
//! let app = loader.load("com/example/Hello").unwrap();
//! assert_eq!(app.layer(), ClassLayer::Application);
//! ```

pub mod classgen;
pub mod clinit;
mod jar;
mod system;

use std::collections::BTreeMap;

use crate::classfile::{ClassFile, ClassFileError, Interner};

pub use clinit::{ClinitError, ClinitValue};
pub use jar::AppJar;
pub use system::{JAVA_LANG_OBJECT, SystemClassLib};

/// Tầng class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClassLayer {
    /// Tầng 1: class hệ thống từ classlib đóng gói.
    System,
    /// Tầng 2: class ứng dụng từ JAR.
    Application,
}

/// Lỗi class loader. Không panic.
#[derive(Debug)]
pub enum LoaderError {
    /// Không tìm thấy class ở tầng nào.
    ClassNotFound {
        /// Tên class dạng internal `a/b/C`.
        name: String,
    },
    /// Tên class không hợp lệ.
    InvalidClassName {
        /// Tên đầu vào.
        name: String,
    },
    /// Lỗi parse class file (issue #3).
    ClassFile {
        /// Tên class.
        name: String,
        /// Nguồn.
        source: String,
        /// Lỗi class file.
        error: ClassFileError,
    },
    /// Lỗi đọc JAR.
    Jar {
        /// Nguồn JAR.
        source: String,
        /// Mô tả.
        message: String,
    },
    /// Class đã khởi tạo tĩnh thất bại trước đó; KHÔNG chạy lại `<clinit>`.
    ClassInitFailed {
        /// Tên class.
        name: String,
    },
    /// `<clinit>` không chạy được ở mức tối thiểu.
    Clinit {
        /// Tên class.
        class: String,
        /// Lỗi.
        error: ClinitError,
    },
}

impl std::fmt::Display for LoaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoaderError::ClassNotFound { name } => write!(f, "class not found: {name}"),
            LoaderError::InvalidClassName { name } => write!(f, "invalid class name: {name}"),
            LoaderError::ClassFile {
                name,
                source,
                error,
            } => {
                write!(f, "class file error in {name} ({source}): {error}")
            }
            LoaderError::Jar { source, message } => write!(f, "jar error ({source}): {message}"),
            LoaderError::ClassInitFailed { name } => {
                write!(f, "class init failed previously: {name}")
            }
            LoaderError::Clinit { class, error } => {
                write!(f, "<clinit> failed in {class}: {error}")
            }
        }
    }
}

impl std::error::Error for LoaderError {}

/// Trạng thái khởi tạo tĩnh của class trong instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitializationState {
    /// Chưa khởi tạo.
    NotInitialized,
    /// Đang khởi tạo (guard reentrant; cùng instance trả về luôn).
    Initializing,
    /// Đã khởi tạo xong; `<clinit>` đã chạy tối đa 1 lần.
    Initialized,
    /// `<clinit>` thất bại; KHÔNG chạy lại.
    Failed,
}

/// Một bản ghi `<clinit>` đã chạy (để kiểm tra đúng 1 lần + thứ tự phụ thuộc).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClinitRecord {
    /// Tên class.
    pub class: String,
    /// Tầng.
    pub layer: ClassLayer,
    /// Nguồn.
    pub source: String,
    /// Thứ tự trong instance (0-based), theo thứ tự phụ thuộc.
    pub sequence: usize,
}

/// Snapshot class đã nạp trả về cho caller (clone; không share state).
#[derive(Clone, Debug)]
pub struct LoadedClass {
    name: String,
    layer: ClassLayer,
    source: String,
    class_file: ClassFile,
    statics: BTreeMap<String, ClinitValue>,
}

impl LoadedClass {
    /// Tên class internal `a/b/C`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Tầng đã nạp.
    #[must_use]
    pub fn layer(&self) -> ClassLayer {
        self.layer
    }
    /// Nguồn (classlib đóng gói / đường dẫn JAR).
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }
    /// Class file đã parse (issue #3).
    #[must_use]
    pub fn class_file(&self) -> &ClassFile {
        &self.class_file
    }
    /// Bảng static field (theo tên) sau khi `<clinit>` mức tối thiểu chạy.
    #[must_use]
    pub fn statics(&self) -> &BTreeMap<String, ClinitValue> {
        &self.statics
    }
}

struct StoredClass {
    name: String,
    layer: ClassLayer,
    source: String,
    class_file: ClassFile,
    statics: BTreeMap<String, ClinitValue>,
    state: InitializationState,
}

/// Class loader 2 tầng. Mỗi instance có bảng class riêng.
pub struct ClassLoader {
    system: SystemClassLib,
    app: Option<AppJar>,
    classes: BTreeMap<String, StoredClass>,
    clinit_log: Vec<ClinitRecord>,
    interner: Interner,
}

impl ClassLoader {
    /// Loader với classlib hệ thống cho trước; chưa có JAR app.
    #[must_use]
    pub fn new(system: SystemClassLib) -> Self {
        Self {
            system,
            app: None,
            classes: BTreeMap::new(),
            clinit_log: Vec::new(),
            interner: Interner::new(),
        }
    }

    /// Loader với classlib hệ thống **đóng gói** mặc định.
    #[must_use]
    pub fn with_bundled_system_lib() -> Self {
        Self::new(SystemClassLib::bundled())
    }

    /// Đặt JAR class ứng dụng (tầng 2) từ đường dẫn file.
    pub fn set_application_jar(
        &mut self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), LoaderError> {
        self.app = Some(AppJar::open(path)?);
        Ok(())
    }

    /// Đặt JAR class ứng dụng (tầng 2) đã index.
    pub fn set_application_jar_source(&mut self, jar: AppJar) {
        self.app = Some(jar);
    }

    /// Resource bytes from the installed application JAR; never reads host files.
    #[must_use]
    pub fn application_resource(&self, name: &str) -> Option<&[u8]> {
        self.app.as_ref()?.resource(name)
    }

    /// Thêm/ghi đè class hệ thống tầng 1 (native shim tối thiểu, không
    /// classlib đầy đủ issue #7). `bytes` class file hợp lệ.
    pub fn insert_system_class(&mut self, name: &str, bytes: Vec<u8>) {
        self.system.insert(name, bytes);
    }

    /// Borrow a generated system class for tools that compile against this API.
    /// Application JARs cannot replace these class definitions.
    #[must_use]
    pub fn system_class_bytes(&self, name: &str) -> Option<&[u8]> {
        self.system.get(name)
    }

    /// Bỏ JAR class ứng dụng.
    pub fn clear_application_jar(&mut self) {
        self.app = None;
    }

    /// Số class đã nạp trong instance này.
    #[must_use]
    pub fn class_count(&self) -> usize {
        self.classes.len()
    }

    /// Class đã nạp theo tên.
    #[must_use]
    pub fn is_loaded(&self, name: &str) -> bool {
        self.classes.contains_key(&normalize_name(name))
    }

    /// Trạng thái khởi tạo tĩnh của class (nếu đã nạp).
    #[must_use]
    pub fn initialization_state(&self, name: &str) -> Option<InitializationState> {
        self.classes.get(&normalize_name(name)).map(|c| c.state)
    }

    /// Số lần `<clinit>` đã chạy cho class trong instance này (0 hoặc 1).
    #[must_use]
    pub fn clinit_invocations(&self, name: &str) -> usize {
        let name = normalize_name(name);
        self.clinit_log.iter().filter(|r| r.class == name).count()
    }

    /// Nhật ký `<clinit>` đã chạy, theo thứ tự phụ thuộc (sequence tăng).
    #[must_use]
    pub fn clinit_log(&self) -> &[ClinitRecord] {
        &self.clinit_log
    }

    /// Thứ tự các class đã chạy `<clinit>` (dạng internal).
    #[must_use]
    pub fn clinit_order(&self) -> Vec<String> {
        self.clinit_log.iter().map(|r| r.class.clone()).collect()
    }

    /// Nạp class (tầng system trước, rồi app JAR) **và khởi tạo tĩnh**.
    ///
    /// `name`: tên class internal `a/b/C` (chấp nhận `.` thay `/`). Trả về
    /// snapshot. `<clinit>` chạy đúng 1 lần/instance, phụ thuộc trước.
    pub fn load(&mut self, name: &str) -> Result<LoadedClass, LoaderError> {
        let name = normalize_name(name);
        if name.is_empty() {
            return Err(LoaderError::InvalidClassName { name });
        }
        self.load_named(&name)
    }

    fn load_named(&mut self, name: &str) -> Result<LoadedClass, LoaderError> {
        // Đã nạp?
        if let Some(sc) = self.classes.get(name) {
            return match sc.state {
                InitializationState::Initialized
                | InitializationState::Initializing
                | InitializationState::NotInitialized => Ok(snapshot(sc)),
                InitializationState::Failed => Err(LoaderError::ClassInitFailed {
                    name: name.to_owned(),
                }),
            };
        }

        // Chọn nguồn: **tầng system trước** (parent-first; app không được che system).
        let resolved = self.resolve(name)?;

        // Parse class file (issue #3).
        let class_file = ClassFile::parse_with_interner(&resolved.bytes, &mut self.interner)
            .map_err(|error| LoaderError::ClassFile {
                name: name.to_owned(),
                source: resolved.source.clone(),
                error,
            })?;

        let canonical = class_file
            .this_class_name()
            .map_err(|error| LoaderError::ClassFile {
                name: name.to_owned(),
                source: resolved.source.clone(),
                error,
            })?
            .as_str()
            .to_owned();

        // Superclass + interfaces (tên internal) để khởi tạo phụ thuộc trước.
        let super_name = class_file
            .super_class_name()
            .map_err(|error| LoaderError::ClassFile {
                name: name.to_owned(),
                source: resolved.source.clone(),
                error,
            })?
            .map(|s| s.as_str().to_owned());
        let interfaces = class_file
            .interface_names()
            .map_err(|error| LoaderError::ClassFile {
                name: name.to_owned(),
                source: resolved.source.clone(),
                error,
            })?
            .into_iter()
            .map(|s| s.as_str().to_owned())
            .collect::<Vec<_>>();

        // Chèn placeholder `Initializing` trước khi đệ quy phụ thuộc + chạy
        // `<clinit>` → reentrant/cyclic an toàn, mỗi class chạy `<clinit>` 1 lần.
        self.classes.insert(
            name.to_owned(),
            StoredClass {
                name: canonical.clone(),
                layer: resolved.layer,
                source: resolved.source.clone(),
                class_file,
                statics: BTreeMap::new(),
                state: InitializationState::Initializing,
            },
        );

        // Khởi tạo phụ thuộc TRƯỚC class (thứ tự phụ thuộc). Superclass trước.
        let result = (|| -> Result<(), LoaderError> {
            if let Some(super_name) = super_name
                && super_name != name
            {
                self.load_named(&normalize_name(&super_name))?;
            }
            for interface in interfaces {
                if interface != name {
                    self.load_named(&normalize_name(&interface))?;
                }
            }
            self.initialize(name, &canonical, resolved.layer, &resolved.source)?;
            Ok(())
        })();

        if let Err(e) = result {
            if let Some(sc) = self.classes.get_mut(name) {
                sc.state = InitializationState::Failed;
            }
            return Err(e);
        }

        // đã set Initialized trong initialize(); trả snapshot.
        let sc = self.classes.get(name).expect("class just inserted");
        Ok(snapshot(sc))
    }

    fn initialize(
        &mut self,
        key: &str,
        canonical: &str,
        layer: ClassLayer,
        source: &str,
    ) -> Result<(), LoaderError> {
        // Chạy `<clinit>` mức tối thiểu trên class đã chèn; disjoint borrow field.
        let clinit_result = {
            let sc = self
                .classes
                .get_mut(key)
                .expect("class inserted before init");
            clinit::execute_clinit_minimal(&sc.class_file, canonical, &mut sc.statics)
        };

        match clinit_result {
            Ok(has_clinit) => {
                if let Some(sc) = self.classes.get_mut(key) {
                    sc.state = InitializationState::Initialized;
                }
                if has_clinit {
                    let sequence = self.clinit_log.len();
                    self.clinit_log.push(ClinitRecord {
                        class: canonical.to_owned(),
                        layer,
                        source: source.to_owned(),
                        sequence,
                    });
                }
                Ok(())
            }
            Err(error) => {
                if let Some(sc) = self.classes.get_mut(key) {
                    sc.state = InitializationState::Failed;
                }
                Err(LoaderError::Clinit {
                    class: canonical.to_owned(),
                    error,
                })
            }
        }
    }

    fn resolve(&self, name: &str) -> Result<Resolved, LoaderError> {
        // Tầng 1 system trước — app KHÔNG được che class hệ thống.
        if let Some(bytes) = self.system.get(name) {
            return Ok(Resolved {
                layer: ClassLayer::System,
                source: format!("classlib:{name}"),
                bytes: bytes.to_vec(),
            });
        }
        // Tầng 2 app JAR.
        if let Some(app) = &self.app
            && let Some(bytes) = app.class_entry(name)
        {
            return Ok(Resolved {
                layer: ClassLayer::Application,
                source: app.source().to_owned(),
                bytes: bytes.to_vec(),
            });
        }
        Err(LoaderError::ClassNotFound {
            name: name.to_owned(),
        })
    }
}

struct Resolved {
    layer: ClassLayer,
    source: String,
    bytes: Vec<u8>,
}

fn snapshot(sc: &StoredClass) -> LoadedClass {
    LoadedClass {
        name: sc.name.clone(),
        layer: sc.layer,
        source: sc.source.clone(),
        class_file: sc.class_file.clone(),
        statics: sc.statics.clone(),
    }
}

/// Chuẩn hóa tên class: trim, `.` → `/`, dạng internal `a/b/C`.
fn normalize_name(name: &str) -> String {
    name.trim().replace('.', "/")
}
