use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use ferrume_jvm::classloader::ClassLoader;
use ferrume_jvm::interpreter::{HeapEntry, InvokeKindKind, Value, Vm};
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
fn socket_requires_its_own_grant_and_supports_half_close() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("socket://{}", listener.local_addr().unwrap());
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    ferrume_jvm::interpreter::native::register_minimal_natives(&mut vm);
    gcf::register(&mut vm);
    let open = |vm: &mut Vm<'_>| {
        let name = Value::Reference(vm.heap_mut().alloc_string(url.clone()).unwrap());
        vm.invoke_static(
            "javax/microedition/io/Connector",
            "open",
            "(Ljava/lang/String;)Ljavax/microedition/io/Connection;",
            vec![name],
        )
    };
    vm.set_native_state(NetworkPermissions {
        http: true,
        socket: false,
    });
    let Err(ferrume_jvm::interpreter::InterpError::Java(Value::Reference(id))) = open(&mut vm)
    else {
        panic!("expected Java denial")
    };
    assert!(
        matches!(vm.heap().get(id),Some(HeapEntry::Object(o)) if o.class_name == "java/lang/SecurityException")
    );
    vm.set_native_state(NetworkPermissions {
        http: false,
        socket: true,
    });
    let socket = open(&mut vm).unwrap();
    let (mut peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut call = |class, obj: &Value, method, desc, args| {
        vm.invoke_virtual(
            class,
            method,
            desc,
            obj.clone(),
            args,
            InvokeKindKind::Virtual,
        )
        .unwrap()
    };
    let class = "javax/microedition/io/SocketConnection";
    let out = call(
        class,
        &socket,
        "openOutputStream",
        "()Ljava/io/OutputStream;",
        vec![],
    );
    let input = call(
        class,
        &socket,
        "openDataInputStream",
        "()Ljava/io/DataInputStream;",
        vec![],
    );
    call(class, &socket, "close", "()V", vec![]);
    call(
        "java/io/OutputStream",
        &out,
        "write",
        "(I)V",
        vec![Value::Int(255)],
    );
    call("java/io/OutputStream", &out, "close", "()V", vec![]);
    let mut bytes = Vec::new();
    peer.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, [255]);
    peer.write_all(b"A").unwrap();
    drop(peer);
    for expected in [65, -1] {
        assert_eq!(
            call("java/io/InputStream", &input, "read", "()I", vec![]),
            Value::Int(expected)
        );
    }
    call("java/io/DataInputStream", &input, "close", "()V", vec![]);
    assert!(matches!(
        vm.invoke_virtual(
            "java/io/DataInputStream",
            "read",
            "()I",
            input,
            vec![],
            InvokeKindKind::Virtual
        ),
        Err(ferrume_jvm::interpreter::InterpError::Java(_))
    ));
}

#[test]
fn output_stream_sends_post_once_on_close() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/upload", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&stream);
        let mut lines = reader.by_ref().lines();
        assert_eq!(lines.next().unwrap().unwrap(), "POST /upload HTTP/1.1");
        while !lines.next().unwrap().unwrap().is_empty() {}
        let mut body = [0; 2];
        reader.read_exact(&mut body).unwrap();
        assert_eq!(&body, b"hi");
        stream
            .write_all(b"HTTP/1.1 204 No Content\r\n\r\n")
            .unwrap();
    });
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    ferrume_jvm::interpreter::native::register_minimal_natives(&mut vm);
    gcf::register(&mut vm);
    vm.set_native_state(NetworkPermissions {
        http: true,
        socket: false,
    });
    let name = Value::Reference(vm.heap_mut().alloc_string(url).unwrap());
    let out = vm
        .invoke_static(
            "javax/microedition/io/Connector",
            "openOutputStream",
            "(Ljava/lang/String;)Ljava/io/OutputStream;",
            vec![name],
        )
        .unwrap();
    for byte in b"hi" {
        vm.invoke_virtual(
            "java/io/OutputStream",
            "write",
            "(I)V",
            out.clone(),
            vec![Value::Int((*byte).into())],
            InvokeKindKind::Virtual,
        )
        .unwrap();
    }
    for _ in 0..2 {
        vm.invoke_virtual(
            "java/io/OutputStream",
            "close",
            "()V",
            out.clone(),
            vec![],
            InvokeKindKind::Virtual,
        )
        .unwrap();
    }
    server.join().unwrap();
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
