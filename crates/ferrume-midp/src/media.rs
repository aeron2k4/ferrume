use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ferrume_audio::AudioFormat;
use ferrume_jvm::classloader::classgen::{
    self, ACC_ABSTRACT, ACC_INTERFACE, ACC_NATIVE, ACC_PUBLIC, ACC_STATIC, ACC_SUPER, ClassField,
    ClassMethod,
};
use ferrume_jvm::interpreter::error::InterpError;
use ferrume_jvm::interpreter::heap::HeapEntry;
use ferrume_jvm::interpreter::{InvokeKindKind, Value, Vm};

const MANAGER: &str = "javax/microedition/media/Manager";
const PLAYER: &str = "javax/microedition/media/Player";
const PLAYER_IMPL: &str = "ferrume/midp/media/PlayerImpl";
const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;

static NEXT_PLAYER_ID: AtomicU64 = AtomicU64::new(1);

type NativeResult = Result<Value, InterpError>;

pub(super) fn register(vm: &mut Vm<'_>) {
    let manager_methods = [native_method(
        "createPlayer",
        "(Ljava/io/InputStream;Ljava/lang/String;)Ljavax/microedition/media/Player;",
        ACC_PUBLIC | ACC_STATIC,
    )];
    let manager = classgen::emit_native_class(MANAGER, Some("java/lang/Object"), &manager_methods);

    let interface_methods = [
        abstract_method("start", "()V"),
        abstract_method("stop", "()V"),
        abstract_method("close", "()V"),
    ];
    let player = classgen::emit_class_with_methods(
        PLAYER,
        Some("java/lang/Object"),
        ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT,
        &[],
        &interface_methods,
    );

    let fields = [ClassField {
        name: "sourceId".to_owned(),
        descriptor: "J".to_owned(),
        access_flags: 0x0002,
        constant_value: None,
    }];
    let implementation_methods = [
        native_method("start", "()V", ACC_PUBLIC),
        native_method("stop", "()V", ACC_PUBLIC),
        native_method("close", "()V", ACC_PUBLIC),
    ];
    let implementation = classgen::emit_class_with_methods_and_interfaces(
        PLAYER_IMPL,
        Some("java/lang/Object"),
        ACC_PUBLIC | ACC_SUPER,
        &[PLAYER],
        &fields,
        &implementation_methods,
    );

    let loader = vm.loader_mut();
    loader.insert_system_class(MANAGER, manager);
    loader.insert_system_class(PLAYER, player);
    loader.insert_system_class(PLAYER_IMPL, implementation);

    vm.register_native(
        MANAGER,
        "createPlayer",
        "(Ljava/io/InputStream;Ljava/lang/String;)Ljavax/microedition/media/Player;",
        create_player,
    );
    vm.register_native(PLAYER_IMPL, "start", "()V", player_start);
    vm.register_native(PLAYER_IMPL, "stop", "()V", player_stop);
    vm.register_native(PLAYER_IMPL, "close", "()V", player_close);
}

fn native_method(name: &str, descriptor: &str, flags: u16) -> ClassMethod {
    ClassMethod {
        name: name.to_owned(),
        descriptor: descriptor.to_owned(),
        access_flags: flags | ACC_NATIVE,
        code: None,
    }
}

fn abstract_method(name: &str, descriptor: &str) -> ClassMethod {
    ClassMethod {
        name: name.to_owned(),
        descriptor: descriptor.to_owned(),
        access_flags: ACC_PUBLIC | ACC_ABSTRACT,
        code: None,
    }
}

fn create_player(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let stream = args
        .first()
        .cloned()
        .ok_or_else(|| malformed("Manager.createPlayer missing InputStream"))?;
    let mime = args
        .get(1)
        .ok_or_else(|| malformed("Manager.createPlayer missing content type"))?;
    if stream == Value::Null {
        return Err(InterpError::Java(
            vm.new_java_exception("java/lang/NullPointerException", None),
        ));
    }
    let format = match read_string(vm, mime)?.to_ascii_lowercase().as_str() {
        "audio/midi" | "audio/x-midi" | "audio/mid" => AudioFormat::Midi,
        "audio/wav" | "audio/x-wav" | "audio/vnd.wave" => AudioFormat::Wav,
        _ => return Err(io_exception(vm, "unsupported audio content type")),
    };

    let mut data = Vec::with_capacity(4096);
    loop {
        if data.len() >= MAX_SOURCE_BYTES {
            return Err(io_exception(vm, "audio source exceeds size limit"));
        }
        let value = vm.invoke_virtual(
            "java/io/InputStream",
            "read",
            "()I",
            stream.clone(),
            Vec::new(),
            InvokeKindKind::Virtual,
        )?;
        let byte = value.as_int().map_err(malformed)?;
        if byte < 0 {
            break;
        }
        data.push(byte as u8);
    }
    if data.is_empty() {
        return Err(io_exception(vm, "empty audio source"));
    }

    let player = vm.new_object(PLAYER_IMPL)?;
    let player_ref = reference(&player)?;
    let id = NEXT_PLAYER_ID.fetch_add(1, Ordering::Relaxed);
    match vm.heap_mut().get_mut(player_ref) {
        Some(HeapEntry::Object(object)) => {
            object
                .fields
                .insert("sourceId".to_owned(), Value::Long(id as i64));
        }
        _ => return Err(malformed("Player allocation returned non-object")),
    }
    vm.set_audio_source(id, format, Arc::from(data));
    Ok(player)
}

