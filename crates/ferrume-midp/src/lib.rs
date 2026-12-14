//! MIDP runtime support, including non-blocking media playback natives.

use std::collections::BTreeMap;
use std::fmt;

use ferrume_jvm::classloader::AppJar;
use ferrume_jvm::interpreter::native;
use ferrume_jvm::interpreter::{InvokeKindKind, Value, Vm};

pub mod gcf;
pub mod lcdui;
pub mod rms;

/// Snapshot one VM without copying pixels or initializing a display.
#[must_use]
pub fn runtime_stats(vm: &Vm<'_>) -> ferrume_core::RuntimeStats {
    let heap = vm.heap();
    ferrume_core::RuntimeStats {
        heap_live: heap.live(),
        heap_capacity: heap.capacity(),
        gc_count: heap.gc_count(),
        swept_total: heap.swept_total(),
        frames: vm
            .native_state::<lcdui::DisplayHandle>()
            .map_or(0, lcdui::DisplayHandle::paint_count),
    }
}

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

    /// Build a descriptor for a caller-selected class without JAD metadata.
    pub fn for_class(class_name: &str) -> Result<Self, MidletError> {
        let class_name = Self::normalize_class_name(class_name)?;
        Ok(Self {
            attributes: BTreeMap::new(),
            class_name,
        })
    }

    /// Override descriptor launch class while preserving metadata attributes.
    pub fn with_class_name(mut self, class_name: &str) -> Result<Self, MidletError> {
        self.class_name = Self::normalize_class_name(class_name)?;
        Ok(self)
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
        let class_name = Self::normalize_class_name(class)?;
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

    fn normalize_class_name(class_name: &str) -> Result<String, MidletError> {
        let normalized = class_name.trim().replace('.', "/");
        if normalized.is_empty()
            || normalized.starts_with('/')
            || normalized.ends_with('/')
            || normalized.contains("//")
        {
            return Err(MidletError::InvalidDescriptor {
                source: "class name",
                message: format!("invalid class name '{class_name}'"),
            });
        }
        Ok(normalized)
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

/// Observable state of a managed MIDlet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidletState {
    /// No MIDlet instance has been created yet.
    NotStarted,
    /// `startApp` completed and MIDlet is active.
    Active,
    /// `pauseApp` completed and MIDlet is paused.
    Paused,
    /// `destroyApp` completed or the unstarted MIDlet was discarded.
    Destroyed,
    /// Construction or first activation failed.
    Failed,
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
    /// MIDlet class could not be loaded or instantiated.
    ClassLoad {
        /// Application class name.
        class: String,
        /// Underlying JVM cause.
        cause: String,
    },
    /// Lifecycle callback failed.
    Lifecycle {
        /// Application class name.
        class: String,
        /// Lifecycle method name.
        method: &'static str,
        /// Underlying JVM cause.
        cause: String,
    },
    /// Requested operation is invalid for current lifecycle state.
    InvalidState {
        /// Requested operation.
        operation: &'static str,
        /// Current state.
        state: MidletState,
    },
}

impl fmt::Display for MidletError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDescriptor { source, message } => {
                write!(f, "invalid MIDlet {source}: {message}")
            }
            Self::ClassLoad { class, cause } => {
                write!(f, "MIDlet Manager: cannot load class '{class}': {cause}")
            }
            Self::Lifecycle {
                class,
                method,
                cause,
            } => write!(f, "MIDlet Manager: {class}.{method} failed: {cause}"),
            Self::InvalidState { operation, state } => {
                write!(f, "cannot {operation} MIDlet in {state:?} state")
            }
        }
    }
}

impl std::error::Error for MidletError {}

/// Drives one MIDlet instance through the MIDP lifecycle callbacks.
pub struct MidletManager {
    descriptor: MidletDescriptor,
    state: MidletState,
    instance: Option<Value>,
    rms_dir: Option<std::path::PathBuf>,
}

impl MidletManager {
    /// Create a manager before loading the MIDlet class.
    #[must_use]
    pub fn new(descriptor: MidletDescriptor) -> Self {
        Self {
            descriptor,
            state: MidletState::NotStarted,
            instance: None,
            rms_dir: None,
        }
    }

