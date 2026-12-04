//! `java.lang.System` natives. GC is #8; no scheduler is added here.

use crate::interpreter::heap::{ArrayKind, HeapEntry};
use crate::interpreter::{InterpError, Value, Vm};

use super::super::{
    ILLEGAL_ARGUMENT, INDEX_OUT_OF_BOUNDS, NativeResult, alloc_string, identity_hash, int_arg,
    obj_ref, string_arg, throw_java,
};

pub(crate) fn register(vm: &mut Vm<'_>) {
    vm.register_native(
        "java/lang/System",
        "currentTimeMillis",
        "()J",
        native_current_time_millis,
    );
    vm.register_native(
        "java/lang/System",
        "arraycopy",
        "(Ljava/lang/Object;ILjava/lang/Object;II)V",
        native_arraycopy,
    );
    vm.register_native("java/lang/System", "exit", "(I)V", native_exit);
    vm.register_native("java/lang/System", "gc", "()V", native_gc);
    vm.register_native(
        "java/lang/System",
        "getProperty",
        "(Ljava/lang/String;)Ljava/lang/String;",
        native_get_property,
    );
    vm.register_native(
        "java/lang/System",
        "identityHashCode",
        "(Ljava/lang/Object;)I",
        native_identity_hash_code,
    );
}

fn native_current_time_millis(_vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Long(current_time_millis()))
}

pub(crate) fn current_time_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn native_gc(vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    // issue #8: GC mark-sweep chạy ở điểm an toàn kế tiếp, không trong instruction.
    vm.request_gc();
    Ok(Value::Null)
}

fn native_arraycopy(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let src = args.first().cloned().unwrap_or(Value::Null);
    let dst = args.get(2).cloned().unwrap_or(Value::Null);
    if matches!(src, Value::Null) || matches!(dst, Value::Null) {
        return Err(InterpError::NullReference { pc: 0 });
    }
    let src_offset = int_arg(args, 1)?;
    let dst_offset = int_arg(args, 3)?;
    let length = int_arg(args, 4)?;
    let src_r = obj_ref(&src)?;
    let dst_r = obj_ref(&dst)?;
    let (src_len, dst_len) = match (vm.heap().get(src_r), vm.heap().get(dst_r)) {
        (Some(HeapEntry::Array(a)), Some(HeapEntry::Array(b))) => {
            (a.elements.len(), b.elements.len())
        }
        _ => {
            return Err(throw_java(
                vm,
                "java/lang/ArrayStoreException",
                Some("not array".into()),
            ));
        }
    };
    if src_offset < 0
        || dst_offset < 0
        || length < 0
        || src_offset as usize > src_len
        || dst_offset as usize > dst_len
        || length as usize > src_len.saturating_sub(src_offset as usize)
        || length as usize > dst_len.saturating_sub(dst_offset as usize)
    {
        return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
    }
    let (src_kind, dst_kind, source) = match (vm.heap().get(src_r), vm.heap().get(dst_r)) {
        (Some(HeapEntry::Array(a)), Some(HeapEntry::Array(b))) => (
            a.kind.clone(),
            b.kind.clone(),
            a.elements[src_offset as usize..src_offset as usize + length as usize].to_vec(),
        ),
        _ => return Err(throw_java(vm, "java/lang/ArrayStoreException", None)),
    };
    if !kind_compatible(&src_kind, &dst_kind) {
        return Err(throw_java(
            vm,
            "java/lang/ArrayStoreException",
            Some("primitive type mismatch".into()),
        ));
    }
    if src_kind == ArrayKind::Reference && dst_kind == ArrayKind::Reference {
        let component = match vm.heap().get(dst_r) {
            Some(HeapEntry::Array(a)) => a.component.clone(),
            _ => None,
        };
        for v in &source {
            if !matches!(v, Value::Null) && !value_assignable(vm, v, component.as_deref()) {
                return Err(throw_java(vm, "java/lang/ArrayStoreException", None));
            }
        }
    }
    if let Some(HeapEntry::Array(b)) = vm.heap_mut().get_mut(dst_r) {
        let start = dst_offset as usize;
        for (i, v) in source.into_iter().enumerate() {
            b.elements[start + i] = v;
        }
    }
    Ok(Value::Null)
}

fn kind_compatible(a: &ArrayKind, b: &ArrayKind) -> bool {
    a == b || (*a == ArrayKind::Reference && *b == ArrayKind::Reference)
}
fn value_assignable(vm: &Vm<'_>, value: &Value, component: Option<&str>) -> bool {
    match component {
        None | Some("java/lang/Object") | Some("java.lang.Object") => true,
        Some(target) => vm.is_instance_of(value, &target.replace('.', "/")),
    }
}

fn native_exit(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Err(InterpError::Exit(int_arg(args, 0).unwrap_or(0)))
}

fn native_get_property(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let key = string_arg(vm, args, 0)?;
    if key.is_empty() {
        return Err(throw_java(vm, ILLEGAL_ARGUMENT, Some("empty key".into())));
    }
    let value = match key.as_str() {
        "microedition.encoding" => "UTF-8",
        "microedition.configuration" => "CLDC-1.1",
        "microedition.profiles" => "MIDP-2.0",
        _ => return Ok(Value::Null),
    };
    alloc_string(vm, value)
}

fn native_identity_hash_code(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(identity_hash(
        vm,
        args.first().unwrap_or(&Value::Null),
    )))
}
