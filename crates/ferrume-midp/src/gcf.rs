//! Generic Connection Framework. The host grants network access per VM before launch.
use std::cell::RefCell;
use std::io::Read;
use std::rc::Rc;
use std::time::Duration;

use ferrume_jvm::classloader::classgen::*;
use ferrume_jvm::interpreter::{InterpError, InvokeKindKind, NativeFn, Value, Vm};
use ureq::http::{Response, Uri};

use crate::media::read_string;

/// No network access unless explicitly enabled by the host.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct NetworkPermissions {
    pub http: bool,
    pub socket: bool,
}

const CONNECTOR: &str = "javax/microedition/io/Connector";
const CONNECTION: &str = "javax/microedition/io/Connection";
const INPUT: &str = "javax/microedition/io/InputConnection";
const OUTPUT: &str = "javax/microedition/io/OutputConnection";
const STREAM: &str = "javax/microedition/io/StreamConnection";
const CONTENT: &str = "javax/microedition/io/ContentConnection";
const HTTP: &str = "javax/microedition/io/HttpConnection";
const HTTP_IMPL: &str = "ferrume/io/Http";
const IN: &str = "ferrume/io/Input";
const TIMEOUT: Duration = Duration::from_secs(10);
type NativeResult = Result<Value, InterpError>;
type Method = (&'static str, &'static str, NativeFn);

const COMMON: &[Method] = &[("close", "()V", close)];
const READ: &[Method] = &[
    ("openInputStream", "()Ljava/io/InputStream;", input),
    (
        "openDataInputStream",
        "()Ljava/io/DataInputStream;",
        data_input,
    ),
];
const METADATA: &[Method] = &[
    ("getLength", "()J", length),
    ("getType", "()Ljava/lang/String;", content_type),
    ("getEncoding", "()Ljava/lang/String;", encoding),
];
const HTTP_METHODS: &[Method] = &[
    ("getResponseCode", "()I", status),
    ("getResponseMessage", "()Ljava/lang/String;", message),
    (
        "getHeaderField",
        "(Ljava/lang/String;)Ljava/lang/String;",
        header,
    ),
    ("getURL", "()Ljava/lang/String;", url),
];

fn declare(
    vm: &mut Vm<'_>,
    name: &str,
    parent: &str,
    interfaces: &[&str],
    flags: u16,
    methods: &[Method],
    constants: &[(&str, i32)],
) {
    let abstract_type = flags & ACC_INTERFACE != 0;
    let method_flags = ACC_PUBLIC
        | if abstract_type {
            ACC_ABSTRACT
        } else if name == CONNECTOR {
            ACC_NATIVE | ACC_STATIC
        } else {
            ACC_NATIVE
        };
    let methods = methods
        .iter()
        .map(|&(method, descriptor, native)| {
            if !abstract_type {
                vm.register_native(name, method, descriptor, native);
            }
            ClassMethod {
                name: method.into(),
                descriptor: descriptor.into(),
                access_flags: method_flags,
                code: None,
            }
        })
        .collect::<Vec<_>>();
    let fields = constants
        .iter()
        .map(|&(name, value)| ClassField {
            name: name.into(),
            descriptor: "I".into(),
            access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
            constant_value: Some(ConstantValue::Int(value)),
        })
        .collect::<Vec<_>>();
    let bytes = emit_class_with_methods_and_interfaces(
        name,
        Some(parent),
        ACC_PUBLIC | flags,
        interfaces,
        &fields,
        &methods,
    );
    vm.loader_mut().insert_system_class(name, bytes);
}

