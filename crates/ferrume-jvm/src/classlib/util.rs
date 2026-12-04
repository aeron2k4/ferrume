//! `java.util` CLDC 1.1 subset (issue #7).
//!
//! Clean-room Rust from the public CLDC 1.1 / MIDP 2.0 API shape; no Java
//! source copied. All method bodies are native Rust. `Timer` retains the full
//! MIDP 2.0 scheduling signature set and validates arguments but performs **no
//! scheduling**: no background scheduler exists (issue #9 out of scope). See
//! `classlib/mod.rs` for the full VM-exception contract.

use crate::classloader::classgen::{
    ACC_ABSTRACT, ACC_NATIVE, ACC_PROTECTED, ACC_PUBLIC, ACC_SUPER, ClassField, ClassMethod,
    emit_class_with_methods, emit_class_with_methods_and_interfaces, emit_interface,
};
use crate::interpreter::heap::{ArrayKind, HeapEntry};
use crate::interpreter::{InterpError, Value, Vm};

use super::{
    EMPTY_STACK, ILLEGAL_ARGUMENT, ILLEGAL_STATE, INDEX_OUT_OF_BOUNDS, NO_SUCH_ELEMENT,
    NativeResult, OBJECT, alloc_string, get_int, get_long, int_arg, java_equals, long_arg,
    receiver, reference_arg, set_field, throw_java,
};

pub(crate) const VECTOR: &str = "java/util/Vector";
pub(crate) const STACK: &str = "java/util/Stack";
pub(crate) const HASHTABLE: &str = "java/util/Hashtable";
pub(crate) const RANDOM: &str = "java/util/Random";
pub(crate) const DATE: &str = "java/util/Date";
pub(crate) const TIMER: &str = "java/util/Timer";
pub(crate) const TIMER_TASK: &str = "java/util/TimerTask";
pub(crate) const ENUMERATION: &str = "java/util/Enumeration";
const ENUMERATION_IMPL: &str = "java/util/EnumerationImpl";

pub(crate) const CLASS_NAMES: &[&str] = &[
    VECTOR,
    STACK,
    HASHTABLE,
    RANDOM,
    DATE,
    TIMER,
    TIMER_TASK,
    ENUMERATION,
    ENUMERATION_IMPL,
];

// ---------------------------------------------------------------------------
// class-file emission helpers
// ---------------------------------------------------------------------------

fn native(name: &str, descriptor: &str, access_flags: u16) -> ClassMethod {
    ClassMethod {
        name: name.into(),
        descriptor: descriptor.into(),
        access_flags: access_flags | ACC_NATIVE,
        code: None,
    }
}

fn abstract_method(name: &str, descriptor: &str) -> ClassMethod {
    ClassMethod {
        name: name.into(),
        descriptor: descriptor.into(),
        access_flags: ACC_PUBLIC | ACC_ABSTRACT,
        code: None,
    }
}

fn field(name: &str, descriptor: &str) -> ClassField {
    ClassField {
        name: name.into(),
        descriptor: descriptor.into(),
        access_flags: 0,
        constant_value: None,
    }
}

// ---------------------------------------------------------------------------
// emission
// ---------------------------------------------------------------------------

fn emit_vector() -> Vec<u8> {
    emit_class_with_methods(
        VECTOR,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER,
        &[
            field("elementData", "[Ljava/lang/Object;"),
            field("elementCount", "I"),
            field("capacityIncrement", "I"),
        ],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("<init>", "(I)V", ACC_PUBLIC),
            native("<init>", "(II)V", ACC_PUBLIC),
            native("addElement", "(Ljava/lang/Object;)V", ACC_PUBLIC),
            native("capacity", "()I", ACC_PUBLIC),
            native("contains", "(Ljava/lang/Object;)Z", ACC_PUBLIC),
            native("copyInto", "([Ljava/lang/Object;)V", ACC_PUBLIC),
            native("elementAt", "(I)Ljava/lang/Object;", ACC_PUBLIC),
            native("elements", "()Ljava/util/Enumeration;", ACC_PUBLIC),
            native("ensureCapacity", "(I)V", ACC_PUBLIC),
            native("firstElement", "()Ljava/lang/Object;", ACC_PUBLIC),
            native("indexOf", "(Ljava/lang/Object;)I", ACC_PUBLIC),
            native("indexOf", "(Ljava/lang/Object;I)I", ACC_PUBLIC),
            native("insertElementAt", "(Ljava/lang/Object;I)V", ACC_PUBLIC),
            native("isEmpty", "()Z", ACC_PUBLIC),
            native("lastElement", "()Ljava/lang/Object;", ACC_PUBLIC),
            native("lastIndexOf", "(Ljava/lang/Object;)I", ACC_PUBLIC),
            native("lastIndexOf", "(Ljava/lang/Object;I)I", ACC_PUBLIC),
            native("removeAllElements", "()V", ACC_PUBLIC),
            native("removeElement", "(Ljava/lang/Object;)Z", ACC_PUBLIC),
            native("removeElementAt", "(I)V", ACC_PUBLIC),
            native("setElementAt", "(Ljava/lang/Object;I)V", ACC_PUBLIC),
            native("setSize", "(I)V", ACC_PUBLIC),
            native("size", "()I", ACC_PUBLIC),
            native("trimToSize", "()V", ACC_PUBLIC),
        ],
    )
}

fn emit_stack() -> Vec<u8> {
    emit_class_with_methods(
        STACK,
        Some(VECTOR),
        ACC_PUBLIC | ACC_SUPER,
        &[],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("empty", "()Z", ACC_PUBLIC),
            native("peek", "()Ljava/lang/Object;", ACC_PUBLIC),
            native("pop", "()Ljava/lang/Object;", ACC_PUBLIC),
            native("push", "(Ljava/lang/Object;)Ljava/lang/Object;", ACC_PUBLIC),
            native("search", "(Ljava/lang/Object;)I", ACC_PUBLIC),
        ],
    )
}

