//! Headless instance management and shared MIDlet loading.

use ferrume_core::{InstanceLog, Metrics};
use ferrume_jvm::classfile::ClassFile;
use ferrume_jvm::classloader::{AppJar, ClassLoader, SystemClassLib};
use ferrume_midp::MidletDescriptor;
use std::path::{Path, PathBuf};

mod config;
pub use config::InstanceConfig;
mod worker;
use worker::{Action, Worker};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Stopped,
    Running,
    Paused,
    Failed(String),
}

struct Instance {
    log: InstanceLog,
    config: InstanceConfig,
    state: State,
    worker: Option<Worker>,
}

impl Instance {
    fn finish(&mut self) -> Result<(), String> {
        let Some(worker) = self.worker.take() else {
            return Ok(());
        };
        let result = worker.join();
        self.state = match &result {
            Ok(()) => State::Stopped,
            Err(error) => State::Failed(error.clone()),
        };
        result
    }

    fn refresh(&mut self) {
        if self.worker.as_ref().is_some_and(Worker::finished) {
            let _ = self.finish();
        }
    }

    fn acknowledge(&mut self, state: State) -> Result<(), String> {
        if self.worker.as_ref().is_some_and(Worker::acknowledged) {
            self.state = state;
            Ok(())
        } else {
            self.finish()?;
            Err("worker exited before acknowledgement".into())
        }
    }
}

/// IDs start at one and remain valid until the session ends.
#[derive(Default)]
pub struct Manager {
    instances: Vec<Instance>,
}

impl Manager {
    pub fn create(&mut self, config: InstanceConfig) -> Result<usize, String> {
        config.validate()?;
        self.instances.push(Instance {
            log: InstanceLog::new(self.instances.len() + 1),
            config,
            state: State::Stopped,
            worker: None,
        });
        Ok(self.instances.len())
    }

    pub fn list(&mut self) -> impl Iterator<Item = (usize, &InstanceConfig, &State)> {
        self.instances
            .iter_mut()
            .enumerate()
            .map(|(index, instance)| {
                instance.refresh();
                (index + 1, &instance.config, &instance.state)
            })
    }

    fn instance(&mut self, id: usize) -> Result<&mut Instance, String> {
        let instance = id
            .checked_sub(1)
            .and_then(|i| self.instances.get_mut(i))
            .ok_or_else(|| format!("unknown instance {id}"))?;
        instance.refresh();
        Ok(instance)
    }

    pub fn config(&mut self, id: usize) -> Result<&InstanceConfig, String> {
        Ok(&self.instance(id)?.config)
    }

    /// Recent console output for this ID, retained across stops and restarts.
    pub fn logs(&mut self, id: usize) -> Result<String, String> {
        Ok(self.instance(id)?.log.snapshot())
    }

    /// Sample since start, resume or the previous query for this ID.
    /// Paused instances report current counters with zero CPU and FPS.
    pub fn metrics(&mut self, id: usize) -> Result<Metrics, String> {
        let instance = self.instance(id)?;
        let worker = instance
            .worker
            .as_ref()
            .ok_or_else(|| format!("instance {id} is {:?}", instance.state))?;
        let (reply, result) = std::sync::mpsc::channel();
        worker.send(Action::Metrics(reply));
        result
            .recv()
            .map_err(|_| format!("instance {id} exited before sampling"))?
            .map_err(|e| format!("instance {id}: {e}"))
    }

    pub fn duplicate(&mut self, id: usize) -> Result<usize, String> {
        let mut config = self.config(id)?.clone();
        if let Some(root) = &config.rms_dir {
            std::fs::create_dir_all(root).map_err(|e| format!("RMS directory: {e}"))?;
            // Reserve a fresh directory even across concurrent Manager sessions.
            for n in 1u64.. {
                let path = std::path::Path::new(root).join(format!("clone-{n}"));
                match std::fs::create_dir(&path) {
                    Ok(()) => {
                        config.rms_dir = Some(path.display().to_string());
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(format!("RMS clone directory: {e}")),
                }
            }
        }
        self.create(config)
    }

    pub fn start(&mut self, id: usize) -> Result<(), String> {
        let instance = self.instance(id)?;
        if instance.worker.is_some() {
            return Err(format!("instance {id} already started"));
        }
        instance.worker = Some(Worker::spawn(
            instance.log.clone(),
            instance.config.clone(),
        )?);
        instance.acknowledge(State::Running)
    }

    pub fn pause(&mut self, id: usize) -> Result<(), String> {
        self.transition(id, State::Running, Action::Pause, State::Paused)
    }

    pub fn resume(&mut self, id: usize) -> Result<(), String> {
        self.transition(id, State::Paused, Action::Resume, State::Running)
    }

    fn transition(
        &mut self,
        id: usize,
        from: State,
        action: Action,
        to: State,
    ) -> Result<(), String> {
        let instance = self.instance(id)?;
        if instance.state != from {
            return Err(format!("instance {id} is {:?}", instance.state));
        }
        if let Some(worker) = &instance.worker {
            worker.send(action);
        }
        instance.acknowledge(to)
    }

    pub fn stop(&mut self, id: usize) -> Result<(), String> {
        let instance = self.instance(id)?;
        if let Some(worker) = &instance.worker {
            worker.send(Action::Stop);
        }
        instance.finish()
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        for instance in &self.instances {
            if let Some(worker) = &instance.worker {
                worker.send(Action::Stop);
            }
        }
        for instance in &mut self.instances {
            let _ = instance.finish();
        }
    }
}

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