fn player_start(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    if vm
        .native_state::<crate::lcdui::DeviceProfile>()
        .is_some_and(|profile| !profile.audio)
    {
        return Ok(Value::Null);
    }
    let player = args
        .first()
        .ok_or_else(|| malformed("Player.start missing receiver"))?;
    let id = field(vm, player, "sourceId")?
        .as_long()
        .map_err(malformed)? as u64;
    let (format, data) = vm.audio_source(id).ok_or_else(|| {
        InterpError::Java(vm.new_java_exception(
            "java/lang/IllegalStateException",
            Some("audio source is closed".to_owned()),
        ))
    })?;
    let mixer = match vm.audio_mixer().cloned() {
        Some(mixer) => mixer,
        None => {
            return Err(InterpError::Java(vm.new_java_exception(
                "java/lang/IllegalStateException",
                Some("audio mixer is not configured".to_owned()),
            )));
        }
    };
    let _ = mixer.try_play(id, format, data);
    Ok(Value::Null)
}

fn player_stop(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let player = args
        .first()
        .ok_or_else(|| malformed("Player.stop missing receiver"))?;
    let id = field(vm, player, "sourceId")?
        .as_long()
        .map_err(malformed)? as u64;
    if let Some(mixer) = vm.audio_mixer() {
        let _ = mixer.try_stop(id);
    }
    Ok(Value::Null)
}

fn player_close(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    player_stop(vm, args)?;
    let player = args
        .first()
        .ok_or_else(|| malformed("Player.close missing receiver"))?;
    let id = field(vm, player, "sourceId")?
        .as_long()
        .map_err(malformed)? as u64;
    vm.remove_audio_source(id);
    Ok(Value::Null)
}

pub(super) fn read_string(vm: &Vm<'_>, value: &Value) -> Result<String, InterpError> {
    let reference = reference(value)?;
    match vm.heap().get(reference) {
        Some(HeapEntry::String(value)) => Ok(value.clone()),
        Some(HeapEntry::Object(object)) if object.class_name == "java/lang/String" => {
            match object.fields.get("value") {
                Some(Value::Reference(array)) => match vm.heap().get(*array) {
                    Some(HeapEntry::Array(array)) => {
                        let chars = array
                            .elements
                            .iter()
                            .map(|value| {
                                value.as_int().map(|value| value as u16).map_err(malformed)
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        Ok(String::from_utf16_lossy(&chars))
                    }
                    _ => Err(malformed("String value field is not an array")),
                },
                _ => Ok(String::new()),
            }
        }
        _ => Err(malformed("expected java/lang/String")),
    }
}

fn field(vm: &Vm<'_>, object: &Value, name: &str) -> Result<Value, InterpError> {
    let reference = reference(object)?;
    match vm.heap().get(reference) {
        Some(HeapEntry::Object(object)) => object
            .fields
            .get(name)
            .cloned()
            .ok_or_else(|| malformed(format!("missing Player field {name}"))),
        _ => Err(malformed("expected Player object")),
    }
}

fn reference(value: &Value) -> Result<ferrume_jvm::interpreter::value::ObjRef, InterpError> {
    value
        .as_reference()
        .map_err(malformed)?
        .ok_or(InterpError::NullReference { pc: 0 })
}

fn io_exception(vm: &mut Vm<'_>, message: &str) -> InterpError {
    InterpError::Java(vm.new_java_exception("java/io/IOException", Some(message.to_owned())))
}

fn malformed(message: impl Into<String>) -> InterpError {
    InterpError::Malformed {
        message: message.into(),
    }
}
