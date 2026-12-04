//! `ferrume-midp`: khung MIDP/LCDUI của FerruME.
//!
//! Phụ thuộc một chiều: `midp -> jvm/core`. Chưa có LCDUI;
//! khung issue #1: chỉ API tối thiểu.

use std::collections::BTreeMap;
use std::fmt;

use ferrume_jvm::classloader::AppJar;

/// MIDlet metadata merged from JAR manifest and optional JAD properties.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidletDescriptor {
    attributes: BTreeMap<String, String>,
    class_name: String,
}

impl MidletDescriptor {
    /// Read a descriptor from a JAR manifest.
    pub fn from_jar(jar: &AppJar) -> Result<Self, MidletError> {
        Self::from_sources(jar.manifest(), None)
    }

    /// Read manifest attributes, then let JAD attributes override matching keys.
    pub fn from_sources(manifest: Option<&str>, jad: Option<&str>) -> Result<Self, MidletError> {
        let mut attributes = match manifest {
            Some(text) => parse_attributes(text, "manifest", true)?,
            None => BTreeMap::new(),
        };
        if let Some(text) = jad {
            attributes.extend(parse_attributes(text, "JAD", false)?);
        }
        let entry = attributes
            .get("MIDlet-1")
            .ok_or_else(|| MidletError::InvalidDescriptor {
                source: "descriptor",
                message: "missing MIDlet-1 attribute".to_owned(),
            })?;
        let mut fields = entry.splitn(3, ',');
        let name = fields.next().unwrap_or_default().trim();
        let icon = fields.next();
        let class = fields.next().unwrap_or_default().trim();
        if name.is_empty() || icon.is_none() || class.is_empty() {
            return Err(MidletError::InvalidDescriptor {
                source: "MIDlet-1",
                message: "expected name, icon, and class".to_owned(),
            });
        }
        let class_name = class.replace('.', "/");
        if class_name.starts_with('/') || class_name.ends_with('/') {
            return Err(MidletError::InvalidDescriptor {
                source: "MIDlet-1",
                message: format!("invalid class name '{class}'"),
            });
        }
        Ok(Self {
            attributes,
            class_name,
        })
    }

    /// MIDlet application class in JVM internal-name form.
    #[must_use]
    pub fn class_name(&self) -> &str {
        &self.class_name
    }

    /// Return an attribute by its case-sensitive MIDlet property name.
    #[must_use]
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    /// MIDlet display name, if declared.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.attribute("MIDlet-Name")
    }

    /// MIDlet version, if declared.
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        self.attribute("MIDlet-Version")
    }

    /// MIDlet vendor, if declared.
    #[must_use]
    pub fn vendor(&self) -> Option<&str> {
        self.attribute("MIDlet-Vendor")
    }
}

fn parse_attributes(
    text: &str,
    source: &'static str,
    manifest: bool,
) -> Result<BTreeMap<String, String>, MidletError> {
    let mut lines = Vec::<String>::new();
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if manifest && line.is_empty() {
            break;
        }
        if manifest && let Some(continuation) = line.strip_prefix(' ') {
            let Some(last) = lines.last_mut() else {
                return Err(MidletError::InvalidDescriptor {
                    source,
                    message: "continuation line has no preceding attribute".to_owned(),
                });
            };
            last.push_str(continuation);
        } else {
            lines.push(line.to_owned());
        }
    }

    let mut attributes = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err(MidletError::InvalidDescriptor {
                source,
                message: format!("malformed attribute '{line}'"),
            });
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(MidletError::InvalidDescriptor {
                source,
                message: "attribute name is empty".to_owned(),
            });
        }
        if attributes
            .insert(key.to_owned(), value.trim_start().to_owned())
            .is_some()
        {
            return Err(MidletError::InvalidDescriptor {
                source,
                message: format!("duplicate attribute '{key}'"),
            });
        }
    }
    Ok(attributes)
}

/// MIDP descriptor or lifecycle failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MidletError {
    /// Invalid JAD or manifest metadata.
    InvalidDescriptor {
        /// Descriptor or attribute name.
        source: &'static str,
        /// Failure detail.
        message: String,
    },
}

impl fmt::Display for MidletError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDescriptor { source, message } => {
                write!(f, "invalid MIDlet {source}: {message}")
            }
        }
    }
}

impl std::error::Error for MidletError {}

#[cfg(test)]
mod tests {
    use super::MidletDescriptor;

    #[test]
    fn reads_manifest_attributes_and_unfolds_continuations() {
        let descriptor = MidletDescriptor::from_sources(
            Some("MIDlet-Name: FerruME\r\nMIDlet-Version: 1.2\r\nMIDlet-1: Game, , sample.\r\n Midlet\r\nOther: ignored\r\n"),
            None,
        )
        .unwrap();
        assert_eq!(descriptor.class_name(), "sample/Midlet");
        assert_eq!(descriptor.name(), Some("FerruME"));
        assert_eq!(descriptor.version(), Some("1.2"));
    }

    #[test]
    fn jad_overrides_manifest_properties_and_midlet_entry() {
        let descriptor = MidletDescriptor::from_sources(
            Some("MIDlet-Name: Manifest Name\nMIDlet-Version: 1.0\nMIDlet-1: Game, , old.Main\n"),
            Some(
                "MIDlet-Name: JAD Name\nMIDlet-Version: 2.0\nMIDlet-1: Game, icon.png, new.Main\n",
            ),
        )
        .unwrap();
        assert_eq!(descriptor.class_name(), "new/Main");
        assert_eq!(descriptor.name(), Some("JAD Name"));
        assert_eq!(descriptor.version(), Some("2.0"));
    }

    #[test]
    fn rejects_missing_or_malformed_midlet_entry() {
        assert!(MidletDescriptor::from_sources(Some("MIDlet-Name: App\n"), None).is_err());
        assert!(MidletDescriptor::from_sources(None, Some("MIDlet-1: missing class\n")).is_err());
    }
}
