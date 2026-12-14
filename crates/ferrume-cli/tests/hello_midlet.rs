//! Tiêu chí nghiệm thu issue #6: **MIDlet Hello World chạy qua `ferrume-cli`
//! và in đúng log, không cần mở cửa sổ.**
//!
//! Không commit binary; hand-assemble class file (không cần javac/classlib).
//! MIDlet tối thiểu + native registry tối thiểu issue #6; **không** classlib
//! CLDC/MIDP đầy đủ (#7). `startApp`: `getstatic java/lang/System.out` +
//! `invokevirtual java/io/PrintStream.println("Hello World")`.

use std::io::{Cursor, Write};
use std::process::Command;

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const ACC_PUBLIC: u16 = 0x0001;
const ACC_SUPER: u16 = 0x0020;
const CLASS: u8 = 7;
const FIELDREF: u8 = 9;
const METHODREF: u8 = 10;
const STRING: u8 = 8;
const NAME_AND_TYPE: u8 = 12;

const ALOAD_0: u8 = 0x2a;
const INVOKESPECIAL: u8 = 0xb7;
const INVOKEVIRTUAL: u8 = 0xb6;
const GETSTATIC: u8 = 0xb2;
const LDC: u8 = 0x12;
const RETURN: u8 = 0xb1;

