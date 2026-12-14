//! Generic Connection Framework. The host grants network access per VM before launch.
use std::cell::RefCell;
use std::io::Read;
use std::rc::Rc;
use std::time::Duration;

use ferrume_jvm::classloader::classgen::*;
use ferrume_jvm::interpreter::{InterpError, InvokeKindKind, NativeFn, Value, Vm};
use ureq::http::{HeaderMap, HeaderName, HeaderValue, Method as Verb, Request, Response, Uri};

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
const OUT: &str = "ferrume/io/Output";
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
const WRITE: &[Method] = &[
    ("openOutputStream", "()Ljava/io/OutputStream;", output),
    (
        "openDataOutputStream",
        "()Ljava/io/DataOutputStream;",
        data_output,
    ),
];
const METADATA: &[Method] = &[
    ("getLength", "()J", length),
    ("getType", "()Ljava/lang/String;", content_type),
    ("getEncoding", "()Ljava/lang/String;", encoding),
];
const HTTP_METHODS: &[Method] = &[
    ("setRequestMethod", "(Ljava/lang/String;)V", set_method),
    ("getRequestMethod", "()Ljava/lang/String;", get_method),
    (
        "setRequestProperty",
        "(Ljava/lang/String;Ljava/lang/String;)V",
        set_property,
    ),
    (
        "getRequestProperty",
        "(Ljava/lang/String;)Ljava/lang/String;",
        get_property,
    ),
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
    let mut fields = constants
        .iter()
        .map(|&(name, value)| ClassField {
            name: name.into(),
            descriptor: "I".into(),
            access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
            constant_value: Some(ConstantValue::Int(value)),
        })
        .collect::<Vec<_>>();
    if name == HTTP {
        fields.extend(["GET", "HEAD", "POST"].map(|method| ClassField {
            name: method.into(),
            descriptor: "Ljava/lang/String;".into(),
            access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
            constant_value: Some(ConstantValue::String(method.into())),
        }));
    }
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
        (OUTPUT, &[CONNECTION][..], WRITE),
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
            (
                "openOutputStream",
                "(Ljava/lang/String;)Ljava/io/OutputStream;",
                direct_output,
            ),
            (
                "openDataOutputStream",
                "(Ljava/lang/String;)Ljava/io/DataOutputStream;",
                direct_data_output,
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
        &[COMMON, READ, WRITE, METADATA, HTTP_METHODS].concat(),
        &[],
    );
    declare(
        vm,
        OUT,
        "java/io/OutputStream",
        &[],
        CLASS,
        &[
            ("write", "(I)V", write),
            ("flush", "()V", flush),
            ("close", "()V", close_output),
        ],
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
    method: Verb,
    headers: HeaderMap,
    body: Vec<u8>,
    sent: bool,
    response: Option<Response<ureq::Body>>,
}

impl Http {
    fn response(&mut self, vm: &mut Vm<'_>) -> Result<&mut Response<ureq::Body>, InterpError> {
        if self.response.is_none() {
            if self.sent {
                return Err(io_error(vm));
            }
            self.sent = true;
            let agent = ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(TIMEOUT))
                .max_redirects(0)
                .http_status_as_error(false)
                .build()
                .new_agent();
            let mut request = Request::new(std::mem::take(&mut self.body));
            *request.uri_mut() = self.uri.clone();
            *request.method_mut() = self.method.clone();
            *request.headers_mut() = self.headers.clone();
            self.response = Some(agent.run(request).map_err(|_| io_error(vm))?);
        }
        self.response.as_mut().ok_or_else(|| io_error(vm))
    }
}

struct Connection {
    http: Http,
    mode: i32,
    input_opened: bool,
    output_opened: bool,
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
            method: Verb::GET,
            headers: HeaderMap::new(),
            body: Vec::new(),
            sent: false,
            response: None,
        },
        mode,
        input_opened: false,
        output_opened: false,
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
fn open_output(vm: &mut Vm<'_>, shared: Shared) -> NativeResult {
    {
        let mut c = shared.borrow_mut();
        if c.mode & 2 == 0 || c.output_opened || c.http.sent {
            return Err(io_error(vm));
        }
        c.output_opened = true;
        c.http.method = Verb::POST;
    }
    attach(vm, OUT, shared)
}
fn output(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    open_output(vm, shared)
}
fn direct_output(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connect(vm, &args[0], 2)?;
    open_output(vm, shared)
}
fn data_output(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let stream = output(vm, args)?;
    wrap(
        vm,
        "java/io/DataOutputStream",
        "(Ljava/io/OutputStream;)V",
        stream,
    )
}
fn direct_data_output(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let stream = direct_output(vm, args)?;
    wrap(
        vm,
        "java/io/DataOutputStream",
        "(Ljava/io/OutputStream;)V",
        stream,
    )
}
fn write(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    let mut c = shared.borrow_mut();
    let byte = args[1].as_int().map_err(|_| illegal(vm))? as u8;
    if c.http.sent || c.http.body.len() >= vm.heap_capacity() {
        return Err(io_error(vm));
    }
    c.http.body.push(byte);
    Ok(Value::Null)
}
fn flush(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    connection(vm, args)?.borrow_mut().http.response(vm)?;
    Ok(Value::Null)
}
fn close_output(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let Some(shared) = handle(vm, args).and_then(Handle::take) else {
        return Ok(Value::Null);
    };
    shared.borrow_mut().http.response(vm)?;
    Ok(Value::Null)
}
fn set_method(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    let mut c = shared.borrow_mut();
    if c.http.sent || c.output_opened {
        return Err(io_error(vm));
    }
    c.http.method = match read_string(vm, &args[1])?.as_str() {
        "GET" => Verb::GET,
        "HEAD" => Verb::HEAD,
        "POST" => Verb::POST,
        _ => return Err(io_error(vm)),
    };
    Ok(Value::Null)
}
fn get_method(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    string(vm, Some(shared.borrow().http.method.as_str()))
}
fn set_property(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    let mut c = shared.borrow_mut();
    let key: HeaderName = read_string(vm, &args[1])?
        .parse()
        .map_err(|_| illegal(vm))?;
    let value: HeaderValue = read_string(vm, &args[2])?
        .parse()
        .map_err(|_| illegal(vm))?;
    if c.http.sent
        || matches!(
            key.as_str(),
            "content-length" | "transfer-encoding" | "host"
        )
    {
        return Err(io_error(vm));
    }
    c.http.headers.insert(key, value);
    Ok(Value::Null)
}
fn get_property(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let shared = connection(vm, args)?;
    let key = read_string(vm, &args[1])?;
    string(
        vm,
        shared
            .borrow()
            .http
            .headers
            .get(key)
            .and_then(|v| v.to_str().ok()),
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
