//! Headless instance management and shared MIDlet loading.

use ferrume_jvm::classfile::ClassFile;
use ferrume_jvm::classloader::{AppJar, ClassLoader, SystemClassLib};
use ferrume_midp::MidletDescriptor;
use std::path::{Path, PathBuf};

mod config;
pub use config::InstanceConfig;

/// Resolve the application identically for standalone and managed runs.
pub fn load_application(
    path: &str,
    class_arg: Option<&str>,
) -> Result<(ClassLoader, MidletDescriptor), String> {
    let input = Path::new(path);
    let extension = input
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut jad_text = None;
    let appjar = if input.is_dir() {
        AppJar::from_dir(input).map_err(|e| e.to_string())?
    } else if extension == "jad" {
        let text = std::fs::read_to_string(input)
            .map_err(|e| format!("cannot read JAD '{}': {e}", input.display()))?;
        let jad = MidletDescriptor::from_sources(None, Some(&text)).map_err(|e| e.to_string())?;
        let jar_url = jad
            .attribute("MIDlet-Jar-URL")
            .ok_or_else(|| "JAD is missing MIDlet-Jar-URL".to_owned())?;
        if jar_url.contains("://") && !jar_url.starts_with("file://") {
            return Err(format!("remote MIDlet-Jar-URL is unsupported: {jar_url}"));
        }
        let jar_location = if let Some(file_url) = jar_url.strip_prefix("file://") {
            if !file_url.starts_with('/') {
                return Err(format!("unsupported file MIDlet-Jar-URL: {jar_url}"));
            }
            PathBuf::from(file_url)
        } else {
            PathBuf::from(jar_url)
        };
        let jar_path = input
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(jar_location);
        jad_text = Some(text);
        AppJar::open(jar_path).map_err(|e| e.to_string())?
    } else if matches!(extension.as_str(), "jar" | "zip") {
        AppJar::open(input).map_err(|e| e.to_string())?
    } else {
        // Single class file input.
        let bytes = std::fs::read(input).map_err(|e| format!("cannot read '{path}': {e}"))?;
        let class =
            ClassFile::parse(&bytes).map_err(|e| format!("'{path}': class file error: {e}"))?;
        let name = class
            .this_class_name()
            .map_err(|e| e.to_string())?
            .to_string();
        let mut jar = AppJar::default();
        jar.insert(&name, bytes);
        jar
    };
    let explicit_class = class_arg
        .map(|s| s.trim().replace('.', "/"))
        .filter(|s| !s.is_empty());
    let descriptor = match MidletDescriptor::from_sources(appjar.manifest(), jad_text.as_deref()) {
        Ok(descriptor) => descriptor,
        Err(error) => {
            let class = explicit_class
                .clone()
                .or_else(|| appjar.class_names().next().map(str::to_owned));
            match class {
                Some(class) => MidletDescriptor::for_class(&class).map_err(|e| e.to_string())?,
                None => return Err(error.to_string()),
            }
        }
    };
    let descriptor = match explicit_class {
        Some(class) => descriptor
            .with_class_name(&class)
            .map_err(|e| e.to_string())?,
        None => descriptor,
    };
    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    loader.set_application_jar_source(appjar);
    Ok((loader, descriptor))
}