fn emit_hashtable() -> Vec<u8> {
    emit_class_with_methods(
        HASHTABLE,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER,
        &[
            field("keys", "[Ljava/lang/Object;"),
            field("values", "[Ljava/lang/Object;"),
        ],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("<init>", "(I)V", ACC_PUBLIC),
            native("clear", "()V", ACC_PUBLIC),
            native("contains", "(Ljava/lang/Object;)Z", ACC_PUBLIC),
            native("containsKey", "(Ljava/lang/Object;)Z", ACC_PUBLIC),
            native("elements", "()Ljava/util/Enumeration;", ACC_PUBLIC),
            native("get", "(Ljava/lang/Object;)Ljava/lang/Object;", ACC_PUBLIC),
            native("isEmpty", "()Z", ACC_PUBLIC),
            native("keys", "()Ljava/util/Enumeration;", ACC_PUBLIC),
            native(
                "put",
                "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
                ACC_PUBLIC,
            ),
            native(
                "remove",
                "(Ljava/lang/Object;)Ljava/lang/Object;",
                ACC_PUBLIC,
            ),
            native("size", "()I", ACC_PUBLIC),
        ],
    )
}

fn emit_random() -> Vec<u8> {
    emit_class_with_methods(
        RANDOM,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER,
        &[field("seed", "J")],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("<init>", "(J)V", ACC_PUBLIC),
            native("nextBoolean", "()Z", ACC_PUBLIC),
            native("nextBytes", "([B)V", ACC_PUBLIC),
            native("nextDouble", "()D", ACC_PUBLIC),
            native("nextFloat", "()F", ACC_PUBLIC),
            native("nextInt", "()I", ACC_PUBLIC),
            native("nextInt", "(I)I", ACC_PUBLIC),
            native("nextLong", "()J", ACC_PUBLIC),
            native("setSeed", "(J)V", ACC_PUBLIC),
        ],
    )
}

fn emit_date() -> Vec<u8> {
    emit_class_with_methods(
        DATE,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER,
        &[field("time", "J")],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("<init>", "(J)V", ACC_PUBLIC),
            native("equals", "(Ljava/lang/Object;)Z", ACC_PUBLIC),
            native("getTime", "()J", ACC_PUBLIC),
            native("hashCode", "()I", ACC_PUBLIC),
            native("setTime", "(J)V", ACC_PUBLIC),
            native("toString", "()Ljava/lang/String;", ACC_PUBLIC),
        ],
    )
}

fn emit_timer() -> Vec<u8> {
    emit_class_with_methods(
        TIMER,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER,
        &[field("cancelled", "Z")],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("cancel", "()V", ACC_PUBLIC),
            native("schedule", "(Ljava/util/TimerTask;J)V", ACC_PUBLIC),
            native("schedule", "(Ljava/util/TimerTask;JJ)V", ACC_PUBLIC),
            native(
                "schedule",
                "(Ljava/util/TimerTask;Ljava/util/Date;)V",
                ACC_PUBLIC,
            ),
            native(
                "schedule",
                "(Ljava/util/TimerTask;Ljava/util/Date;J)V",
                ACC_PUBLIC,
            ),
            native(
                "scheduleAtFixedRate",
                "(Ljava/util/TimerTask;JJ)V",
                ACC_PUBLIC,
            ),
            native(
                "scheduleAtFixedRate",
                "(Ljava/util/TimerTask;Ljava/util/Date;J)V",
                ACC_PUBLIC,
            ),
        ],
    )
}

fn emit_timer_task() -> Vec<u8> {
    emit_class_with_methods_and_interfaces(
        TIMER_TASK,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER | ACC_ABSTRACT,
        &["java/lang/Runnable"],
        &[field("cancelled", "Z"), field("lastExecutionTime", "J")],
        &[
            native("<init>", "()V", ACC_PROTECTED),
            abstract_method("run", "()V"),
            native("cancel", "()Z", ACC_PUBLIC),
            native("scheduledExecutionTime", "()J", ACC_PUBLIC),
        ],
    )
}

fn emit_enumeration_interface() -> Vec<u8> {
    emit_interface(
        ENUMERATION,
        &[],
        &[
            native("hasMoreElements", "()Z", ACC_PUBLIC),
            native("nextElement", "()Ljava/lang/Object;", ACC_PUBLIC),
        ],
    )
}

fn emit_enumeration_impl() -> Vec<u8> {
    emit_class_with_methods_and_interfaces(
        ENUMERATION_IMPL,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER,
        &[ENUMERATION],
        &[field("array", "[Ljava/lang/Object;"), field("index", "I")],
        &[
            native("<init>", "([Ljava/lang/Object;)V", ACC_PUBLIC),
            native("hasMoreElements", "()Z", ACC_PUBLIC),
            native("nextElement", "()Ljava/lang/Object;", ACC_PUBLIC),
        ],
    )
}

