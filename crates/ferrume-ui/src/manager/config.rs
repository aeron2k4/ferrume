use ferrume_jvm::interpreter::Vm;
use ferrume_midp::gcf::NetworkPermissions;
use ferrume_midp::lcdui::{DeviceProfile, DisplayHandle};
use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;

/// Portable launch settings. Instance identity and runtime state stay local.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceConfig {
    version: u32,
    pub path: String,
    pub class: Option<String>,
    pub rms_dir: Option<String>,
    #[serde(default)]
    pub allow_http: bool,
    #[serde(default)]
    pub allow_socket: bool,
    #[serde(default)]
    pub resizable: bool,
    #[serde(default = "default_width")]
    pub width: i32,
    #[serde(default = "default_height")]
    pub height: i32,
    #[serde(default = "default_heap")]
    pub heap_slots: usize,
    #[serde(default = "default_audio")]
    pub audio: bool,
}

fn default_width() -> i32 {
    DeviceProfile::FIXED.width
}
fn default_height() -> i32 {
    DeviceProfile::FIXED.height
}
fn default_heap() -> usize {
    DeviceProfile::FIXED.heap_slots
}
fn default_audio() -> bool {
    DeviceProfile::FIXED.audio
}

impl InstanceConfig {
    pub fn new(path: String, class: Option<String>) -> Result<Self, String> {
        let config = Self {
            version: VERSION,
            path,
            class,
            rms_dir: None,
            allow_http: false,
            allow_socket: false,
            resizable: false,
            width: default_width(),
            height: default_height(),
            heap_slots: default_heap(),
            audio: default_audio(),
        };
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!(
                "unsupported instance config version {}",
                self.version
            ));
        }
        if self.path.trim().is_empty() || self.path.contains('\0') {
            return Err("invalid application path".into());
        }
        if self
            .rms_dir
            .as_ref()
            .is_some_and(|s| s.trim().is_empty() || s.contains('\0'))
        {
            return Err("invalid RMS directory".into());
        }
        if self.width <= 0 || self.height <= 0 || self.heap_slots == 0 {
            return Err("width, height and heap slots must be positive".into());
        }
        if self
            .class
            .as_ref()
            .is_some_and(|s| s.trim().is_empty() || s.starts_with('-') || s.contains('\0'))
        {
            return Err("invalid MIDlet class".into());
        }
        Ok(())
    }

    /// Configure this instance before the application constructor or startApp runs.
    pub fn install(&self, vm: &mut Vm<'_>) -> Result<DisplayHandle, String> {
        self.validate()?;
        let display = DeviceProfile {
            width: self.width,
            height: self.height,
            resizable: self.resizable,
            heap_slots: self.heap_slots,
            audio: self.audio,
            ..DeviceProfile::FIXED
        }
        .install(vm)
        .map_err(|e| e.to_string())?;
        vm.set_native_state(NetworkPermissions {
            http: self.allow_http,
            socket: self.allow_socket,
        });
        Ok(display)
    }

    pub fn import(json: &str) -> Result<Self, String> {
        let config: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(config)
    }

    pub fn export(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Quote each argument for a POSIX shell.
    pub fn command(&self) -> Result<String, String> {
        self.validate()?;
        let mut args = vec![
            "ferrume-cli".to_owned(),
            "run".to_owned(),
            self.path.clone(),
        ];
        args.extend(self.class.iter().cloned());
        if let Some(dir) = &self.rms_dir {
            args.extend(["--rms-dir".into(), dir.clone()]);
        }
        if self.resizable {
            args.extend(["--window".into(), "--resizable".into()]);
        }
        if self.width != default_width() {
            args.extend(["--width".into(), self.width.to_string()]);
        }
        if self.height != default_height() {
            args.extend(["--height".into(), self.height.to_string()]);
        }
        if self.heap_slots != default_heap() {
            args.extend(["--heap-slots".into(), self.heap_slots.to_string()]);
        }
        if !self.audio {
            args.push("--no-audio".into());
        }
        if self.allow_http {
            args.push("--allow-http".into());
        }
        if self.allow_socket {
            args.push("--allow-socket".into());
        }
        shlex::try_join(args.iter().map(String::as_str)).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_json_and_shell_quoting() {
        let path = "Bob's $game (2).jar";
        let config = InstanceConfig::new(path.into(), Some("app.Main$Inner".into())).unwrap();
        let copy = InstanceConfig::import(&config.export().unwrap()).unwrap();
        assert_eq!(copy, config);
        assert_eq!(
            shlex::split(&copy.command().unwrap()).unwrap(),
            ["ferrume-cli", "run", path, "app.Main$Inner"]
        );
    }

    #[test]
    fn legacy_json_denies_network_and_custom_settings_reach_vm() {
        let legacy = InstanceConfig::import(r#"{"version":1,"path":"game.jar"}"#).unwrap();
        assert_eq!(
            legacy,
            InstanceConfig::new("game.jar".into(), None).unwrap()
        );
        let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
        let mut vm = Vm::new(&mut loader);
        legacy.install(&mut vm).unwrap();
        assert_eq!(
            vm.native_state::<NetworkPermissions>(),
            Some(&NetworkPermissions::default())
        );
        assert_eq!(
            vm.native_state::<DeviceProfile>(),
            Some(&DeviceProfile::FIXED)
        );
        let custom = InstanceConfig::import(r#"{"version":1,"path":"game.jar","width":176,"height":220,"heap_slots":8192,"audio":false,"resizable":true,"allow_http":true}"#).unwrap();
        let copy = InstanceConfig::import(&custom.export().unwrap()).unwrap();
        assert_eq!(copy, custom);
        assert_eq!(copy.install(&mut vm).unwrap().size(), (176, 220));
        assert_eq!(vm.heap_capacity(), 8192);
        let profile = vm.native_state::<DeviceProfile>().unwrap();
        assert!(profile.resizable && !profile.audio);
        assert_eq!(
            vm.native_state::<NetworkPermissions>(),
            Some(&NetworkPermissions {
                http: true,
                socket: false
            })
        );
    }

    #[test]
    fn rejects_unsupported_or_ambiguous_settings() {
        for json in [
            r#"{"version":2,"path":"a"}"#,
            r#"{"path":"a"}"#,
            r#"{"version":1,"path":""}"#,
            r#"{"version":1,"path":"a","class":"--window"}"#,
            r#"{"version":1,"path":"a","typo":1}"#,
            r#"{"version":1,"path":"a","width":0}"#,
            r#"{"version":1,"path":"a","height":-1}"#,
            r#"{"version":1,"path":"a","heap_slots":0}"#,
            r#"{"version":1,"path":"a","allow_http":"true"}"#,
        ] {
            assert!(InstanceConfig::import(json).is_err());
        }
    }
}
