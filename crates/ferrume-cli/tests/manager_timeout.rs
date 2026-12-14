use ferrume_jvm::{classloader::ClassLoader, interpreter::Vm};
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn looping_callbacks_fail_locally_and_shutdown_joins_workers() {
    if let Err(error) = Command::new("javac").arg("-version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        eprintln!("javac unavailable; skipping MIDlet callback test");
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../target/manager-timeout-{}",
        std::process::id()
    ));
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    ferrume_jvm::interpreter::native::register_minimal_natives(&mut vm);
    ferrume_midp::lcdui::register(&mut vm).unwrap();
    for name in [
        "midlet/MIDlet",
        "lcdui/Display",
        "lcdui/Displayable",
        "lcdui/Canvas",
        "lcdui/Graphics",
    ] {
        let class = format!("javax/microedition/{name}");
        let path = dir.join(format!("sdk/{class}.class"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vm.loader_mut().system_class_bytes(&class).unwrap()).unwrap();
    }
    fs::create_dir_all(dir.join("apps")).unwrap();
    fs::write(
        dir.join("Apps.java"),
        r#"
import javax.microedition.midlet.MIDlet;
import javax.microedition.lcdui.*;
class Healthy extends MIDlet {
    public void startApp() {}
    public void pauseApp() {}
    public void destroyApp(boolean force) {}
}
class StartLoop extends Healthy {
    public void startApp() { while (true) {} }
}
class PaintLoop extends Healthy {
    public void startApp() { Display.getDisplay(this).setCurrent(new BadCanvas()); }
}
class BadCanvas extends Canvas {
    protected void paint(Graphics g) { while (true) {} }
}
class DestroyLoop extends Healthy {
    public void destroyApp(boolean force) { while (true) {} }
}
"#,
    )
    .unwrap();
    assert!(
        Command::new("javac")
            .current_dir(&dir)
            .args([
                "--release",
                "8",
                "-classpath",
                "sdk",
                "-d",
                "apps",
                "Apps.java"
            ])
            .status()
            .unwrap()
            .success()
    );

    // A broken dispatch guard must fail the test without hanging the test runner.
    let mut child = Command::new(env!("CARGO_BIN_EXE_ferrume-cli"))
        .current_dir(&dir)
        .arg("manager")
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
            b"create apps Healthy
start 1
create apps StartLoop
start 2
create apps PaintLoop
start 3
create apps DestroyLoop
start 4
stop 4
pause 1
list
resume 1
start 4
list
quit\n",
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("manager blocked on a looping callback");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    fs::remove_dir_all(dir).unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    for id in 2..=4 {
        assert!(
            stdout
                .lines()
                .any(|line| line.starts_with(&format!("{id} Failed"))
                    && line.contains("Java execution timed out")),
            "{stdout}"
        );
    }
    for state in ["1 Paused", "1 Running", "4 Running"] {
        assert!(stdout.contains(state), "{stdout}");
    }
}