pub(crate) fn system_class(name: &str) -> Option<Vec<u8>> {
    match name {
        VECTOR => Some(emit_vector()),
        STACK => Some(emit_stack()),
        HASHTABLE => Some(emit_hashtable()),
        RANDOM => Some(emit_random()),
        DATE => Some(emit_date()),
        TIMER => Some(emit_timer()),
        TIMER_TASK => Some(emit_timer_task()),
        ENUMERATION => Some(emit_enumeration_interface()),
        ENUMERATION_IMPL => Some(emit_enumeration_impl()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// registration
// ---------------------------------------------------------------------------

pub(crate) fn register(vm: &mut Vm<'_>) {
    // Vector
    vm.register_native(VECTOR, "<init>", "()V", vector_init_default);
    vm.register_native(VECTOR, "<init>", "(I)V", vector_init_capacity);
    vm.register_native(VECTOR, "<init>", "(II)V", vector_init_capacity_increment);
    vm.register_native(
        VECTOR,
        "addElement",
        "(Ljava/lang/Object;)V",
        vector_add_element,
    );
    vm.register_native(VECTOR, "capacity", "()I", vector_capacity);
    vm.register_native(VECTOR, "contains", "(Ljava/lang/Object;)Z", vector_contains);
    vm.register_native(
        VECTOR,
        "copyInto",
        "([Ljava/lang/Object;)V",
        vector_copy_into,
    );
    vm.register_native(
        VECTOR,
        "elementAt",
        "(I)Ljava/lang/Object;",
        vector_element_at,
    );
    vm.register_native(
        VECTOR,
        "elements",
        "()Ljava/util/Enumeration;",
        vector_elements,
    );
    vm.register_native(VECTOR, "ensureCapacity", "(I)V", vector_ensure_capacity);
    vm.register_native(
        VECTOR,
        "firstElement",
        "()Ljava/lang/Object;",
        vector_first_element,
    );
    vm.register_native(VECTOR, "indexOf", "(Ljava/lang/Object;)I", vector_index_of);
    vm.register_native(
        VECTOR,
        "indexOf",
        "(Ljava/lang/Object;I)I",
        vector_index_of_from,
    );
    vm.register_native(
        VECTOR,
        "insertElementAt",
        "(Ljava/lang/Object;I)V",
        vector_insert_element_at,
    );
    vm.register_native(VECTOR, "isEmpty", "()Z", vector_is_empty);
    vm.register_native(
        VECTOR,
        "lastElement",
        "()Ljava/lang/Object;",
        vector_last_element,
    );
    vm.register_native(
        VECTOR,
        "lastIndexOf",
        "(Ljava/lang/Object;)I",
        vector_last_index_of,
    );
    vm.register_native(
        VECTOR,
        "lastIndexOf",
        "(Ljava/lang/Object;I)I",
        vector_last_index_of_from,
    );
    vm.register_native(
        VECTOR,
        "removeAllElements",
        "()V",
        vector_remove_all_elements,
    );
    vm.register_native(
        VECTOR,
        "removeElement",
        "(Ljava/lang/Object;)Z",
        vector_remove_element,
    );
    vm.register_native(VECTOR, "removeElementAt", "(I)V", vector_remove_element_at);
    vm.register_native(
        VECTOR,
        "setElementAt",
        "(Ljava/lang/Object;I)V",
        vector_set_element_at,
    );
    vm.register_native(VECTOR, "setSize", "(I)V", vector_set_size);
    vm.register_native(VECTOR, "size", "()I", vector_size);
    vm.register_native(VECTOR, "trimToSize", "()V", vector_trim_to_size);

    // Stack
    vm.register_native(STACK, "<init>", "()V", stack_init);
    vm.register_native(STACK, "empty", "()Z", stack_empty);
    vm.register_native(STACK, "peek", "()Ljava/lang/Object;", stack_peek);
    vm.register_native(STACK, "pop", "()Ljava/lang/Object;", stack_pop);
    vm.register_native(
        STACK,
        "push",
        "(Ljava/lang/Object;)Ljava/lang/Object;",
        stack_push,
    );
    vm.register_native(STACK, "search", "(Ljava/lang/Object;)I", stack_search);

    // Hashtable
    vm.register_native(HASHTABLE, "<init>", "()V", hashtable_init);
    vm.register_native(HASHTABLE, "<init>", "(I)V", hashtable_init_capacity);
    vm.register_native(HASHTABLE, "clear", "()V", hashtable_clear);
    vm.register_native(
        HASHTABLE,
        "contains",
        "(Ljava/lang/Object;)Z",
        hashtable_contains,
    );
    vm.register_native(
        HASHTABLE,
        "containsKey",
        "(Ljava/lang/Object;)Z",
        hashtable_contains_key,
    );
    vm.register_native(
        HASHTABLE,
        "elements",
        "()Ljava/util/Enumeration;",
        hashtable_elements,
    );
    vm.register_native(
        HASHTABLE,
        "get",
        "(Ljava/lang/Object;)Ljava/lang/Object;",
        hashtable_get,
    );
    vm.register_native(HASHTABLE, "isEmpty", "()Z", hashtable_is_empty);
    vm.register_native(
        HASHTABLE,
        "keys",
        "()Ljava/util/Enumeration;",
        hashtable_keys,
    );
    vm.register_native(
        HASHTABLE,
        "put",
        "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
        hashtable_put,
    );
    vm.register_native(
        HASHTABLE,
        "remove",
        "(Ljava/lang/Object;)Ljava/lang/Object;",
        hashtable_remove,
    );
    vm.register_native(HASHTABLE, "size", "()I", hashtable_size);

    // Random
    vm.register_native(RANDOM, "<init>", "()V", random_init);
    vm.register_native(RANDOM, "<init>", "(J)V", random_init_seed);
    vm.register_native(RANDOM, "nextBoolean", "()Z", random_next_boolean);
    vm.register_native(RANDOM, "nextBytes", "([B)V", random_next_bytes);
    vm.register_native(RANDOM, "nextDouble", "()D", random_next_double);
    vm.register_native(RANDOM, "nextFloat", "()F", random_next_float);
    vm.register_native(RANDOM, "nextInt", "()I", random_next_int);
    vm.register_native(RANDOM, "nextInt", "(I)I", random_next_int_bound);
    vm.register_native(RANDOM, "nextLong", "()J", random_next_long);
    vm.register_native(RANDOM, "setSeed", "(J)V", random_set_seed);

    // Date
    vm.register_native(DATE, "<init>", "()V", date_init);
    vm.register_native(DATE, "<init>", "(J)V", date_init_time);
    vm.register_native(DATE, "equals", "(Ljava/lang/Object;)Z", date_equals);
    vm.register_native(DATE, "getTime", "()J", date_get_time);
    vm.register_native(DATE, "hashCode", "()I", date_hash_code);
    vm.register_native(DATE, "setTime", "(J)V", date_set_time);
    vm.register_native(DATE, "toString", "()Ljava/lang/String;", date_to_string);

    // Timer
    vm.register_native(TIMER, "<init>", "()V", timer_init);
    vm.register_native(TIMER, "cancel", "()V", timer_cancel);
    vm.register_native(
        TIMER,
        "schedule",
        "(Ljava/util/TimerTask;J)V",
        timer_schedule_delay,
    );
    vm.register_native(
        TIMER,
        "schedule",
        "(Ljava/util/TimerTask;JJ)V",
        timer_schedule_periodic,
    );
    vm.register_native(
        TIMER,
        "schedule",
        "(Ljava/util/TimerTask;Ljava/util/Date;)V",
        timer_schedule_at,
    );
    vm.register_native(
        TIMER,
        "schedule",
        "(Ljava/util/TimerTask;Ljava/util/Date;J)V",
        timer_schedule_at_periodic,
    );
    vm.register_native(
        TIMER,
        "scheduleAtFixedRate",
        "(Ljava/util/TimerTask;JJ)V",
        timer_schedule_fixed_rate_delay,
    );
    vm.register_native(
        TIMER,
        "scheduleAtFixedRate",
        "(Ljava/util/TimerTask;Ljava/util/Date;J)V",
        timer_schedule_fixed_rate_at,
    );

    // TimerTask
    vm.register_native(TIMER_TASK, "<init>", "()V", timer_task_init);
    vm.register_native(TIMER_TASK, "cancel", "()Z", timer_task_cancel);
    vm.register_native(
        TIMER_TASK,
        "scheduledExecutionTime",
        "()J",
        timer_task_scheduled_execution_time,
    );

    // Enumeration implementation
    vm.register_native(
        ENUMERATION_IMPL,
        "<init>",
        "([Ljava/lang/Object;)V",
        enumeration_init,
    );
    vm.register_native(
        ENUMERATION_IMPL,
        "hasMoreElements",
        "()Z",
        enumeration_has_more_elements,
    );
    vm.register_native(
        ENUMERATION_IMPL,
        "nextElement",
        "()Ljava/lang/Object;",
        enumeration_next_element,
    );
}

// ---------------------------------------------------------------------------
// array helpers over the heap
// ---------------------------------------------------------------------------

fn obj_array(vm: &mut Vm<'_>, elements: Vec<Value>) -> Result<Value, InterpError> {
    let r = vm
        .heap_mut()
        .alloc_array(ArrayKind::Reference, Some(OBJECT.to_owned()), elements)?;
    Ok(Value::Reference(r))
}

/// Read a reference array into an owned `Vec`.
fn read_array(vm: &Vm<'_>, value: &Value) -> Vec<Value> {
    match value.as_reference() {
        Ok(Some(r)) => match vm.heap().get(r) {
            Some(HeapEntry::Array(a)) => a.elements.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// Array physical length.
fn array_len(vm: &Vm<'_>, value: &Value) -> usize {
    match value.as_reference() {
        Ok(Some(r)) => match vm.heap().get(r) {
            Some(HeapEntry::Array(a)) => a.elements.len(),
            _ => 0,
        },
        _ => 0,
    }
}

fn array_ref(value: &Value) -> Option<crate::interpreter::ObjRef> {
    value.as_reference().ok().flatten()
}

// ---------------------------------------------------------------------------
// Vector
// ---------------------------------------------------------------------------

fn vec_elements(vm: &Vm<'_>, this: &Value) -> Vec<Value> {
    let data = read_array(vm, &super::get_field(vm, this, "elementData"));
    let count = get_int(vm, this, "elementCount").max(0) as usize;
    data.into_iter().take(count).collect()
}

fn vec_write(
    vm: &mut Vm<'_>,
    this: &Value,
    elements: &[Value],
    capacity: usize,
) -> Result<(), InterpError> {
    let mut stored: Vec<Value> = elements.to_vec();
    stored.resize(capacity.max(stored.len()), Value::Null);
    let array = obj_array(vm, stored)?;
    set_field(vm, this, "elementData", array);
    set_field(vm, this, "elementCount", Value::Int(elements.len() as i32));
    Ok(())
}

fn vec_capacity(vm: &Vm<'_>, this: &Value) -> usize {
    array_len(vm, &super::get_field(vm, this, "elementData"))
}

fn vec_grow(vm: &mut Vm<'_>, this: &Value, min_capacity: usize) -> Result<(), InterpError> {
    let capacity = vec_capacity(vm, this);
    if min_capacity <= capacity {
        return Ok(());
    }
    let increment = get_int(vm, this, "capacityIncrement").max(0) as usize;
    let new_capacity = if increment > 0 {
        capacity.saturating_add(increment).max(min_capacity)
    } else {
        capacity.saturating_mul(2).max(min_capacity).max(4)
    };
    let elements = vec_elements(vm, this);
    vec_write(vm, this, &elements, new_capacity)?;
    Ok(())
}

fn vector_init_default(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    vec_write(vm, &this, &[], 10)?;
    Ok(Value::Null)
}

fn vector_init_capacity(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let initial = int_arg(args, 1)?;
    if initial < 0 {
        return Err(throw_java(
            vm,
            ILLEGAL_ARGUMENT,
            Some("initialCapacity < 0".into()),
        ));
    }
    vec_write(vm, &this, &[], initial as usize)?;
    Ok(Value::Null)
}

fn vector_init_capacity_increment(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let initial = int_arg(args, 1)?;
    let increment = int_arg(args, 2)?;
    if initial < 0 {
        return Err(throw_java(
            vm,
            ILLEGAL_ARGUMENT,
            Some("initialCapacity < 0".into()),
        ));
    }
    vec_write(vm, &this, &[], initial as usize)?;
    set_field(vm, &this, "capacityIncrement", Value::Int(increment));
    Ok(Value::Null)
}

fn vector_add_element(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let element = args.get(1).cloned().unwrap_or(Value::Null);
    let mut elements = vec_elements(vm, &this);
    let needed = elements.len() + 1;
    vec_grow(vm, &this, needed)?;
    elements.push(element);
    let capacity = vec_capacity(vm, &this).max(needed);
    vec_write(vm, &this, &elements, capacity)?;
    Ok(Value::Null)
}

fn vector_capacity(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(vec_capacity(vm, &this) as i32))
}

fn vector_contains(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = args.get(1).cloned().unwrap_or(Value::Null);
    let found = vector_index_of(vm, &[this, needle])?.as_int().unwrap_or(-1) >= 0;
    Ok(Value::Int(i32::from(found)))
}

fn vector_copy_into(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let dest = reference_arg(args, 1)?;
    let elements = vec_elements(vm, &this);
    let dest_len = array_len(vm, &dest);
    if elements.len() > dest_len {
        return Err(throw_java(
            vm,
            INDEX_OUT_OF_BOUNDS,
            Some("destination array too small".into()),
        ));
    }
    if let Some(r) = array_ref(&dest)
        && let Some(HeapEntry::Array(a)) = vm.heap_mut().get_mut(r)
    {
        for (i, element) in elements.iter().enumerate() {
            if i < a.elements.len() {
                a.elements[i] = element.clone();
            }
        }
    }
    Ok(Value::Null)
}

fn vector_element_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let index = int_arg(args, 1)?;
    let elements = vec_elements(vm, &this);
    if index < 0 || index as usize >= elements.len() {
        return Err(throw_java(
            vm,
            super::ARRAY_INDEX_OUT_OF_BOUNDS,
            Some(index.to_string()),
        ));
    }
    Ok(elements[index as usize].clone())
}

fn vector_elements(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let snapshot = vec_elements(vm, &this);
    new_enumeration(vm, snapshot)
}

fn vector_ensure_capacity(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let min_capacity = int_arg(args, 1)?.max(0) as usize;
    vec_grow(vm, &this, min_capacity)?;
    Ok(Value::Null)
}

fn vector_first_element(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let elements = vec_elements(vm, &this);
    if elements.is_empty() {
        return Err(throw_java(
            vm,
            NO_SUCH_ELEMENT,
            Some("vector is empty".into()),
        ));
    }
    Ok(elements[0].clone())
}

fn vector_index_of(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = args.get(1).cloned().unwrap_or(Value::Null);
    let elements = vec_elements(vm, &this);
    for (i, element) in elements.iter().enumerate() {
        if java_equals(vm, element, &needle)? {
            return Ok(Value::Int(i as i32));
        }
    }
    Ok(Value::Int(-1))
}

fn vector_index_of_from(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = args.get(1).cloned().unwrap_or(Value::Null);
    let from = int_arg(args, 2)?;
    let elements = vec_elements(vm, &this);
    if from < 0 {
        return Err(throw_java(
            vm,
            super::ARRAY_INDEX_OUT_OF_BOUNDS,
            Some(from.to_string()),
        ));
    }
    for (i, element) in elements.iter().enumerate().skip(from as usize) {
        if java_equals(vm, element, &needle)? {
            return Ok(Value::Int(i as i32));
        }
    }
    Ok(Value::Int(-1))
}

fn vector_insert_element_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let element = args.get(1).cloned().unwrap_or(Value::Null);
    let index = int_arg(args, 2)?;
    let mut elements = vec_elements(vm, &this);
    if index < 0 || index as usize > elements.len() {
        return Err(throw_java(
            vm,
            super::ARRAY_INDEX_OUT_OF_BOUNDS,
            Some(index.to_string()),
        ));
    }
    let needed = elements.len() + 1;
    let index = index as usize;
    vec_grow(vm, &this, needed)?;
    elements.insert(index, element);
    let capacity = vec_capacity(vm, &this).max(needed);
    vec_write(vm, &this, &elements, capacity)?;
    Ok(Value::Null)
}

fn vector_is_empty(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(i32::from(
        get_int(vm, &this, "elementCount") == 0,
    )))
}

fn vector_last_element(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let elements = vec_elements(vm, &this);
    match elements.last() {
        Some(value) => Ok(value.clone()),
        None => Err(throw_java(
            vm,
            NO_SUCH_ELEMENT,
            Some("vector is empty".into()),
        )),
    }
}

fn vector_last_index_of(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = args.get(1).cloned().unwrap_or(Value::Null);
    let elements = vec_elements(vm, &this);
    for (i, element) in elements.iter().enumerate().rev() {
        if java_equals(vm, element, &needle)? {
            return Ok(Value::Int(i as i32));
        }
    }
    Ok(Value::Int(-1))
}

fn vector_last_index_of_from(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = args.get(1).cloned().unwrap_or(Value::Null);
    let from = int_arg(args, 2)?;
    let elements = vec_elements(vm, &this);
    if from < 0 {
        return Ok(Value::Int(-1));
    }
    let start = from.min(elements.len().saturating_sub(1) as i32) as usize;
    if elements.is_empty() {
        return Ok(Value::Int(-1));
    }
    let mut i = start as i64;
    while i >= 0 {
        if java_equals(vm, &elements[i as usize], &needle)? {
            return Ok(Value::Int(i as i32));
        }
        i -= 1;
    }
    Ok(Value::Int(-1))
}

fn vector_remove_all_elements(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let capacity = vec_capacity(vm, &this);
    vec_write(vm, &this, &[], capacity)?;
    Ok(Value::Null)
}

fn vector_remove_element(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = args.get(1).cloned().unwrap_or(Value::Null);
    let mut elements = vec_elements(vm, &this);
    let capacity = vec_capacity(vm, &this);
    for i in 0..elements.len() {
        if java_equals(vm, &elements[i], &needle)? {
            elements.remove(i);
            vec_write(vm, &this, &elements, capacity)?;
            return Ok(Value::Int(1));
        }
    }
    Ok(Value::Int(0))
}

fn vector_remove_element_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let index = int_arg(args, 1)?;
    let mut elements = vec_elements(vm, &this);
    if index < 0 || index as usize >= elements.len() {
        return Err(throw_java(
            vm,
            super::ARRAY_INDEX_OUT_OF_BOUNDS,
            Some(index.to_string()),
        ));
    }
    let capacity = vec_capacity(vm, &this);
    elements.remove(index as usize);
    vec_write(vm, &this, &elements, capacity)?;
    Ok(Value::Null)
}

fn vector_set_element_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let element = args.get(1).cloned().unwrap_or(Value::Null);
    let index = int_arg(args, 2)?;
    let mut elements = vec_elements(vm, &this);
    if index < 0 || index as usize >= elements.len() {
        return Err(throw_java(
            vm,
            super::ARRAY_INDEX_OUT_OF_BOUNDS,
            Some(index.to_string()),
        ));
    }
    let capacity = vec_capacity(vm, &this);
    elements[index as usize] = element;
    vec_write(vm, &this, &elements, capacity)?;
    Ok(Value::Null)
}

