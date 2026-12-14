//! MIDP record stores scoped to a single running suite.
mod enumeration;
mod storage;

use crate::lcdui::*;
use ferrume_jvm::classloader::classgen::{ACC_PUBLIC as P, ACC_STATIC, ACC_SUPER};
use ferrume_jvm::interpreter::{ArrayKind, HeapEntry, InterpError, Value, Vm};
use std::{cell::RefCell, collections::BTreeMap, path::Path, rc::Rc};
use storage::{Directory, LIMIT, Store};

const RS: &str = "javax/microedition/rms/RecordStore";
const ERROR: &str = "javax/microedition/rms/RecordStoreException";
const MISSING: &str = "javax/microedition/rms/RecordStoreNotFoundException";
const CLOSED: &str = "javax/microedition/rms/RecordStoreNotOpenException";
const FULL: &str = "javax/microedition/rms/RecordStoreFullException";
const INVALID: &str = "javax/microedition/rms/InvalidRecordIDException";

#[derive(Default)]
struct State {
    dir: Option<Directory>,
    stores: BTreeMap<String, Store>,
    open: BTreeMap<String, (Value, usize)>,
}
type Runtime = Rc<RefCell<State>>;

/// Install the generated RMS classes and select storage before loading Java code.
pub fn register(vm: &mut Vm<'_>, directory: Option<&Path>) -> std::io::Result<()> {
    let dir = directory.map(Directory::open).transpose()?;
    reset(vm);
    vm.set_native_state(Rc::new(RefCell::new(State {
        dir,
        ..Default::default()
    })));
    for name in [ERROR, MISSING, CLOSED, FULL, INVALID] {
        register_type(
            vm,
            name,
            if name == ERROR {
                "java/lang/Exception"
            } else {
                ERROR
            },
            P | ACC_SUPER,
            &[],
            &[
                ("<init>", "()V", exception, P),
                ("<init>", "(Ljava/lang/String;)V", exception, P),
            ],
        );
    }
    enumeration::register(vm);
    const S: u16 = P | ACC_STATIC;
    register_class(
        vm,
        RS,
        &[("AUTHMODE_PRIVATE", 0), ("AUTHMODE_ANY", 1)],
        &[
            (
                "openRecordStore",
                "(Ljava/lang/String;Z)Ljavax/microedition/rms/RecordStore;",
                open,
                S,
            ),
            (
                "openRecordStore",
                "(Ljava/lang/String;ZIZ)Ljavax/microedition/rms/RecordStore;",
                open,
                S,
            ),
            ("listRecordStores", "()[Ljava/lang/String;", list, S),
            (
                "deleteRecordStore",
                "(Ljava/lang/String;)V",
                delete_store,
                S,
            ),
            ("closeRecordStore", "()V", close, P),
            (
                "enumerateRecords",
                "(Ljavax/microedition/rms/RecordFilter;Ljavax/microedition/rms/RecordComparator;Z)Ljavax/microedition/rms/RecordEnumeration;",
                enumeration::create,
                P,
            ),
            ("getName", "()Ljava/lang/String;", name, P),
            (
                "getNumRecords",
                "()I",
                |vm, a| read(vm, a, |s| Value::Int(s.records.len() as i32)),
                P,
            ),
            (
                "getNextRecordID",
                "()I",
                |vm, a| read(vm, a, |s| Value::Int(s.next)),
                P,
            ),
            (
                "getVersion",
                "()I",
                |vm, a| read(vm, a, |s| Value::Int(s.version)),
                P,
            ),
            (
                "getLastModified",
                "()J",
                |vm, a| read(vm, a, |s| Value::Long(s.modified)),
                P,
            ),
            (
                "getSize",
                "()I",
                |vm, a| read(vm, a, |s| Value::Int(s.size() as i32)),
                P,
            ),
            (
                "getSizeAvailable",
                "()I",
                |vm, a| read(vm, a, |s| Value::Int((LIMIT - s.size()) as i32)),
                P,
            ),
            (
                "getRecordSize",
                "(I)I",
                |vm, a| Ok(Value::Int(record(vm, a)?.len() as i32)),
                P,
            ),
            ("getRecord", "(I)[B", get, P),
            ("getRecord", "(I[BI)I", get, P),
            ("addRecord", "([BII)I", change, P),
            ("setRecord", "(I[BII)V", change, P),
            ("deleteRecord", "(I)V", change, P),
        ],
    );
    Ok(())
}