#[test]
fn explicit_rms_directory_is_used() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/hello-rms-{}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    let class = path.join("HelloMIDlet.class");
    std::fs::write(&class, emit_hello_midlet()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ferrume-cli"))
        .arg("run")
        .arg(class)
        .arg("--rms-dir")
        .arg(path.join("instance"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(path.join("instance/rms.lock").is_file());
    std::fs::remove_dir_all(path).unwrap();
}

fn utf8(cp: &mut Vec<u8>, s: &str) {
    cp.push(1);
    cp.extend_from_slice(&(s.len() as u16).to_be_bytes());
    cp.extend_from_slice(s.as_bytes());
}

fn method(out: &mut Vec<u8>, name: u16, desc: u16, code_attr: u16, code: &[u8], max_stack: u16) {
    out.extend_from_slice(&ACC_PUBLIC.to_be_bytes());
    out.extend_from_slice(&name.to_be_bytes());
    out.extend_from_slice(&desc.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // attributes
    out.extend_from_slice(&code_attr.to_be_bytes());
    let attr_len = 2 + 2 + 4 + code.len() as u32 + 2 + 2;
    out.extend_from_slice(&attr_len.to_be_bytes());
    out.extend_from_slice(&max_stack.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // max_locals
    out.extend_from_slice(&(code.len() as u32).to_be_bytes());
    out.extend_from_slice(code);
    out.extend_from_slice(&0u16.to_be_bytes()); // exception_table_length
    out.extend_from_slice(&0u16.to_be_bytes()); // code attributes
}

fn emit_hello_midlet() -> Vec<u8> {
    emit_midlet("Hello World", 0)
}

fn emit_midlet(message: &str, collections: usize) -> Vec<u8> {
    let mut cp = Vec::new();
    utf8(&mut cp, "HelloMIDlet"); // 1
    cp.push(CLASS);
    cp.extend_from_slice(&1u16.to_be_bytes()); // 2
    utf8(&mut cp, "javax/microedition/midlet/MIDlet"); // 3
    cp.push(CLASS);
    cp.extend_from_slice(&3u16.to_be_bytes()); // 4
    utf8(&mut cp, "<init>"); // 5
    utf8(&mut cp, "()V"); // 6
    cp.push(NAME_AND_TYPE);
    cp.extend_from_slice(&5u16.to_be_bytes());
    cp.extend_from_slice(&6u16.to_be_bytes()); // 7
    cp.push(METHODREF);
    cp.extend_from_slice(&4u16.to_be_bytes());
    cp.extend_from_slice(&7u16.to_be_bytes()); // 8 MIDlet.<init>
    utf8(&mut cp, "startApp"); // 9
    utf8(&mut cp, "Code"); // 10
    utf8(&mut cp, "java/lang/System"); // 11
    cp.push(CLASS);
    cp.extend_from_slice(&11u16.to_be_bytes()); // 12
    utf8(&mut cp, "out"); // 13
    utf8(&mut cp, "Ljava/io/PrintStream;"); // 14
    cp.push(NAME_AND_TYPE);
    cp.extend_from_slice(&13u16.to_be_bytes());
    cp.extend_from_slice(&14u16.to_be_bytes()); // 15
    cp.push(FIELDREF);
    cp.extend_from_slice(&12u16.to_be_bytes());
    cp.extend_from_slice(&15u16.to_be_bytes()); // 16 System.out
    utf8(&mut cp, message); // 17
    cp.push(STRING);
    cp.extend_from_slice(&17u16.to_be_bytes()); // 18
    utf8(&mut cp, "java/io/PrintStream"); // 19
    cp.push(CLASS);
    cp.extend_from_slice(&19u16.to_be_bytes()); // 20
    utf8(&mut cp, "println"); // 21
    utf8(&mut cp, "(Ljava/lang/String;)V"); // 22
    cp.push(NAME_AND_TYPE);
    cp.extend_from_slice(&21u16.to_be_bytes());
    cp.extend_from_slice(&22u16.to_be_bytes()); // 23
    cp.push(METHODREF);
    cp.extend_from_slice(&20u16.to_be_bytes());
    cp.extend_from_slice(&23u16.to_be_bytes()); // 24 PrintStream.println
    utf8(&mut cp, "pauseApp"); // 25
    utf8(&mut cp, "destroyApp"); // 26
    utf8(&mut cp, "(Z)V"); // 27
    utf8(&mut cp, "gc"); // 28
    cp.extend_from_slice(&[NAME_AND_TYPE, 0, 28, 0, 6]); // 29 gc()V
    cp.extend_from_slice(&[METHODREF, 0, 12, 0, 29]); // 30 System.gc
    let cp_count = 31u16;

    let mut out = Vec::new();
    out.extend_from_slice(&0xCAFE_BABEu32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&48u16.to_be_bytes());
    out.extend_from_slice(&cp_count.to_be_bytes());
    out.extend_from_slice(&cp);
    out.extend_from_slice(&(ACC_PUBLIC | ACC_SUPER).to_be_bytes());
    out.extend_from_slice(&2u16.to_be_bytes()); // this
    out.extend_from_slice(&4u16.to_be_bytes()); // super MIDlet
    out.extend_from_slice(&0u16.to_be_bytes()); // interfaces
    out.extend_from_slice(&0u16.to_be_bytes()); // fields
    out.extend_from_slice(&4u16.to_be_bytes()); // methods

    // <init>: aload_0; invokespecial MIDlet.<init>; return
    method(
        &mut out,
        5,
        6,
        10,
        &[ALOAD_0, INVOKESPECIAL, 0x00, 0x08, RETURN],
        1,
    );
    // startApp: request collections, then print the instance-specific message.
    let mut start = [0xb8, 0, 30].repeat(collections); // invokestatic System.gc
    start.extend_from_slice(&[GETSTATIC, 0, 16, LDC, 18, INVOKEVIRTUAL, 0, 24, RETURN]);
    method(&mut out, 9, 6, 10, &start, 2);
    // pauseApp: return
    method(&mut out, 25, 6, 10, &[RETURN], 1);
    // destroyApp(Z)V: return
    method(&mut out, 26, 27, 10, &[RETURN], 1);

    out.extend_from_slice(&0u16.to_be_bytes()); // class attributes
    out
}

#[test]
fn manager_cli_round_trips_and_replays_a_launch() {
    use std::process::Stdio;
    let dir = std::env::temp_dir().join(format!("ferrume_session_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hello world.class"), emit_hello_midlet()).unwrap();
    let exe = env!("CARGO_BIN_EXE_ferrume-cli");
    let mut child = Command::new(exe)
        .arg("manager")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            b"create 'hello world.class' HelloMIDlet --allow-http --width 176 --height 220 --heap-slots 8192 --no-audio --rms-dir 'saved games'
start 1
clone 1
start 2
pause 1
list
metrics 1
metrics 2
resume 1
stop 2
logs 2
logs 1
start 2
stop 2
export 1 'my settings.json'
import 'my settings.json'
command 3
quit\n",
        )
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("1 Paused") && stdout.contains("2 Running"),
        "{stdout}"
    );
    assert_eq!(stdout.matches("Hello World").count(), 3);
    assert!(stdout.contains("[1] cpu=0.00% heap="));
    assert!(stdout.contains("[2] cpu="));
    assert_eq!(stdout.matches(" slots gc=").count(), 2);
    assert_eq!(stdout.matches("/8192 slots").count(), 2);
    assert_eq!(stdout.matches(" fps=0.00 frames=0").count(), 2);
    assert!(stdout.contains("[2] Hello World\n[1] Hello World\n[1] Hello World\n"));
    let command = stdout
        .lines()
        .find(|s| s.starts_with("ferrume-cli run "))
        .unwrap();
    let args = shlex::split(command).unwrap();
    assert!(dir.join("saved games/rms.lock").is_file());
    assert!(dir.join("saved games/clone-1/rms.lock").is_file());
    assert!(args.windows(2).any(|a| a == ["--rms-dir", "saved games"]));
    assert!(args.iter().any(|arg| arg == "--allow-http"));
    assert!(!args.iter().any(|arg| arg == "--allow-socket"));
    let replay = Command::new(exe)
        .args(&args[1..])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(replay.status.success());
    assert_eq!(
        String::from_utf8_lossy(&replay.stdout).trim(),
        "Hello World"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn four_live_workers_keep_separate_metrics_and_logs_when_one_stops() {
    use ferrume_ui::manager::{InstanceConfig, Manager, State};
    let dir = std::env::temp_dir().join(format!("ferrume_four_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut manager = Manager::default();
    for id in 1..=4 {
        let path = dir.join(format!("guest-{id}.class"));
        std::fs::write(&path, emit_midlet(&format!("guest-{id}"), id)).unwrap();
        let mut config = InstanceConfig::new(path.to_str().unwrap().into(), None).unwrap();
        config.heap_slots = id * 4096;
        assert_eq!(manager.create(config).unwrap(), id);
        manager.start(id).unwrap();
    }
    assert!(manager.list().all(|(_, _, state)| *state == State::Running));
    for id in 1..=4 {
        let sample = manager.metrics(id).unwrap();
        assert!((0.0..=100.0).contains(&sample.cpu_percent));
        assert!(sample.stats.heap_live > 0);
        assert!(sample.stats.heap_live <= sample.stats.heap_capacity);
        assert_eq!(sample.stats.heap_capacity, id * 4096);
        assert_eq!(sample.stats.gc_count, id);
        assert_eq!(sample.stats.frames, 0);
        assert_eq!(sample.fps, 0.0);
        assert_eq!(manager.logs(id).unwrap(), format!("guest-{id}\n"));
    }
    manager.stop(2).unwrap();
    assert!(manager.metrics(2).is_err());
    assert!(manager.logs(5).is_err());
    assert!(manager.metrics(0).is_err());
    for id in [1, 3, 4] {
        manager.pause(id).unwrap();
        let paused = manager.metrics(id).unwrap();
        assert_eq!((paused.cpu_percent, paused.fps), (0.0, 0.0));
        manager.resume(id).unwrap();
        let resumed = manager.metrics(id).unwrap();
        assert_eq!(resumed.stats.gc_count, paused.stats.gc_count + id);
        assert_eq!(manager.logs(id).unwrap(), format!("guest-{id}\n").repeat(2));
    }
    assert_eq!(manager.logs(2).unwrap(), "guest-2\n");
    for (id, _, state) in manager.list() {
        assert_eq!(
            *state,
            if id == 2 {
                State::Stopped
            } else {
                State::Running
            }
        );
    }
    drop(manager);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manager_runs_independent_midlets_and_contains_start_failure() {
    use ferrume_ui::manager::{InstanceConfig, Manager, State};
    let dir = std::env::temp_dir().join(format!("ferrume_manager_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("HelloMIDlet.class"), emit_hello_midlet()).unwrap();
    let path = dir.to_str().unwrap().to_owned();
    let mut manager = Manager::default();
    let first = manager
        .create(InstanceConfig::new(path.clone(), None).unwrap())
        .unwrap();
    assert!(manager.pause(first).is_err());
    manager.start(first).unwrap();
    let second = manager.duplicate(first).unwrap();
    manager.start(second).unwrap();
    manager.pause(first).unwrap();
    let bad = manager
        .create(InstanceConfig::new(path, Some("Missing".into())).unwrap())
        .unwrap();
    assert!(manager.start(bad).is_err());
    let states: Vec<_> = manager.list().map(|(_, _, s)| s.clone()).collect();
    assert!(matches!(
        states.as_slice(),
        [State::Paused, State::Running, State::Failed(_)]
    ));
    manager.stop(second).unwrap();
    manager.resume(first).unwrap();
    manager.start(second).unwrap();
    manager.pause(second).unwrap();
    manager.stop(second).unwrap();
    manager.stop(first).unwrap();
    assert!(
        manager
            .list()
            .take(2)
            .all(|(_, _, state)| *state == State::Stopped)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn hello_world_midlet_runs_headless_and_prints_correct_log() {
    let dir = std::env::temp_dir().join("ferrume_cli_hello_midlet");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("HelloMIDlet.class"), emit_hello_midlet()).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ferrume-cli"))
        .arg("run")
        .arg(&dir)
        .arg("HelloMIDlet")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    // in đúng log; không sập; không mở cửa sổ.
    assert!(stdout.contains("Hello World"), "stdout={stdout}");
    assert_eq!(stdout.trim(), "Hello World");
    assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked"));
}

#[test]
fn hello_world_midlet_loads_jar_referenced_by_jad() {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ferrume_cli_jad_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    archive.start_file("HelloMIDlet.class", options).unwrap();
    archive.write_all(&emit_hello_midlet()).unwrap();
    archive.start_file("META-INF/MANIFEST.MF", options).unwrap();
    archive
        .write_all(
            b"MIDlet-Name: Manifest Name\r\nMIDlet-Version: 1.0\r\nMIDlet-1: Old, , missing.Old\r\n",
        )
        .unwrap();
    let jar = archive.finish().unwrap().into_inner();
    std::fs::write(dir.join("HelloMIDlet.jar"), jar).unwrap();
    std::fs::write(
        dir.join("HelloMIDlet.jad"),
        "MIDlet-Name: JAD Name\nMIDlet-Version: 2.0\nMIDlet-1: Hello, , HelloMIDlet\nMIDlet-Jar-URL: HelloMIDlet.jar\n",
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ferrume-cli"))
        .arg("run")
        .arg(dir.join("HelloMIDlet.jad"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "Hello World"
    );
}

#[test]
fn hello_world_midlet_uncaught_not_crash() {
    // sanity: CLI không panic với app lỗi; nhưng MIDlet chuẩn vẫn pass.
    let dir = std::env::temp_dir().join("ferrume_cli_hello_midlet_missing");
    std::fs::create_dir_all(&dir).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ferrume-cli"))
        .arg("run")
        .arg(&dir)
        .arg("Nope")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked"));
}