fn vector_set_size(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let new_size = int_arg(args, 1)?;
    if new_size < 0 {
        return Err(throw_java(
            vm,
            super::ARRAY_INDEX_OUT_OF_BOUNDS,
            Some(new_size.to_string()),
        ));
    }
    let mut elements = vec_elements(vm, &this);
    let new_size = new_size as usize;
    elements.resize(new_size, Value::Null);
    let capacity = vec_capacity(vm, &this).max(new_size);
    vec_write(vm, &this, &elements, capacity)?;
    Ok(Value::Null)
}

fn vector_size(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(get_int(vm, &this, "elementCount")))
}

fn vector_trim_to_size(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let elements = vec_elements(vm, &this);
    let count = elements.len();
    vec_write(vm, &this, &elements, count)?;
    Ok(Value::Null)
}

// ---------------------------------------------------------------------------
// Stack
// ---------------------------------------------------------------------------

fn stack_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    vec_write(vm, &this, &[], 10)?;
    Ok(Value::Null)
}

fn stack_empty(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(i32::from(
        get_int(vm, &this, "elementCount") == 0,
    )))
}

fn stack_peek(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let elements = vec_elements(vm, &this);
    match elements.last() {
        Some(value) => Ok(value.clone()),
        None => Err(throw_java(vm, EMPTY_STACK, Some("empty stack".into()))),
    }
}

