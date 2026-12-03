//! Tầng 2: đọc class ứng dụng từ **JAR** (zip).
//!
//! JAR mẫu = file `.jar` (zip) chứa `.class`. Không commit binary; mở từ đĩa
//! hoặc bytes. Chỉ lấy entry `*.class`; bỏ `META-INF/`, `module-info`. Không
//! verify bytecode. Class key theo đường dẫn entry (`a/b/C.class` → `a/b/C`).

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::Path;

use super::LoaderError;

/// JAR class ứng dụng đã index.
#[derive(Clone, Debug, Default)]
pub struct AppJar {
    /// Tên class internal (`a/b/C`) → bytes class file.
    entries: BTreeMap<String, Vec<u8>>,
    /// Nguồn (đường dẫn file hoặc nhãn) cho debug.
    source: String,
}

impl AppJar {
    /// Mở JAR từ đường dẫn file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, LoaderError> {
        let path = path.as_ref();
        let source = path.display().to_string();
        let file = File::open(path).map_err(|e| LoaderError::Jar {
            source: source.clone(),
            message: e.to_string(),
        })?;
        Self::read_zip(file, source)
    }

    /// Đọc JAR từ bytes (zip) trong bộ nhớ.
    pub fn from_bytes(source: impl Into<String>, bytes: &[u8]) -> Result<Self, LoaderError> {
        let source = source.into();
        Self::read_zip(Cursor::new(bytes), source)
    }

    /// Bytes class file theo tên internal `a/b/C`.
    #[must_use]
    pub fn class_entry(&self, name: &str) -> Option<&[u8]> {
        self.entries.get(name).map(Vec::as_slice)
    }

    /// Class ứng dụng có trong JAR không.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// Tên các class trong JAR (dạng internal).
    pub fn class_names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Nguồn JAR.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    fn read_zip<R: Read + Seek>(reader: R, source: String) -> Result<Self, LoaderError> {
        let mut archive = zip::ZipArchive::new(reader).map_err(|e| LoaderError::Jar {
            source: source.clone(),
            message: e.to_string(),
        })?;

        let mut entries = BTreeMap::new();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| LoaderError::Jar {
                source: source.clone(),
                message: e.to_string(),
            })?;
            if !file.is_file() {
                continue;
            }
            let name = file.name().to_owned();
            if !name.ends_with(".class") {
                continue;
            }
            if name.starts_with("META-INF/") {
                continue;
            }
            let class_key = name.trim_end_matches(".class").to_owned();
            if class_key == "module-info" || class_key.ends_with("/module-info") {
                continue;
            }
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(|e| LoaderError::Jar {
                source: source.clone(),
                message: e.to_string(),
            })?;
            entries.insert(class_key, bytes);
        }

        Ok(Self { entries, source })
    }
}
