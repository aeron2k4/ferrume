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
    /// `META-INF/MANIFEST.MF` raw nếu có (MIDlet-1...).
    manifest: Option<String>,
    /// Application resource bytes, indexed without filesystem access at runtime.
    resources: BTreeMap<String, Vec<u8>>,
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

    /// Tải class từ **thư mục** (class root): mọi `*.class` đệ quy, key theo
    /// đường dẫn tương đối (`a/b/C.class` → `a/b/C`); đọc `META-INF/MANIFEST.MF`
    /// nếu có. Không commit binary.
    pub fn from_dir(path: impl AsRef<Path>) -> Result<Self, LoaderError> {
        let root = path.as_ref();
        let source = root.display().to_string();
        let mut entries = BTreeMap::new();
        let mut manifest = None;
        let mut resources = BTreeMap::new();
        let mut stack = vec![root.to_owned()];
        while let Some(dir) = stack.pop() {
            let read = std::fs::read_dir(&dir).map_err(|e| LoaderError::Jar {
                source: source.clone(),
                message: e.to_string(),
            })?;
            for entry in read {
                let entry = entry.map_err(|e| LoaderError::Jar {
                    source: source.clone(),
                    message: e.to_string(),
                })?;
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let rel = match p.strip_prefix(root) {
                    Ok(r) => r.to_string_lossy().replace('\\', "/"),
                    Err(_) => continue,
                };
                if rel == "META-INF/MANIFEST.MF" || rel == "META-INF/MANIFEST.mf" {
                    manifest = std::fs::read_to_string(&p).ok();
                    continue;
                }
                if !rel.ends_with(".class") {
                    let bytes = std::fs::read(&p).map_err(|e| LoaderError::Jar {
                        source: source.clone(),
                        message: e.to_string(),
                    })?;
                    resources.insert(rel, bytes);
                    continue;
                }
                let class_key = rel.trim_end_matches(".class").to_owned();
                if class_key == "module-info" || class_key.ends_with("/module-info") {
                    continue;
                }
                let bytes = std::fs::read(&p).map_err(|e| LoaderError::Jar {
                    source: source.clone(),
                    message: e.to_string(),
                })?;
                entries.insert(class_key, bytes);
            }
        }
        Ok(Self {
            entries,
            source,
            manifest,
            resources,
        })
    }

    /// Bytes class file theo tên internal `a/b/C`.
    #[must_use]
    pub fn class_entry(&self, name: &str) -> Option<&[u8]> {
        self.entries.get(name).map(Vec::as_slice)
    }

    /// Application resource addressed from the root of the JAR.
    #[must_use]
    pub fn resource(&self, name: &str) -> Option<&[u8]> {
        self.resources
            .get(name.strip_prefix('/').unwrap_or(name))
            .map(Vec::as_slice)
    }

    /// Add in-memory application data, primarily for generated applications.
    pub fn insert_resource(&mut self, name: &str, bytes: Vec<u8>) {
        self.resources
            .insert(name.trim_start_matches('/').to_owned(), bytes);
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

    /// `META-INF/MANIFEST.MF` raw nếu có.
    #[must_use]
    pub fn manifest(&self) -> Option<&str> {
        self.manifest.as_deref()
    }

    /// Thêm class app (không commit binary; dùng test / app tầng 2).
    pub fn insert(&mut self, name: &str, class_file_bytes: Vec<u8>) {
        self.entries.insert(name.to_owned(), class_file_bytes);
    }

    /// MIDlet class từ manifest `MIDlet-1: <name>, <icon>, <class>` (nếu có).
    /// Tên class `a.b.C` → internal `a/b/C`.
    #[must_use]
    pub fn midlet_class_from_manifest(&self) -> Option<String> {
        let manifest = self.manifest()?;
        midlet1_class(manifest)
    }

    fn read_zip<R: Read + Seek>(reader: R, source: String) -> Result<Self, LoaderError> {
        let mut archive = zip::ZipArchive::new(reader).map_err(|e| LoaderError::Jar {
            source: source.clone(),
            message: e.to_string(),
        })?;

        let mut entries = BTreeMap::new();
        let mut manifest = None;
        let mut resources = BTreeMap::new();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| LoaderError::Jar {
                source: source.clone(),
                message: e.to_string(),
            })?;
            if !file.is_file() {
                continue;
            }
            let name = file.name().to_owned();
            if name == "META-INF/MANIFEST.MF" || name == "META-INF/MANIFEST.mf" {
                let mut buf = String::new();
                file.read_to_string(&mut buf)
                    .map_err(|e| LoaderError::Jar {
                        source: source.clone(),
                        message: e.to_string(),
                    })?;
                manifest = Some(buf);
                continue;
            }
            if !name.ends_with(".class") {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).map_err(|e| LoaderError::Jar {
                    source: source.clone(),
                    message: e.to_string(),
                })?;
                resources.insert(name, bytes);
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

        Ok(Self {
            entries,
            source,
            manifest,
            resources,
        })
    }
}

/// MIDlet class từ manifest `MIDlet-1: <name>, <icon>, <class>`.
/// Unfold continuation (dòng sau bắt đầu space); tên `a.b.C` → `a/b/C`.
fn midlet1_class(manifest: &str) -> Option<String> {
    let mut attrs: Vec<String> = Vec::new();
    for raw in manifest.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(last) = attrs.last_mut()
            && let Some(cont) = line.strip_prefix(' ')
        {
            last.push_str(cont.trim_end());
            continue;
        }
        attrs.push(line.to_owned());
    }
    for attr in attrs {
        if let Some(rest) = attr.strip_prefix("MIDlet-1:") {
            let mut parts = rest.split(',');
            let _name = parts.next()?.trim();
            let _icon = parts.next();
            let class = parts.next()?.trim();
            if class.is_empty() {
                return None;
            }
            return Some(class.replace('.', "/"));
        }
    }
    None
}