fn stack_pop(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let mut elements = vec_elements(vm, &this);
    match elements.pop() {
        Some(value) => {
            let capacity = vec_capacity(vm, &this);
            vec_write(vm, &this, &elements, capacity)?;
            Ok(value)
        }
        None => Err(throw_java(vm, EMPTY_STACK, Some("empty stack".into()))),
    }
}

fn stack_push(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let item = args.get(1).cloned().unwrap_or(Value::Null);
    vector_add_element(vm, &[this, item.clone()])?;
    Ok(item)
}

fn stack_search(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = args.get(1).cloned().unwrap_or(Value::Null);
    let elements = vec_elements(vm, &this);
    // 1-based distance from the top of the stack.
    for (i, element) in elements.iter().enumerate().rev() {
        if java_equals(vm, element, &needle)? {
            return Ok(Value::Int((elements.len() - i) as i32));
        }
    }
    Ok(Value::Int(-1))
}

// ---------------------------------------------------------------------------
// Hashtable
// ---------------------------------------------------------------------------

fn table_entries(vm: &Vm<'_>, this: &Value) -> (Vec<Value>, Vec<Value>) {
    let keys = read_array(vm, &super::get_field(vm, this, "keys"));
    let values = read_array(vm, &super::get_field(vm, this, "values"));
    (keys, values)
}

