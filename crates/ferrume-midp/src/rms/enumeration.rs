use super::*;
use ferrume_jvm::classloader::classgen::ACC_ABSTRACT;
use ferrume_jvm::interpreter::InvokeKindKind::Virtual;

const ENUM: &str = "javax/microedition/rms/RecordEnumeration";
const FILTER: &str = "javax/microedition/rms/RecordFilter";
const COMP: &str = "javax/microedition/rms/RecordComparator";
const INTERFACE: u16 = P | ACC_ABSTRACT | 0x0200;

pub(super) fn register(vm: &mut Vm<'_>) {
    register_type(
        vm,
        FILTER,
        "java/lang/Object",
        INTERFACE,
        &[],
        &[("matches", "([B)Z", exception, P | ACC_ABSTRACT)],
    );
    register_type(
        vm,
        COMP,
        "java/lang/Object",
        INTERFACE,
        &[("PRECEDES", -1), ("EQUIVALENT", 0), ("FOLLOWS", 1)],
        &[("compare", "([B[B)I", exception, P | ACC_ABSTRACT)],
    );
    let methods: &[Binding] = &[
        (
            "numRecords",
            "()I",
            |vm, a| Ok(Value::Int(cursor(vm, a)?.borrow().ids.len() as i32)),
            P,
        ),
        ("hasNextElement", "()Z", |vm, a| has(vm, a, true), P),
        ("hasPreviousElement", "()Z", |vm, a| has(vm, a, false), P),
        ("nextRecordId", "()I", |vm, a| step(vm, a, true, false), P),
        (
            "previousRecordId",
            "()I",
            |vm, a| step(vm, a, false, false),
            P,
        ),
        ("nextRecord", "()[B", |vm, a| step(vm, a, true, true), P),
        (
            "previousRecord",
            "()[B",
            |vm, a| step(vm, a, false, true),
            P,
        ),
        (
            "reset",
            "()V",
            |vm, a| {
                cursor(vm, a)?.borrow_mut().pos = None;
                Ok(Value::Null)
            },
            P,
        ),
        ("rebuild", "()V", |vm, a| build(vm, &a[0], false), P),
        (
            "keepUpdated",
            "(Z)V",
            |vm, a| {
                let keep = int(a, 1)? != 0;
                let c = raw(vm, &a[0])?;
                if keep {
                    build(vm, &a[0], true)?;
                }
                c.borrow_mut().live = keep;
                Ok(Value::Null)
            },
            P,
        ),
        (
            "isKeptUpdated",
            "()Z",
            |vm, a| Ok(Value::Int(raw(vm, &a[0])?.borrow().live as i32)),
            P,
        ),
        ("destroy", "()V", destroy, P),
    ];
    let declarations: Vec<Binding> = methods
        .iter()
        .map(|&(n, d, f, _)| (n, d, f, P | ACC_ABSTRACT))
        .collect();
    register_type(vm, ENUM, "java/lang/Object", INTERFACE, &[], &declarations);
    for &(name, desc, f, _) in methods {
        vm.register_native(ENUM, name, desc, f);
    }
}

#[derive(Default)]
struct Cursor {
    ids: Vec<i32>,
    pos: Option<usize>,
    live: bool,
    version: i32,
}
type Handle = Rc<RefCell<Cursor>>;

pub(super) fn create(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    key(vm, &a[0])?;
    let obj = vm.new_object(ENUM)?;
    vm.attach_native(
        reference(&obj)?,
        Rc::new(RefCell::new(Cursor {
            live: int(a, 3)? != 0,
            ..Default::default()
        })),
    );
    for (name, value) in ["$store", "$filter", "$compare"].into_iter().zip(a) {
        set_field(vm, &obj, name, value.clone());
    }
    vm.retain_external_root(&obj);
    let result = build(vm, &obj, false);
    vm.release_external_root(&obj);
    result.map(|_| obj)
}
fn destroy(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    *raw(vm, &a[0])?.borrow_mut() = Cursor::default();
    for name in ["$store", "$filter", "$compare"] {
        set_field(vm, &a[0], name, Value::Null);
    }
    Ok(Value::Null)
}
fn raw(vm: &mut Vm<'_>, obj: &Value) -> Result<Handle, InterpError> {
    if field(vm, obj, "$store") == Value::Null {
        return Err(java_error(vm, "java/lang/IllegalStateException"));
    }
    vm.native_object::<Handle>(reference(obj)?)
        .cloned()
        .ok_or_else(|| illegal(vm))
}
fn cursor(vm: &mut Vm<'_>, a: &[Value]) -> Result<Handle, InterpError> {
    let c = raw(vm, &a[0])?;
    if c.borrow().live {
        let name = key(vm, &field(vm, &a[0], "$store"))?;
        if state(vm).borrow().stores[&name].version != c.borrow().version {
            build(vm, &a[0], true)?;
        }
    }
    Ok(c)
}
fn build(vm: &mut Vm<'_>, obj: &Value, preserve: bool) -> NativeResult {
    let c = raw(vm, obj)?;
    let name = key(vm, &field(vm, obj, "$store"))?;
    // Release the state borrow before invoking arbitrary Java callbacks.
    let store = state(vm).borrow().stores[&name].clone();
    let filter = field(vm, obj, "$filter");
    let cmp = field(vm, obj, "$compare");
    let mut ids = Vec::new();
    for (&id, data) in &store.records {
        if filter != Value::Null {
            let arg = bytes(vm, data)?;
            if vm.invoke_virtual(
                FILTER,
                "matches",
                "([B)Z",
                filter.clone(),
                vec![arg],
                Virtual,
            )? == Value::Int(0)
            {
                continue;
            }
        }
        let (mut lo, mut hi) = (0, ids.len());
        if cmp != Value::Null {
            while lo < hi {
                let mid = (lo + hi) / 2;
                let args = vec![bytes(vm, data)?, bytes(vm, &store.records[&ids[mid]])?];
                let order =
                    vm.invoke_virtual(COMP, "compare", "([B[B)I", cmp.clone(), args, Virtual)?;
                if matches!(order,Value::Int(v) if v<0) {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
        } else {
            lo = hi;
        }
        ids.insert(lo, id);
    }
    let mut c = c.borrow_mut();
    c.pos = c
        .pos
        .filter(|_| preserve)
        .and_then(|p| ids.iter().position(|id| *id == c.ids[p]));
    c.ids = ids;
    c.version = store.version;
    Ok(Value::Null)
}
impl Cursor {
    fn index(&self, forward: bool) -> Option<usize> {
        let i = match (self.pos, forward) {
            (None, true) => 0,
            (None, false) => self.ids.len().checked_sub(1)?,
            (Some(i), true) => i + 1,
            (Some(i), false) => i.checked_sub(1)?,
        };
        (i < self.ids.len()).then_some(i)
    }
}
fn has(vm: &mut Vm<'_>, a: &[Value], forward: bool) -> NativeResult {
    Ok(Value::Int(
        cursor(vm, a)?.borrow().index(forward).is_some() as i32
    ))
}
fn step(vm: &mut Vm<'_>, a: &[Value], forward: bool, data: bool) -> NativeResult {
    let c = cursor(vm, a)?;
    let mut c = c.borrow_mut();
    let i = c.index(forward).ok_or_else(|| java_error(vm, INVALID))?;
    let id = Value::Int(c.ids[i]);
    let result = if data {
        get(vm, &[field(vm, &a[0], "$store"), id])?
    } else {
        id
    };
    c.pos = Some(i);
    Ok(result)
}