// Allocate through the class loader so catch(RecordStoreException) also
// matches subclasses the application has never referenced directly.
fn java_error(vm: &mut Vm<'_>, class: &str) -> InterpError {
    match vm.new_object(class) {
        Ok(object) => InterpError::Java(object),
        Err(error) => error,
    }
}

fn exception(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    if let Some(msg) = a.get(1) {
        set_field(vm, &a[0], "message", msg.clone());
    }
    Ok(Value::Null)
}

pub(crate) fn reset(vm: &mut Vm<'_>) {
    if let Some(state) = vm.native_state::<Runtime>().cloned() {
        for (object, _) in state.take().open.into_values() {
            vm.release_external_root(&object);
        }
    }
}
fn state(vm: &Vm<'_>) -> Runtime {
    vm.native_state::<Runtime>()
        .expect("registered RMS")
        .clone()
}
fn checked(vm: &mut Vm<'_>, value: &Value) -> Result<String, InterpError> {
    let name = string(vm, value)?;
    if !(1..=32).contains(&name.encode_utf16().count()) {
        return Err(illegal(vm));
    }
    Ok(name)
}
fn open(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let key = checked(vm, &a[0])?;
    if a.len() > 2 && !(0..=1).contains(&int(a, 2)?) {
        return Err(illegal(vm));
    }
    let runtime = state(vm);
    let mut s = runtime.borrow_mut();
    if let Some((obj, n)) = s.open.get_mut(&key) {
        *n += 1;
        return Ok(obj.clone());
    }
    if !s.stores.contains_key(&key) {
        let existing = match &s.dir {
            Some(dir) => dir.load(&key).map_err(|_| java_error(vm, ERROR))?,
            None => None,
        };
        let store = match existing {
            Some(store) => store,
            None if int(a, 1)? == 0 => return Err(java_error(vm, MISSING)),
            None => {
                let store = Store::default();
                if let Some(dir) = &s.dir {
                    dir.save(&key, &store).map_err(|_| java_error(vm, ERROR))?;
                }
                store
            }
        };
        s.stores.insert(key.clone(), store);
    }
    let obj = vm.new_object(RS)?;
    vm.attach_native(reference(&obj)?, key.clone());
    vm.retain_external_root(&obj);
    s.open.insert(key, (obj.clone(), 1));
    Ok(obj)
}
fn key(vm: &mut Vm<'_>, obj: &Value) -> Result<String, InterpError> {
    let name = vm
        .native_object::<String>(reference(obj)?)
        .cloned()
        .ok_or_else(|| java_error(vm, CLOSED))?;
    if state(vm).borrow().open.get(&name).map(|v| &v.0) != Some(obj) {
        return Err(java_error(vm, CLOSED));
    }
    Ok(name)
}
fn name(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let text = key(vm, &a[0])?;
    Ok(Value::Reference(vm.heap_mut().alloc_string(text)?))
}
fn close(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let key = key(vm, &a[0])?;
    let runtime = state(vm);
    let mut s = runtime.borrow_mut();
    let (_, count) = s.open.get_mut(&key).unwrap();
    *count -= 1;
    if *count == 0 {
        s.open.remove(&key);
        vm.release_external_root(&a[0]);
        if s.dir.is_some() {
            s.stores.remove(&key);
        }
    }
    Ok(Value::Null)
}
fn delete_store(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let key = checked(vm, &a[0])?;
    let runtime = state(vm);
    let mut s = runtime.borrow_mut();
    if s.open.contains_key(&key) {
        return Err(java_error(vm, ERROR));
    }
    if let Some(dir) = &s.dir {
        dir.delete(&key).map_err(|e| {
            java_error(
                vm,
                if e.kind() == std::io::ErrorKind::NotFound {
                    MISSING
                } else {
                    ERROR
                },
            )
        })?;
    } else if s.stores.remove(&key).is_none() {
        return Err(java_error(vm, MISSING));
    }
    Ok(Value::Null)
}
fn list(vm: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    let runtime = state(vm);
    let s = runtime.borrow();
    let mut names = match &s.dir {
        Some(d) => d.names().map_err(|_| java_error(vm, ERROR))?,
        None => s.stores.keys().cloned().collect(),
    };
    if names.is_empty() {
        return Ok(Value::Null);
    }
    names.sort();
    let elements = names
        .into_iter()
        .map(|n| vm.heap_mut().alloc_string(n).map(Value::Reference))
        .collect::<Result<_, _>>()?;
    Ok(Value::Reference(vm.heap_mut().alloc_array(
        ArrayKind::Reference,
        Some("java/lang/String".into()),
        elements,
    )?))
}
fn read(vm: &mut Vm<'_>, a: &[Value], f: impl FnOnce(&Store) -> Value) -> NativeResult {
    let key = key(vm, &a[0])?;
    Ok(f(&state(vm).borrow().stores[&key]))
}
fn record(vm: &mut Vm<'_>, a: &[Value]) -> Result<Vec<u8>, InterpError> {
    let key = key(vm, &a[0])?;
    state(vm).borrow().stores[&key]
        .records
        .get(&int(a, 1)?)
        .cloned()
        .ok_or_else(|| java_error(vm, INVALID))
}
fn bytes(vm: &mut Vm<'_>, data: &[u8]) -> NativeResult {
    let values = data.iter().map(|&v| Value::Int(v as i8 as i32)).collect();
    Ok(Value::Reference(vm.heap_mut().alloc_array(
        ArrayKind::Byte,
        None,
        values,
    )?))
}
fn get(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let data = record(vm, a)?;
    if a.len() == 2 {
        return if data.is_empty() {
            Ok(Value::Null)
        } else {
            bytes(vm, &data)
        };
    }
    let size = array(vm, &a[2], ArrayKind::Byte)?.len();
    let slice = range(vm, size, int(a, 3)?, data.len() as i32, false)?;
    if let Some(HeapEntry::Array(dst)) = vm.heap_mut().get_mut(reference(&a[2])?) {
        for (v, &b) in dst.elements[slice].iter_mut().zip(&data) {
            *v = Value::Int(b as i8 as i32);
        }
    }
    Ok(Value::Int(data.len() as i32))
}
fn change(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let key = key(vm, &a[0])?;
    let runtime = state(vm);
    let mut s = runtime.borrow_mut();
    let mut store = s.stores[&key].clone();
    let add = a.len() == 4;
    let id = if add {
        let id = store.next;
        store.next = id.checked_add(1).ok_or_else(|| java_error(vm, FULL))?;
        id
    } else {
        int(a, 1)?
    };
    if !add && store.records.remove(&id).is_none() {
        return Err(java_error(vm, INVALID));
    }
    if a.len() > 2 {
        let i = a.len() - 3;
        let len = int(a, i + 2)?;
        let data = if len == 0 && a[i] == Value::Null {
            Vec::new()
        } else {
            let raw = array(vm, &a[i], ArrayKind::Byte)?;
            let slice = range(vm, raw.len(), int(a, i + 1)?, len, false)?;
            raw[slice].iter().map(|&v| v as u8).collect()
        };
        store.records.insert(id, data);
    }
    if store.size() > LIMIT {
        return Err(java_error(vm, FULL));
    }
    store.version = store.version.wrapping_add(1);
    store.modified = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    if let Some(dir) = &s.dir {
        dir.save(&key, &store).map_err(|_| java_error(vm, ERROR))?;
    }
    s.stores.insert(key, store);
    Ok(if add { Value::Int(id) } else { Value::Null })
}