fn table_write(
    vm: &mut Vm<'_>,
    this: &Value,
    keys: Vec<Value>,
    values: Vec<Value>,
) -> Result<(), InterpError> {
    let keys = obj_array(vm, keys)?;
    let values = obj_array(vm, values)?;
    set_field(vm, this, "keys", keys);
    set_field(vm, this, "values", values);
    Ok(())
}

fn hashtable_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    table_write(vm, &this, Vec::new(), Vec::new())?;
    Ok(Value::Null)
}

fn hashtable_init_capacity(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let capacity = int_arg(args, 1)?;
    if capacity < 0 {
        return Err(throw_java(
            vm,
            ILLEGAL_ARGUMENT,
            Some("initialCapacity < 0".into()),
        ));
    }
    table_write(vm, &this, Vec::new(), Vec::new())?;
    Ok(Value::Null)
}

fn hashtable_clear(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    table_write(vm, &this, Vec::new(), Vec::new())?;
    Ok(Value::Null)
}

fn hashtable_contains(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = args.get(1).cloned().unwrap_or(Value::Null);
    let (_, values) = table_entries(vm, &this);
    for value in &values {
        if java_equals(vm, value, &needle)? {
            return Ok(Value::Int(1));
        }
    }
    Ok(Value::Int(0))
}

fn hashtable_contains_key(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = reference_arg(args, 1)?;
    let (keys, _) = table_entries(vm, &this);
    for key in &keys {
        if java_equals(vm, key, &needle)? {
            return Ok(Value::Int(1));
        }
    }
    Ok(Value::Int(0))
}

fn hashtable_elements(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let (_, values) = table_entries(vm, &this);
    new_enumeration(vm, values)
}

fn hashtable_keys(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let (keys, _) = table_entries(vm, &this);
    new_enumeration(vm, keys)
}

fn hashtable_get(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = reference_arg(args, 1)?;
    let (keys, values) = table_entries(vm, &this);
    for (i, key) in keys.iter().enumerate() {
        if java_equals(vm, key, &needle)? {
            return Ok(values.get(i).cloned().unwrap_or(Value::Null));
        }
    }
    Ok(Value::Null)
}

fn hashtable_is_empty(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(i32::from(table_entries(vm, &this).0.is_empty())))
}

fn hashtable_put(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let key = reference_arg(args, 1)?;
    let value = reference_arg(args, 2)?;
    let (mut keys, mut values) = table_entries(vm, &this);
    // Null key/value are rejected by CLDC Hashtable.
    for (i, existing) in keys.iter().enumerate() {
        if java_equals(vm, existing, &key)? {
            let old = values.get(i).cloned().unwrap_or(Value::Null);
            if i < values.len() {
                values[i] = value;
            }
            table_write(vm, &this, keys, values)?;
            return Ok(old);
        }
    }
    keys.push(key);
    values.push(value);
    table_write(vm, &this, keys, values)?;
    Ok(Value::Null)
}

fn hashtable_remove(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let needle = reference_arg(args, 1)?;
    let (mut keys, mut values) = table_entries(vm, &this);
    for i in 0..keys.len() {
        if java_equals(vm, &keys[i], &needle)? {
            keys.remove(i);
            let old = if i < values.len() {
                values.remove(i)
            } else {
                Value::Null
            };
            table_write(vm, &this, keys, values)?;
            return Ok(old);
        }
    }
    Ok(Value::Null)
}

fn hashtable_size(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(table_entries(vm, &this).0.len() as i32))
}

// ---------------------------------------------------------------------------
// Enumeration
// ---------------------------------------------------------------------------

fn new_enumeration(vm: &mut Vm<'_>, elements: Vec<Value>) -> Result<Value, InterpError> {
    let array = obj_array(vm, elements)?;
    let enumeration = vm.new_object(ENUMERATION_IMPL)?;
    set_field(vm, &enumeration, "array", array);
    set_field(vm, &enumeration, "index", Value::Int(0));
    Ok(enumeration)
}

