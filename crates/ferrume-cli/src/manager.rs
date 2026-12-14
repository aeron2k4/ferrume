use ferrume_ui::manager::{InstanceConfig, Manager};
use std::io::{self, IsTerminal, Write};

const HELP: &str = "Manager reads one command per line. Quote paths with spaces.
  create PATH [CLASS] [--width N] [--height N] [--heap-slots N] [--no-audio] [--rms-dir DIR]
         [--resizable] [--allow-http] [--allow-socket]   create a stopped instance and print its ID
  list                  show IDs, states and applications
  start ID | pause ID | resume ID | stop ID
  logs ID               show recent console output for one instance
  metrics ID            sample CPU, heap slots, GC and FPS since start/resume/last query
  clone ID              copy settings into a new stopped instance
  export ID FILE        write versioned JSON
  import FILE           load JSON into a new stopped instance
  command ID            print equivalent POSIX shell command
  help | quit           EOF also stops all instances";

pub fn run(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        if args.len() == 1 && matches!(args[0].as_str(), "-h" | "--help" | "help") {
            println!("{HELP}");
            return Ok(());
        }
        return Err(HELP.into());
    }
    let input = io::stdin();
    let interactive = input.is_terminal();
    if interactive {
        println!("{HELP}");
    }
    let mut manager = Manager::default();
    let mut failed = false;
    let mut line = String::new();
    loop {
        if interactive {
            print!("manager> ");
        }
        io::stdout().flush().map_err(|e| e.to_string())?;
        line.clear();
        if input.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            break;
        }
        match execute(&mut manager, &line) {
            Ok(true) => break,
            Ok(false) => (),
            Err(error) => {
                eprintln!("manager: {error}");
                failed = true;
            }
        }
    }
    if failed && !interactive {
        return Err("one or more manager commands failed".into());
    }
    Ok(())
}

fn id(value: &str) -> Result<usize, String> {
    value
        .parse()
        .map_err(|_| format!("invalid instance ID {value}"))
}

fn execute(manager: &mut Manager, line: &str) -> Result<bool, String> {
    let words = shlex::split(line).ok_or("invalid quoting")?;
    let args: Vec<_> = words.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => (),
        ["quit"] => return Ok(true),
        ["help"] => println!("{HELP}"),
        ["list"] => {
            for (id, config, state) in manager.list() {
                println!("{id} {state:?} {}", config.command()?);
            }
        }
        ["create", path, ..] => {
            let (config, _) =
                crate::launch::parse(path, &words[2..], crate::launch::Mode::Managed)?;
            println!("created {}", manager.create(config)?);
        }
        ["clone", value] => println!("created {}", manager.duplicate(id(value)?)?),
        ["start", value] => manager.start(id(value)?)?,
        ["pause", value] => manager.pause(id(value)?)?,
        ["resume", value] => manager.resume(id(value)?)?,
        ["stop", value] => manager.stop(id(value)?)?,
        ["metrics", value] => {
            let id = id(value)?;
            let metrics = manager.metrics(id)?;
            let stats = metrics.stats;
            println!(
                "[{id}] cpu={:.2}% heap={}/{} slots gc={} swept={} fps={:.2} frames={}",
                metrics.cpu_percent,
                stats.heap_live,
                stats.heap_capacity,
                stats.gc_count,
                stats.swept_total,
                metrics.fps,
                stats.frames
            );
        }
        ["logs", value] => {
            let id = id(value)?;
            for line in manager.logs(id)?.lines() {
                println!("[{id}] {line}");
            }
        }
        ["command", value] => println!("{}", manager.config(id(value)?)?.command()?),
        ["export", value, file] => {
            let json = manager.config(id(value)?)?.export()?;
            std::fs::write(file, json).map_err(|e| format!("{file}: {e}"))?;
        }
        ["import", file] => {
            let json = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            println!(
                "created {}",
                manager.create(InstanceConfig::import(&json)?)?
            );
        }
        _ => return Err("invalid command or arguments, type help".into()),
    }
    Ok(false)
}
