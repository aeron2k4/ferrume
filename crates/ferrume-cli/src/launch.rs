use ferrume_ui::{WindowOptions, manager::InstanceConfig};

#[derive(PartialEq)]
pub enum Mode {
    Standalone,
    Managed,
}

fn positive<T: std::str::FromStr + PartialOrd + Default>(
    flag: &str,
    value: Option<&String>,
) -> Result<T, String> {
    value
        .and_then(|s| s.parse().ok())
        .filter(|v| *v > T::default())
        .ok_or_else(|| format!("{flag} requires a positive integer"))
}

pub fn parse(
    path: &str,
    args: &[String],
    mode: Mode,
) -> Result<(InstanceConfig, Option<WindowOptions>), String> {
    let mut config = InstanceConfig::new(path.into(), None)?;
    let mut window = false;
    let mut frame_limit = None;
    let mut options = args.iter();
    while let Some(option) = options.next() {
        match option.as_str() {
            "--allow-http" => config.allow_http = true,
            "--allow-socket" => config.allow_socket = true,
            "--no-audio" => config.audio = false,
            "--rms-dir" => {
                config.rms_dir = Some(options.next().ok_or("--rms-dir requires a path")?.clone());
            }
            "--width" => config.width = positive(option, options.next())?,
            "--height" => config.height = positive(option, options.next())?,
            "--heap-slots" => config.heap_slots = positive(option, options.next())?,
            "--resizable" => config.resizable = true,
            "--window" if mode == Mode::Standalone => window = true,
            "--frames" if mode == Mode::Standalone => {
                frame_limit = Some(positive(option, options.next())?)
            }
            value if !value.starts_with('-') && config.class.is_none() => {
                config.class = Some(value.into())
            }
            value => return Err(format!("unknown launch option '{value}'")),
        }
    }
    if mode == Mode::Standalone && config.resizable && !window {
        return Err("--resizable requires --window".into());
    }
    if frame_limit.is_some() && !window {
        return Err("--frames requires --window".into());
    }
    config.validate()?;
    let options = window.then(|| WindowOptions {
        frame_limit,
        resizable: config.resizable,
        ..Default::default()
    });
    Ok((config, options))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_window_and_vm_share_resizable_setting() {
        let args = shlex::split("--window --resizable --allow-socket --width 180 --height 240 --heap-slots 4096 --no-audio").unwrap();
        let (config, window) = parse("game.jar", &args, Mode::Standalone).unwrap();
        assert!(window.unwrap().resizable);
        let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
        let mut vm = ferrume_jvm::interpreter::Vm::new(&mut loader);
        assert_eq!(config.install(&mut vm).unwrap().size(), (180, 240));
        let device = vm
            .native_state::<ferrume_midp::lcdui::DeviceProfile>()
            .unwrap();
        assert!(device.resizable && !device.audio);
        assert_eq!(vm.heap_capacity(), 4096);
        let permissions = vm
            .native_state::<ferrume_midp::gcf::NetworkPermissions>()
            .unwrap();
        assert!(!permissions.http && permissions.socket);
    }

    #[test]
    fn managed_settings_replay_as_a_standalone_command() {
        for grants in [
            "",
            "--allow-http",
            "--allow-socket",
            "--allow-http --allow-socket",
        ] {
            let args = shlex::split(&format!("app.Main --width 176 --height 220 --resizable --heap-slots 8192 --no-audio {grants}")).unwrap();
            let (config, window) = parse("Bob's game.jar", &args, Mode::Managed).unwrap();
            assert!(window.is_none());
            let copy = InstanceConfig::import(&config.export().unwrap()).unwrap();
            let command = shlex::split(&copy.command().unwrap()).unwrap();
            let (replay, window) = parse(&command[2], &command[3..], Mode::Standalone).unwrap();
            assert!(window.unwrap().resizable);
            assert_eq!(replay, config);
        }
    }

    #[test]
    fn rejects_invalid_flags_and_values() {
        for flags in [
            "--width -1",
            "--height 0",
            "--heap-slots",
            "--frames 3",
            "--resizable",
            "--allow-https",
        ] {
            assert!(parse("game.jar", &shlex::split(flags).unwrap(), Mode::Standalone).is_err());
        }
        assert!(parse("game.jar", &["--window".into()], Mode::Managed).is_err());
    }
}