    /// Select an exclusive save directory for this instance before `start`.
    /// Without a directory the VM keeps records in memory only.
    pub fn set_rms_directory(
        &mut self,
        path: impl Into<std::path::PathBuf>,
    ) -> Result<(), MidletError> {
        if self.state != MidletState::NotStarted {
            return Err(MidletError::InvalidState {
                operation: "set_rms_directory",
                state: self.state,
            });
        }
        self.rms_dir = Some(path.into());
        Ok(())
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn state(&self) -> MidletState {
        self.state
    }

    /// Descriptor used to select this MIDlet.
    #[must_use]
    pub fn descriptor(&self) -> &MidletDescriptor {
        &self.descriptor
    }

    /// Current MIDlet object, if it has been created and not destroyed.
    #[must_use]
    pub fn instance(&self) -> Option<&Value> {
        self.instance.as_ref()
    }

    /// Create the MIDlet once, then call `startApp`; resume a paused MIDlet.
    pub fn start(&mut self, vm: &mut Vm<'_>) -> Result<(), MidletError> {
        match self.state {
            MidletState::Active => return Ok(()),
            MidletState::Paused => {
                self.call(vm, "startApp", "()V", Vec::new())?;
                self.state = MidletState::Active;
                return Ok(());
            }
            MidletState::NotStarted => {}
            state => {
                return Err(MidletError::InvalidState {
                    operation: "start",
                    state,
                });
            }
        }

        native::register_minimal_natives(vm);
        gcf::register(vm);
        rms::register(vm, self.rms_dir.as_deref()).map_err(|error| MidletError::ClassLoad {
            class: "javax/microedition/rms/RecordStore".into(),
            cause: error.to_string(),
        })?;
        lcdui::register(vm).map_err(|error| MidletError::ClassLoad {
            class: "javax/microedition/lcdui/Display".into(),
            cause: error.to_string(),
        })?;
        let class = self.descriptor.class_name().to_owned();
        let instance = match vm.new_object(&class) {
            Ok(instance) => instance,
            Err(error) => {
                self.state = MidletState::Failed;
                return Err(MidletError::ClassLoad {
                    class,
                    cause: error.to_string(),
                });
            }
        };
        vm.retain_external_root(&instance);
        self.instance = Some(instance);

        if let Err(error) = self.call(vm, "<init>", "()V", Vec::new()) {
            self.fail(vm);
            return Err(error);
        }
        if let Err(error) = self.call(vm, "startApp", "()V", Vec::new()) {
            self.fail(vm);
            return Err(error);
        }
        self.state = MidletState::Active;
        Ok(())
    }

    /// Call `pauseApp` only when active. Repeated pause is a no-op.
    pub fn pause(&mut self, vm: &mut Vm<'_>) -> Result<(), MidletError> {
        match self.state {
            MidletState::Active => {
                self.call(vm, "pauseApp", "()V", Vec::new())?;
                self.state = MidletState::Paused;
                Ok(())
            }
            MidletState::Paused | MidletState::Destroyed => Ok(()),
            state => Err(MidletError::InvalidState {
                operation: "pause",
                state,
            }),
        }
    }

    /// Call `destroyApp` for active or paused MIDlets and release its GC root.
    pub fn destroy(&mut self, vm: &mut Vm<'_>, unconditional: bool) -> Result<(), MidletError> {
        match self.state {
            MidletState::NotStarted => {
                self.state = MidletState::Destroyed;
                Ok(())
            }
            MidletState::Active | MidletState::Paused => {
                self.call(
                    vm,
                    "destroyApp",
                    "(Z)V",
                    vec![Value::Int(i32::from(unconditional))],
                )?;
                lcdui::reset(vm);
                self.release_instance(vm);
                self.state = MidletState::Destroyed;
                Ok(())
            }
            MidletState::Destroyed => Ok(()),
            state => Err(MidletError::InvalidState {
                operation: "destroy",
                state,
            }),
        }
    }

    fn call(
        &self,
        vm: &mut Vm<'_>,
        method: &'static str,
        descriptor: &str,
        args: Vec<Value>,
    ) -> Result<(), MidletError> {
        let class = self.descriptor.class_name();
        let instance = self
            .instance
            .as_ref()
            .expect("MIDlet instance exists")
            .clone();
        vm.invoke_virtual(
            class,
            method,
            descriptor,
            instance,
            args,
            InvokeKindKind::Virtual,
        )
        .map(|_| ())
        .map_err(|error| MidletError::Lifecycle {
            class: class.to_owned(),
            method,
            cause: error.to_string(),
        })
    }

    fn fail(&mut self, vm: &mut Vm<'_>) {
        lcdui::reset(vm);
        self.release_instance(vm);
        self.state = MidletState::Failed;
    }

    fn release_instance(&mut self, vm: &mut Vm<'_>) {
        rms::reset(vm);
        if let Some(instance) = self.instance.take() {
            vm.release_external_root(&instance);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{MidletDescriptor, MidletManager, MidletState};
    use ferrume_jvm::classloader::{AppJar, ClassLoader, SystemClassLib};
    use ferrume_jvm::interpreter::heap::HeapEntry;
    use ferrume_jvm::interpreter::{Value, Vm};

    const MIDLET_STUB: &str = r#"
package javax.microedition.midlet;
public abstract class MIDlet {
    protected MIDlet() {}
    public abstract void startApp();
    protected abstract void pauseApp();
    public abstract void destroyApp(boolean unconditional);
}
"#;

    const LIFECYCLE_MIDLET: &str = r#"
package sample;
import javax.microedition.midlet.MIDlet;
public class LifecycleMidlet extends MIDlet {
    private static String events = "";
    public LifecycleMidlet() { super(); }
    public void startApp() { events = events.concat("S"); }
    protected void pauseApp() { events = events.concat("P"); }
    public void destroyApp(boolean unconditional) {
        events = events.concat(unconditional ? "D" : "d");
    }
    public static String events() { return events; }
}
"#;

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

    #[test]
    fn manager_runs_start_pause_resume_destroy_in_order_and_roots_instance() {
        let Some(jar) = compile_lifecycle_midlet() else {
            eprintln!("javac unavailable; skipping MIDlet lifecycle integration test");
            return;
        };
        let descriptor = MidletDescriptor::from_sources(
            Some("MIDlet-Name: Sample\nMIDlet-Version: 1.0\n"),
            Some("MIDlet-1: Sample, , sample.LifecycleMidlet\n"),
        )
        .unwrap();
        assert_eq!(descriptor.name(), Some("Sample"));
        assert_eq!(descriptor.version(), Some("1.0"));

        let mut loader = ClassLoader::new(SystemClassLib::bundled());
        loader.set_application_jar_source(jar);
        let mut vm = Vm::new(&mut loader);
        let mut manager = MidletManager::new(descriptor);

        assert_eq!(manager.state(), MidletState::NotStarted);
        manager.start(&mut vm).unwrap();
        assert_eq!(manager.state(), MidletState::Active);
        manager.start(&mut vm).unwrap();
        vm.request_gc();
        vm.safe_point();
        let Value::Reference(instance) = manager.instance().unwrap() else {
            panic!("MIDlet manager did not retain an object reference");
        };
        assert!(vm.heap().get(*instance).is_some());

        manager.pause(&mut vm).unwrap();
        assert_eq!(manager.state(), MidletState::Paused);
        manager.start(&mut vm).unwrap();
        assert_eq!(manager.state(), MidletState::Active);
        manager.destroy(&mut vm, false).unwrap();
        assert_eq!(manager.state(), MidletState::Destroyed);
        assert!(manager.instance().is_none());

        let events = vm
            .invoke_static(
                "sample/LifecycleMidlet",
                "events",
                "()Ljava/lang/String;",
                Vec::new(),
            )
            .unwrap();
        let Value::Reference(reference) = events else {
            panic!("events() did not return a string reference");
        };
        let Some(HeapEntry::String(events)) = vm.heap().get(reference) else {
            panic!("events() returned a non-string value");
        };
        assert_eq!(events, "SPSd");
    }

    #[test]
    fn manager_reports_missing_class_and_underlying_reason() {
        let descriptor = MidletDescriptor::from_sources(
            None,
            Some("MIDlet-1: Missing, , missing.DoesNotExist\n"),
        )
        .unwrap();
        let mut loader = ClassLoader::new(SystemClassLib::bundled());
        loader.set_application_jar_source(AppJar::default());
        let mut vm = Vm::new(&mut loader);
        let mut manager = MidletManager::new(descriptor);

        let error = manager.start(&mut vm).unwrap_err().to_string();
        assert!(error.contains("missing/DoesNotExist"), "error={error}");
        assert!(error.contains("class not found"), "error={error}");
        assert_eq!(manager.state(), MidletState::Failed);
    }

    fn compile_lifecycle_midlet() -> Option<AppJar> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        if !Command::new("javac")
            .arg("-version")
            .output()
            .ok()?
            .status
            .success()
        {
            return None;
        }
        let root = std::env::temp_dir().join(format!(
            "ferrume-midp-lifecycle-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let src = root.join("src");
        let out = root.join("classes");
        std::fs::create_dir_all(src.join("javax/microedition/midlet")).ok()?;
        std::fs::create_dir_all(src.join("sample")).ok()?;
        std::fs::create_dir_all(&out).ok()?;
        std::fs::write(
            src.join("javax/microedition/midlet/MIDlet.java"),
            MIDLET_STUB,
        )
        .ok()?;
        std::fs::write(src.join("sample/LifecycleMidlet.java"), LIFECYCLE_MIDLET).ok()?;
        let status = Command::new("javac")
            .args(["-source", "8", "-target", "8", "-nowarn", "-d"])
            .arg(&out)
            .arg(src.join("javax/microedition/midlet/MIDlet.java"))
            .arg(src.join("sample/LifecycleMidlet.java"))
            .status()
            .ok()?;
        if !status.success() {
            let _ = std::fs::remove_dir_all(root);
            return None;
        }
        let _ = std::fs::remove_dir_all(out.join("javax"));
        let jar = AppJar::from_dir(&out).ok();
        let _ = std::fs::remove_dir_all(root);
        jar
    }
}

mod media;

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Register bundled MIDP media classes and their native methods.
pub fn register_audio_natives(vm: &mut ferrume_jvm::interpreter::Vm<'_>) {
    media::register(vm);
}