/// Install the Java API. `MidletManager::start` calls this automatically.
pub fn register(vm: &mut Vm<'_>) {
    const OBJECT: &str = "java/lang/Object";
    const CLASS: u16 = ACC_SUPER | ACC_FINAL;
    for (name, parents, methods) in [
        (CONNECTION, &[][..], COMMON),
        (INPUT, &[CONNECTION][..], READ),
        (OUTPUT, &[CONNECTION][..], &[]),
        (STREAM, &[INPUT, OUTPUT][..], &[]),
        (CONTENT, &[STREAM][..], METADATA),
        (HTTP, &[CONTENT][..], HTTP_METHODS),
    ] {
        let constants = if name == HTTP {
            &[("HTTP_OK", 200)][..]
        } else {
            &[]
        };
        declare(
            vm,
            name,
            OBJECT,
            parents,
            ACC_INTERFACE | ACC_ABSTRACT,
            methods,
            constants,
        );
    }
    declare(
        vm,
        CONNECTOR,
        OBJECT,
        &[],
        CLASS,
        &[
            (
                "open",
                "(Ljava/lang/String;)Ljavax/microedition/io/Connection;",
                open,
            ),
            (
                "open",
                "(Ljava/lang/String;I)Ljavax/microedition/io/Connection;",
                open,
            ),
            (
                "open",
                "(Ljava/lang/String;IZ)Ljavax/microedition/io/Connection;",
                open,
            ),
            (
                "openInputStream",
                "(Ljava/lang/String;)Ljava/io/InputStream;",
                direct_input,
            ),
            (
                "openDataInputStream",
                "(Ljava/lang/String;)Ljava/io/DataInputStream;",
                direct_data_input,
            ),
        ],
        &[("READ", 1), ("WRITE", 2), ("READ_WRITE", 3)],
    );
    declare(
        vm,
        HTTP_IMPL,
        OBJECT,
        &[HTTP],
        CLASS,
        &[COMMON, READ, METADATA, HTTP_METHODS].concat(),
        &[],
    );
    declare(
        vm,
        IN,
        "java/io/InputStream",
        &[],
        CLASS,
        &[("read", "()I", read), ("close", "()V", close)],
        &[],
    );
}

struct Http {
    uri: Uri,
    response: Option<Response<ureq::Body>>,
}

impl Http {
    fn response(&mut self, vm: &mut Vm<'_>) -> Result<&mut Response<ureq::Body>, InterpError> {
        if self.response.is_none() {
            let agent = ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(TIMEOUT))
                .max_redirects(0)
                .http_status_as_error(false)
                .build()
                .new_agent();
            self.response = Some(
                agent
                    .get(self.uri.clone())
                    .call()
                    .map_err(|_| io_error(vm))?,
            );
        }
        self.response.as_mut().ok_or_else(|| io_error(vm))
    }
}

struct Connection {
    http: Http,
    mode: i32,
    input_opened: bool,
}

// Each Java handle owns one share. Closing the connection leaves its streams usable.
type Shared = Rc<RefCell<Connection>>;
type Handle = RefCell<Option<Shared>>;