fn enumeration_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let array = args.get(1).cloned().unwrap_or(Value::Null);
    set_field(vm, &this, "array", array);
    set_field(vm, &this, "index", Value::Int(0));
    Ok(Value::Null)
}

fn enumeration_has_more_elements(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let array = read_array(vm, &super::get_field(vm, &this, "array"));
    let index = get_int(vm, &this, "index").max(0) as usize;
    Ok(Value::Int(i32::from(index < array.len())))
}

fn enumeration_next_element(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let array = read_array(vm, &super::get_field(vm, &this, "array"));
    let index = get_int(vm, &this, "index").max(0) as usize;
    if index >= array.len() {
        return Err(throw_java(
            vm,
            NO_SUCH_ELEMENT,
            Some("no more elements".into()),
        ));
    }
    set_field(vm, &this, "index", Value::Int(index as i32 + 1));
    Ok(array[index].clone())
}

// ---------------------------------------------------------------------------
// Random (CLDC 1.1; classic 48-bit LCG compatible with java.util.Random)
// ---------------------------------------------------------------------------

const LCG_MULTIPLIER: i64 = 0x5DEECE66D;
const LCG_ADDEND: i64 = 0xB;
const LCG_MASK: i64 = (1 << 48) - 1;

fn random_next(vm: &mut Vm<'_>, this: &Value, bits: u32) -> i32 {
    let seed = get_long(vm, this, "seed");
    let next = (seed.wrapping_mul(LCG_MULTIPLIER).wrapping_add(LCG_ADDEND)) & LCG_MASK;
    set_field(vm, this, "seed", Value::Long(next));
    (next >> (48 - bits)) as i32
}

fn random_set_seed_value(vm: &mut Vm<'_>, this: &Value, seed: i64) {
    set_field(
        vm,
        this,
        "seed",
        Value::Long((seed ^ LCG_MULTIPLIER) & LCG_MASK),
    );
}

fn random_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let seed = current_time_millis(vm).unwrap_or(0x9E3779B97F4A7C15u64 as i64);
    random_set_seed_value(vm, &this, seed);
    Ok(Value::Null)
}

fn random_init_seed(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let seed = long_arg(args, 1)?;
    random_set_seed_value(vm, &this, seed);
    Ok(Value::Null)
}

fn random_set_seed(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let seed = long_arg(args, 1)?;
    random_set_seed_value(vm, &this, seed);
    Ok(Value::Null)
}

fn random_next_boolean(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(i32::from(random_next(vm, &this, 1) != 0)))
}

fn random_next_bytes(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let dest = reference_arg(args, 1)?;
    let len = array_len(vm, &dest);
    let mut i = 0;
    let mut rnd = 0i32;
    let mut n = 0;
    while i < len {
        if n == 0 {
            rnd = random_next(vm, &this, 32);
            n = 4;
        }
        if let Some(r) = array_ref(&dest)
            && let Some(HeapEntry::Array(a)) = vm.heap_mut().get_mut(r)
            && i < a.elements.len()
        {
            a.elements[i] = Value::Int(rnd & 0xff);
        }
        rnd >>= 8;
        n -= 1;
        i += 1;
    }
    Ok(Value::Null)
}

fn random_next_double(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let high = i64::from(random_next(vm, &this, 26));
    let low = i64::from(random_next(vm, &this, 27));
    let value = ((high << 27) + low) as f64 / ((1u64 << 53) as f64);
    Ok(Value::Double(value))
}

fn random_next_float(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let value = random_next(vm, &this, 24) as f32 / ((1u32 << 24) as f32);
    Ok(Value::Float(value))
}

fn random_next_int(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(random_next(vm, &this, 32)))
}

fn random_next_int_bound(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let bound = int_arg(args, 1)?;
    if bound <= 0 {
        return Err(throw_java(
            vm,
            ILLEGAL_ARGUMENT,
            Some("bound must be positive".into()),
        ));
    }
    // classic java.util.Random.nextInt(n)
    if bound & (bound - 1) == 0 {
        let r = random_next(vm, &this, 31);
        return Ok(Value::Int(((i64::from(bound) * i64::from(r)) >> 31) as i32));
    }
    loop {
        let r = random_next(vm, &this, 31);
        let m = r % bound;
        if r.wrapping_sub(m).wrapping_add(bound - 1) >= 0 {
            return Ok(Value::Int(m));
        }
    }
}

fn random_next_long(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let high = i64::from(random_next(vm, &this, 32));
    let low = i64::from(random_next(vm, &this, 32));
    Ok(Value::Long((high << 32).wrapping_add(low)))
}

fn current_time_millis(vm: &mut Vm<'_>) -> Option<i64> {
    // Reuse java.lang.System.currentTimeMillis semantics (wall clock).
    let _ = vm;
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as i64)
}

// ---------------------------------------------------------------------------
// Date (CLDC 1.1)
// ---------------------------------------------------------------------------

fn date_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let now = current_time_millis(vm).unwrap_or(0);
    set_field(vm, &this, "time", Value::Long(now));
    Ok(Value::Null)
}

fn date_init_time(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let time = long_arg(args, 1)?;
    set_field(vm, &this, "time", Value::Long(time));
    Ok(Value::Null)
}

fn date_get_time(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Long(get_long(vm, &this, "time")))
}

fn date_set_time(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let time = long_arg(args, 1)?;
    set_field(vm, &this, "time", Value::Long(time));
    Ok(Value::Null)
}

fn date_equals(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let other = args.get(1).cloned().unwrap_or(Value::Null);
    let mine = get_long(vm, &this, "time");
    let equal = match other.as_reference() {
        Ok(Some(r)) => match vm.heap().get(r) {
            Some(HeapEntry::Object(o)) if o.class_name == DATE => {
                o.fields.get("time") == Some(&Value::Long(mine))
            }
            _ => false,
        },
        _ => false,
    };
    Ok(Value::Int(i32::from(equal)))
}

