//! CLI test: `ferrume-cli classfile` đọc class file mẫu thật + in cấu trúc;
//! file hỏng/magic sai → thoát khác 0, không panic.

use std::io::Write;
use std::process::Command;

const SAMPLE_CLASS_HEX: &str = include_str!("../../ferrume-jvm/tests/sample_class.hex.txt");

fn hex_decode(hex: &str) -> Vec<u8> {
    let hex: Vec<u8> = hex.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    hex.as_chunks::<2>()
        .0
        .iter()
        .map(|p| {
            let hi = (p[0] as char).to_digit(16).unwrap() as u8;
            let lo = (p[1] as char).to_digit(16).unwrap() as u8;
            (hi << 4) | lo
        })
        .collect()
}

fn write_temp_class(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let dir = std::env::temp_dir();
    let path = dir.join(name);
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(bytes).unwrap();
    path
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ferrume-cli"))
}

#[test]
fn classfile_prints_structure_of_real_class() {
    let path = write_temp_class("ferrume_cli_sample.class", &hex_decode(SAMPLE_CLASS_HEX));
    let output = cli().arg("classfile").arg(&path).output().unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("0xCAFEBABE"), "magic printed");
    assert!(stdout.contains("major_version"), "version printed");
    assert!(
        stdout.contains("constant_pool_count"),
        "constant pool printed"
    );
    assert!(
        stdout.contains("CONSTANT_Class"),
        "constant pool entries printed"
    );
    assert!(stdout.contains("this_class"), "this_class printed");
    assert!(stdout.contains("fields_count"), "fields printed");
    assert!(stdout.contains("methods_count"), "methods printed");
    assert!(stdout.contains("attributes_count"), "attributes printed");
    assert!(stdout.contains("Sample"), "class name printed");
    // method 'add' + descriptor
    assert!(stdout.contains("add"), "method add printed");
    assert!(stdout.contains("(II)I"), "method descriptor printed");
    // StackMap giữ
    assert!(stdout.contains("StackMapTable"), "StackMap kept printed");
}

#[test]
fn classfile_bad_magic_fails_without_panic() {
    let mut bytes = hex_decode(SAMPLE_CLASS_HEX);
    bytes[0] = 0x00;
    let path = write_temp_class("ferrume_cli_bad_magic.class", &bytes);
    let output = cli().arg("classfile").arg(&path).output().unwrap();
    assert!(!output.status.success(), "bad magic must fail");
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("panicked"),
        "no panic"
    );
}

#[test]
fn classfile_truncated_fails_without_panic() {
    let bytes = hex_decode(SAMPLE_CLASS_HEX);
    let path = write_temp_class("ferrume_cli_truncated.class", &bytes[..bytes.len() / 2]);
    let output = cli().arg("classfile").arg(&path).output().unwrap();
    assert!(!output.status.success(), "truncated must fail");
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("panicked"),
        "no panic"
    );
}

#[test]
fn missing_file_fails_without_panic() {
    let output = cli()
        .arg("classfile")
        .arg("/nonexistent/nope.class")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("panicked"),
        "no panic"
    );
}

#[test]
fn no_args_shows_usage() {
    let output = cli().output().unwrap();
    assert!(!output.status.success());
}
