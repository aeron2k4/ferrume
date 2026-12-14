use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use ferrume_jvm::classloader::ClassLoader;
use ferrume_jvm::interpreter::{HeapEntry, Value, Vm};
use ferrume_midp::gcf::{self, NetworkPermissions};
use ferrume_midp::{MidletDescriptor, MidletManager};

fn compile(port: u16) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/network-{}", std::process::id()));
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    ferrume_jvm::interpreter::native::register_minimal_natives(&mut vm);
    gcf::register(&mut vm);
    drop(vm);
    for class in [
        "midlet/MIDlet",
        "io/Connector",
        "io/Connection",
        "io/InputConnection",
        "io/OutputConnection",
        "io/StreamConnection",
        "io/ContentConnection",
        "io/HttpConnection",
    ] {
        let name = format!("javax/microedition/{class}");
        let file = dir.join(format!("{name}.class"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, loader.system_class_bytes(&name).unwrap()).unwrap();
    }
    let source = include_str!("../../../samples/network/NetworkDemo.java")
        .replace(":8080", &format!(":{port}"));
    fs::write(dir.join("NetworkDemo.java"), source).unwrap();
    assert!(
        Command::new("javac")
            .current_dir(&dir)
            .args([
                "--release",
                "8",
                "-Xlint:-options",
                "-d",
                ".",
                "NetworkDemo.java"
            ])
            .status()
            .unwrap()
            .success()
    );
    fs::read(dir.join("sample/NetworkDemo.class")).unwrap()
}

fn run(bytes: &[u8], permissions: Option<NetworkPermissions>) -> Value {
    let mut loader = ClassLoader::with_bundled_system_lib();
    loader.insert_system_class("sample/NetworkDemo", bytes.to_vec());
    let mut vm = Vm::new(&mut loader);
    if let Some(grants) = permissions {
        vm.set_native_state(grants);
    }
    let mut manager =
        MidletManager::new(MidletDescriptor::for_class("sample.NetworkDemo").unwrap());
    manager.start(&mut vm).unwrap();
    let id = manager.instance().unwrap().as_reference().unwrap().unwrap();
    let Some(HeapEntry::Object(object)) = vm.heap().get(id) else {
        panic!()
    };
    let result = object.fields["result"].clone();
    manager.destroy(&mut vm, true).unwrap();
    result
}

#[test]
fn http_access_is_per_vm() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bytes = compile(listener.local_addr().unwrap().port());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut lines = BufReader::new(&stream).lines();
        assert_eq!(lines.next().unwrap().unwrap(), "GET /demo HTTP/1.1");
        while !lines.next().unwrap().unwrap().is_empty() {}
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK")
            .unwrap();
    });
    assert_eq!(
        run(
            &bytes,
            Some(NetworkPermissions {
                http: true,
                socket: false
            })
        ),
        Value::Int(0x4f4b)
    );
    server.join().unwrap();
    assert_eq!(run(&bytes, None), Value::Int(-1));
    assert_eq!(
        run(
            &bytes,
            Some(NetworkPermissions {
                http: false,
                socket: true
            })
        ),
        Value::Int(-1)
    );
}