fn exception(vm: &mut Vm<'_>, class: &str) -> InterpError {
    InterpError::Java(vm.new_java_exception(class, None))
}
fn io_error(vm: &mut Vm<'_>) -> InterpError {
    exception(vm, "java/io/IOException")
}
fn illegal(vm: &mut Vm<'_>) -> InterpError {
    exception(vm, "java/lang/IllegalArgumentException")
}
fn string(vm: &mut Vm<'_>, text: Option<&str>) -> NativeResult {
    match text {
        Some(text) => Ok(Value::Reference(vm.heap_mut().alloc_string(text.into())?)),
        None => Ok(Value::Null),
    }
}
fn attach(vm: &mut Vm<'_>, class: &str, connection: Shared) -> NativeResult {
    let object = vm.new_object(class)?;
    let id = object
        .as_reference()
        .ok()
        .flatten()
        .ok_or_else(|| io_error(vm))?;
    vm.attach_native(id, RefCell::new(Some(connection)));
    Ok(object)
}
fn handle<'a>(vm: &'a Vm<'_>, args: &[Value]) -> Option<&'a Handle> {
    vm.native_object(args.first()?.as_reference().ok()??)
}
fn connection(vm: &mut Vm<'_>, args: &[Value]) -> Result<Shared, InterpError> {
    handle(vm, args)
        .and_then(|h| h.borrow().clone())
        .ok_or_else(|| io_error(vm))
}
fn close(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    if let Some(h) = handle(vm, args) {
        h.take();
    }
    Ok(Value::Null)
}
fn connect(vm: &mut Vm<'_>, name: &Value, mode: i32) -> Result<Shared, InterpError> {
    let name = read_string(vm, name).map_err(|_| illegal(vm))?;
    if !(1..=3).contains(&mode) {
        return Err(illegal(vm));
    }
    let uri: Uri = name.parse().map_err(|_| illegal(vm))?;
    let permissions = vm
        .native_state::<NetworkPermissions>()
        .copied()
        .unwrap_or_default();
    match uri.scheme_str() {
        Some("http") if permissions.http => (),
        Some("http") => return Err(exception(vm, "java/lang/SecurityException")),
        Some(_) => return Err(io_error(vm)),
        None => return Err(illegal(vm)),
    }
    if uri.host().is_none_or(str::is_empty) {
        return Err(illegal(vm));
    }
    Ok(Rc::new(RefCell::new(Connection {
        http: Http {
            uri,
            response: None,
        },
        mode,
        input_opened: false,
    })))
}
fn open(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let mode = args.get(1).and_then(|v| v.as_int().ok()).unwrap_or(3);
    let shared = connect(vm, &args[0], mode)?;
    attach(vm, HTTP_IMPL, shared)
}
fn open_input(vm: &mut Vm<'_>, shared: Shared) -> NativeResult {
    {
        let mut c = shared.borrow_mut();
        if c.mode & 1 == 0 || c.input_opened {
            return Err(io_error(vm));
        }
        c.http.response(vm)?;
        c.input_opened = true;
    }
    attach(vm, IN, shared)
}
fn input(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    open_input(vm, shared)
}
fn direct_input(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connect(vm, &args[0], 1)?;
    open_input(vm, shared)
}
fn wrap(vm: &mut Vm<'_>, class: &str, signature: &str, stream: Value) -> NativeResult {
    vm.retain_external_root(&stream);
    let result = vm.new_object(class);
    vm.release_external_root(&stream);
    let wrapper = result?;
    vm.invoke_virtual(
        class,
        "<init>",
        signature,
        wrapper.clone(),
        vec![stream],
        InvokeKindKind::Special,
    )?;
    Ok(wrapper)
}
fn data_input(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let stream = input(vm, args)?;
    wrap(
        vm,
        "java/io/DataInputStream",
        "(Ljava/io/InputStream;)V",
        stream,
    )
}
fn direct_data_input(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let stream = direct_input(vm, args)?;
    wrap(
        vm,
        "java/io/DataInputStream",
        "(Ljava/io/InputStream;)V",
        stream,
    )
}
fn read(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    let mut c = shared.borrow_mut();
    let mut byte = [0];
    let count = c
        .http
        .response(vm)?
        .body_mut()
        .as_reader()
        .read(&mut byte)
        .map_err(|_| io_error(vm))?;
    Ok(Value::Int(if count == 0 { -1 } else { byte[0].into() }))
}
fn status(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    Ok(Value::Int(
        shared
            .borrow_mut()
            .http
            .response(vm)?
            .status()
            .as_u16()
            .into(),
    ))
}
fn message(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    let status = shared.borrow_mut().http.response(vm)?.status();
    string(vm, status.canonical_reason())
}
fn url(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    string(vm, Some(&shared.borrow().http.uri.to_string()))
}
fn response_header(vm: &mut Vm<'_>, args: &[Value], key: &str) -> NativeResult {
    let shared = connection(vm, args)?;
    let mut c = shared.borrow_mut();
    let value = c
        .http
        .response(vm)?
        .headers()
        .get(key)
        .and_then(|h| h.to_str().ok());
    string(vm, value)
}
fn header(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    response_header(vm, args, &read_string(vm, &args[1])?)
}
fn content_type(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    response_header(vm, args, "content-type")
}
fn encoding(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    response_header(vm, args, "content-encoding")
}
fn length(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    let length = shared
        .borrow_mut()
        .http
        .response(vm)?
        .headers()
        .get("content-length")
        .and_then(|h| h.to_str().ok()?.parse().ok())
        .unwrap_or(-1);
    Ok(Value::Long(length))
}
