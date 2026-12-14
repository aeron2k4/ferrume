use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;

/// Portable launch settings. Instance identity and runtime state stay local.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceConfig {
    version: u32,
    pub path: String,
    pub class: Option<String>,
}

impl InstanceConfig {
    pub fn new(path: String, class: Option<String>) -> Result<Self, String> {
        let config = Self {
            version: VERSION,
            path,
            class,
        };
        config.validate()?;
        Ok(config)
    }

    pub(super) fn validate(&self) -> Result<(), String> {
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
            .class
            .as_ref()
            .is_some_and(|s| s.trim().is_empty() || s.starts_with('-') || s.contains('\0'))
        {
            return Err("invalid MIDlet class".into());
        }
        Ok(())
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
        let args = ["ferrume-cli", "run", self.path.as_str()];
        shlex::try_join(args.into_iter().chain(self.class.as_deref())).map_err(|e| e.to_string())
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
    fn rejects_unsupported_or_ambiguous_settings() {
        for json in [
            r#"{"version":2,"path":"a"}"#,
            r#"{"path":"a"}"#,
            r#"{"version":1,"path":""}"#,
            r#"{"version":1,"path":"a","class":"--window"}"#,
            r#"{"version":1,"path":"a","typo":1}"#,
        ] {
            assert!(InstanceConfig::import(json).is_err());
        }
    }
}