fn date_hash_code(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let time = get_long(vm, &this, "time");
    Ok(Value::Int((time ^ ((time as u64) >> 32) as i64) as i32))
}

fn date_to_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let time = get_long(vm, &this, "time");
    alloc_string(vm, format_date_utc(time))
}

/// CLDC `Date.toString` format: `dow mon dd hh:mm:ss zzz yyyy` (UTC).
fn format_date_utc(time_ms: i64) -> String {
    let secs = time_ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let tod = secs.rem_euclid(86400);
    let hour = tod / 3600;
    let minute = (tod % 3600) / 60;
    let second = tod % 60;
    let (year, month, day) = civil_from_days(days);
    let dow = day_of_week_name(days);
    let mon = month_name(month);
    format!("{dow} {mon} {day:02} {hour:02}:{minute:02}:{second:02} UTC {year:04}")
}

/// Howard Hinnant's `civil_from_days` (public-domain algorithm, re-implemented).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn day_of_week_name(days_since_epoch: i64) -> &'static str {
    const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    // 1970-01-01 was Thursday (=4).
    let idx = (days_since_epoch.rem_euclid(7) + 4).rem_euclid(7) as usize;
    NAMES[idx]
}

fn month_name(month: u32) -> &'static str {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    NAMES[(month.saturating_sub(1) % 12) as usize]
}

// ---------------------------------------------------------------------------
// Timer (MIDP 2.0; no scheduler in #7/#9)
// ---------------------------------------------------------------------------

fn timer_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    set_field(vm, &this, "cancelled", Value::Int(0));
    Ok(Value::Null)
}

fn timer_cancel(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    set_field(vm, &this, "cancelled", Value::Int(1));
    Ok(Value::Null)
}

fn timer_is_cancelled(vm: &Vm<'_>, this: &Value) -> bool {
    get_int(vm, this, "cancelled") != 0
}

/// Validate scheduling arguments (MIDP 2.0 / J2SE contract). No scheduling.
fn timer_schedule_common(
    vm: &mut Vm<'_>,
    args: &[Value],
    periodic: bool,
    fixed_rate: bool,
) -> NativeResult {
    let this = receiver(args)?;
    let task = args.get(1).cloned().unwrap_or(Value::Null);
    if matches!(task, Value::Null) {
        return Err(throw_java(
            vm,
            super::NULL_POINTER,
            Some("task is null".into()),
        ));
    }
    if timer_is_cancelled(vm, &this) {
        return Err(throw_java(
            vm,
            ILLEGAL_STATE,
            Some("timer has been cancelled".into()),
        ));
    }
    // Argument layout differs between (delay,period) and (Date,period).
    let (time_arg_index, period_arg_index) = match args.get(2) {
        Some(Value::Long(_)) => (Some(2usize), if periodic { Some(3usize) } else { None }),
        Some(Value::Reference(_)) => (Some(2usize), if periodic { Some(3usize) } else { None }),
        _ => (None, None),
    };
    let _ = fixed_rate;
    if let Some(i) = time_arg_index {
        match args.get(i) {
            // delay form
            Some(Value::Long(delay)) => {
                if *delay < 0 {
                    return Err(throw_java(
                        vm,
                        ILLEGAL_ARGUMENT,
                        Some("negative delay".into()),
                    ));
                }
            }
            // Date form: first-time-in-past check
            Some(time_ref) => {
                let time = date_time(vm, time_ref);
                let _ = time; // a past time is clamped by real schedulers; no scheduler here.
            }
            None => {
                return Err(throw_java(
                    vm,
                    super::NULL_POINTER,
                    Some("time is null".into()),
                ));
            }
        }
    }
    if let Some(i) = period_arg_index {
        let period = match args.get(i).and_then(|v| v.as_long().ok()) {
            Some(p) => p,
            None => return Err(throw_java(vm, super::NULL_POINTER, None)),
        };
        if period <= 0 {
            return Err(throw_java(
                vm,
                ILLEGAL_ARGUMENT,
                Some("non-positive period".into()),
            ));
        }
    }
    Ok(Value::Null)
}

fn date_time(vm: &Vm<'_>, value: &Value) -> i64 {
    match value.as_reference() {
        Ok(Some(r)) => match vm.heap().get(r) {
            Some(HeapEntry::Object(o)) if o.class_name == DATE => o
                .fields
                .get("time")
                .and_then(|v| v.as_long().ok())
                .unwrap_or(0),
            _ => 0,
        },
        _ => 0,
    }
}

fn timer_schedule_delay(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    timer_schedule_common(vm, args, false, false)
}

fn timer_schedule_periodic(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    timer_schedule_common(vm, args, true, false)
}

fn timer_schedule_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let task = args.get(1).cloned().unwrap_or(Value::Null);
    if matches!(task, Value::Null) {
        return Err(throw_java(
            vm,
            super::NULL_POINTER,
            Some("task is null".into()),
        ));
    }
    if matches!(args.get(2), Some(Value::Null) | None) {
        return Err(throw_java(
            vm,
            super::NULL_POINTER,
            Some("time is null".into()),
        ));
    }
    if timer_is_cancelled(vm, &this) {
        return Err(throw_java(
            vm,
            ILLEGAL_STATE,
            Some("timer has been cancelled".into()),
        ));
    }
    Ok(Value::Null)
}

fn timer_schedule_at_periodic(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    timer_schedule_common(vm, args, true, false)
}

fn timer_schedule_fixed_rate_delay(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    timer_schedule_common(vm, args, true, true)
}

fn timer_schedule_fixed_rate_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    timer_schedule_common(vm, args, true, true)
}

// ---------------------------------------------------------------------------
// TimerTask
// ---------------------------------------------------------------------------

fn timer_task_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    set_field(vm, &this, "cancelled", Value::Int(0));
    set_field(vm, &this, "lastExecutionTime", Value::Long(0));
    Ok(Value::Null)
}

fn timer_task_cancel(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let was = get_int(vm, &this, "cancelled") != 0;
    set_field(vm, &this, "cancelled", Value::Int(1));
    Ok(Value::Int(i32::from(!was)))
}

fn timer_task_scheduled_execution_time(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Long(get_long(vm, &this, "lastExecutionTime")))
}

// keep referenced symbols used
