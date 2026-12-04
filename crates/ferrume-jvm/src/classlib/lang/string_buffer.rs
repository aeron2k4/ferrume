//! `java.lang.StringBuffer` natives. No scheduler-specific synchronization in #9.

use crate::interpreter::heap::{ArrayKind, HeapEntry};
use crate::interpreter::{InterpError, Value, Vm};

use super::super::{
    NativeResult, STRING_BUFFER, alloc_string, bool_arg, double_arg, float_arg, from_java_chars,
    int_arg, java_chars, java_double_string, java_float_string, long_arg, obj_ref,
    object_to_string, receiver, set_field, string_value, throw_java,
};
use super::emit;

pub(crate) fn register(vm: &mut Vm<'_>) {
    vm.register_native(STRING_BUFFER, "<init>", "()V", native_string_buffer_init);
    vm.register_native(STRING_BUFFER, "<init>", "(I)V", native_string_buffer_init);
    vm.register_native(
        STRING_BUFFER,
        "<init>",
        "(Ljava/lang/String;)V",
        native_string_buffer_init,
    );
    vm.register_native(STRING_BUFFER, "length", "()I", native_string_buffer_length);
    vm.register_native(
        STRING_BUFFER,
        "capacity",
        "()I",
        native_string_buffer_capacity,
    );
    vm.register_native(
        STRING_BUFFER,
        "ensureCapacity",
        "(I)V",
        native_string_buffer_ensure_capacity,
    );
    vm.register_native(
        STRING_BUFFER,
        "setLength",
        "(I)V",
        native_string_buffer_set_length,
    );
    vm.register_native(
        STRING_BUFFER,
        "charAt",
        "(I)C",
        native_string_buffer_char_at,
    );
    vm.register_native(
        STRING_BUFFER,
        "setCharAt",
        "(IC)V",
        native_string_buffer_set_char_at,
    );
    vm.register_native(
        STRING_BUFFER,
        "getChars",
        "(II[CI)V",
        native_string_buffer_get_chars,
    );
    vm.register_native(
        STRING_BUFFER,
        "toString",
        "()Ljava/lang/String;",
        native_string_buffer_to_string,
    );
    vm.register_native(
        STRING_BUFFER,
        "reverse",
        "()Ljava/lang/StringBuffer;",
        native_string_buffer_reverse,
    );

    for (name, descriptor) in emit::string_buffer_signatures() {
        let native = match name {
            "append" => append_native(descriptor),
            "insert" => insert_native(descriptor),
            "delete" => native_string_buffer_delete,
            _ => native_string_buffer_delete_char_at,
        };
        vm.register_native(STRING_BUFFER, name, descriptor, native);
    }
}

fn append_native(descriptor: &str) -> super::super::NativeFn {
    match descriptor {
        "(Z)Ljava/lang/StringBuffer;" => native_string_buffer_append_boolean,
        "(C)Ljava/lang/StringBuffer;" => native_string_buffer_append_char,
        "([C)Ljava/lang/StringBuffer;" => native_string_buffer_append_char_array,
        "([CII)Ljava/lang/StringBuffer;" => native_string_buffer_append_char_array_range,
        "(D)Ljava/lang/StringBuffer;" => native_string_buffer_append_double,
        "(F)Ljava/lang/StringBuffer;" => native_string_buffer_append_float,
        "(I)Ljava/lang/StringBuffer;" => native_string_buffer_append_int,
        "(J)Ljava/lang/StringBuffer;" => native_string_buffer_append_long,
        "(Ljava/lang/Object;)Ljava/lang/StringBuffer;" => native_string_buffer_append_object,
        _ => native_string_buffer_append_string,
    }
}

fn insert_native(descriptor: &str) -> super::super::NativeFn {
    match descriptor {
        "(IZ)Ljava/lang/StringBuffer;" => native_string_buffer_insert_boolean,
        "(IC)Ljava/lang/StringBuffer;" => native_string_buffer_insert_char,
        "(I[C)Ljava/lang/StringBuffer;" => native_string_buffer_insert_char_array,
        "(ID)Ljava/lang/StringBuffer;" => native_string_buffer_insert_double,
        "(IF)Ljava/lang/StringBuffer;" => native_string_buffer_insert_float,
        "(II)Ljava/lang/StringBuffer;" => native_string_buffer_insert_int,
        "(IJ)Ljava/lang/StringBuffer;" => native_string_buffer_insert_long,
        "(ILjava/lang/Object;)Ljava/lang/StringBuffer;" => native_string_buffer_insert_object,
        _ => native_string_buffer_insert_string,
    }
}

fn native_string_buffer_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let (value, capacity) = match args.len().saturating_sub(1) {
        0 => (String::new(), 16),
        1 => match args.get(1).cloned().unwrap_or(Value::Null) {
            Value::Int(n) => {
                if n < 0 {
                    return Err(throw_java(vm, "java/lang/NegativeArraySizeException", None));
                }
                (String::new(), n as usize)
            }
            v => {
                let s = string_value(vm, &v)?;
                (s.clone(), super::super::utf16_len(&s) + 16)
            }
        },
        _ => (String::new(), 16),
    };
    let value_ref = alloc_string(vm, value)?;
    set_field(vm, &this, "value", value_ref);
    set_field(vm, &this, "capacity", Value::Int(capacity as i32));
    Ok(Value::Null)
}

fn native_string_buffer_length(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(sb_len(vm, &receiver(args)?)? as i32))
}
fn native_string_buffer_capacity(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(super::super::get_int(
        vm,
        &receiver(args)?,
        "capacity",
    )))
}

fn native_string_buffer_ensure_capacity(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let min = int_arg(args, 1)?;
    let old = super::super::get_int(vm, &this, "capacity");
    if min > old {
        set_field(vm, &this, "capacity", Value::Int(min.max(old * 2 + 2)));
    }
    Ok(Value::Null)
}

fn native_string_buffer_set_length(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let new_len = int_arg(args, 1)?;
    if new_len < 0 {
        return Err(throw_java(vm, super::super::INDEX_OUT_OF_BOUNDS, None));
    }
    let mut chars = sb_chars(vm, &this)?;
    let old_len = chars.len();
    chars.resize(new_len as usize, 0);
    sb_set(vm, &this, from_java_chars(&chars))?;
    if new_len as usize > old_len && super::super::get_int(vm, &this, "capacity") < new_len {
        set_field(vm, &this, "capacity", Value::Int(new_len));
    }
    Ok(Value::Null)
}

fn native_string_buffer_char_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let index = int_arg(args, 1)?;
    let chars = sb_chars(vm, &receiver(args)?)?;
    if index < 0 || index as usize >= chars.len() {
        return Err(throw_java(
            vm,
            super::super::STRING_INDEX_OUT_OF_BOUNDS,
            None,
        ));
    }
    Ok(Value::Int(i32::from(chars[index as usize])))
}

fn native_string_buffer_set_char_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let index = int_arg(args, 1)?;
    let mut chars = sb_chars(vm, &this)?;
    if index < 0 || index as usize >= chars.len() {
        return Err(throw_java(
            vm,
            super::super::STRING_INDEX_OUT_OF_BOUNDS,
            None,
        ));
    }
    chars[index as usize] = int_arg(args, 2)? as u16;
    sb_set(vm, &this, from_java_chars(&chars))?;
    Ok(Value::Null)
}

fn native_string_buffer_get_chars(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let chars = sb_chars(vm, &receiver(args)?)?;
    let begin = int_arg(args, 1)?;
    let end = int_arg(args, 2)?;
    let dst_begin = int_arg(args, 4)?;
    if begin < 0 || end < begin || end as usize > chars.len() {
        return Err(throw_java(
            vm,
            super::super::STRING_INDEX_OUT_OF_BOUNDS,
            None,
        ));
    }
    write_char_array(
        vm,
        args.get(3).unwrap_or(&Value::Null),
        dst_begin,
        &chars[begin as usize..end as usize],
    )?;
    Ok(Value::Null)
}

fn native_string_buffer_to_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    alloc_string(vm, sb_get(vm, &receiver(args)?)?)
}
fn native_string_buffer_reverse(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let mut chars = sb_chars(vm, &this)?;
    chars.reverse();
    sb_set(vm, &this, from_java_chars(&chars))?;
    Ok(this)
}

fn native_string_buffer_append_boolean(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    append(vm, args, if bool_arg(args, 1) { "true" } else { "false" })
}
fn native_string_buffer_append_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    append(vm, args, &from_java_chars(&[int_arg(args, 1)? as u16]))
}
fn native_string_buffer_append_int(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    append(vm, args, &int_arg(args, 1)?.to_string())
}
fn native_string_buffer_append_long(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    append(vm, args, &long_arg(args, 1)?.to_string())
}
fn native_string_buffer_append_float(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    append(vm, args, &java_float_string(float_arg(args, 1)?))
}
fn native_string_buffer_append_double(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    append(vm, args, &java_double_string(double_arg(args, 1)?))
}
fn native_string_buffer_append_object(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = object_to_string(vm, args.get(1).unwrap_or(&Value::Null))?;
    append(vm, args, &text)
}
fn native_string_buffer_append_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = string_or_null(vm, args.get(1));
    append(vm, args, &text)
}

fn native_string_buffer_append_char_array(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let chars = char_array(vm, args.get(1).unwrap_or(&Value::Null))?;
    append(vm, args, &from_java_chars(&chars))
}
fn native_string_buffer_append_char_array_range(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let chars = char_array(vm, args.get(1).unwrap_or(&Value::Null))?;
    let off = int_arg(args, 2)?;
    let len = int_arg(args, 3)?;
    if off < 0 || len < 0 || off as usize + len as usize > chars.len() {
        return Err(throw_java(vm, super::super::INDEX_OUT_OF_BOUNDS, None));
    }
    append(
        vm,
        args,
        &from_java_chars(&chars[off as usize..off as usize + len as usize]),
    )
}

fn native_string_buffer_insert_boolean(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    insert(
        vm,
        args,
        1,
        if bool_arg(args, 2) { "true" } else { "false" },
    )
}
fn native_string_buffer_insert_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    insert(vm, args, 1, &from_java_chars(&[int_arg(args, 2)? as u16]))
}
fn native_string_buffer_insert_int(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    insert(vm, args, 1, &int_arg(args, 2)?.to_string())
}
fn native_string_buffer_insert_long(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    insert(vm, args, 1, &long_arg(args, 2)?.to_string())
}
fn native_string_buffer_insert_float(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    insert(vm, args, 1, &java_float_string(float_arg(args, 2)?))
}
fn native_string_buffer_insert_double(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    insert(vm, args, 1, &java_double_string(double_arg(args, 2)?))
}
fn native_string_buffer_insert_object(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = object_to_string(vm, args.get(2).unwrap_or(&Value::Null))?;
    insert(vm, args, 1, &text)
}
fn native_string_buffer_insert_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = string_or_null(vm, args.get(2));
    insert(vm, args, 1, &text)
}
fn native_string_buffer_insert_char_array(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let chars = char_array(vm, args.get(2).unwrap_or(&Value::Null))?;
    insert(vm, args, 1, &from_java_chars(&chars))
}

fn native_string_buffer_delete(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let start = int_arg(args, 1)?;
    let end = int_arg(args, 2)?;
    let mut chars = sb_chars(vm, &this)?;
    if start < 0 || end < start || start as usize > chars.len() {
        return Err(throw_java(
            vm,
            super::super::STRING_INDEX_OUT_OF_BOUNDS,
            None,
        ));
    }
    let end = end.min(chars.len() as i32) as usize;
    chars.drain(start as usize..end);
    sb_set(vm, &this, from_java_chars(&chars))?;
    Ok(this)
}

fn native_string_buffer_delete_char_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let index = int_arg(args, 1)?;
    let mut chars = sb_chars(vm, &this)?;
    if index < 0 || index as usize >= chars.len() {
        return Err(throw_java(
            vm,
            super::super::STRING_INDEX_OUT_OF_BOUNDS,
            None,
        ));
    }
    chars.remove(index as usize);
    sb_set(vm, &this, from_java_chars(&chars))?;
    Ok(this)
}

fn append(vm: &mut Vm<'_>, args: &[Value], text: &str) -> NativeResult {
    let this = receiver(args)?;
    sb_append(vm, &this, text)?;
    Ok(this)
}
fn insert(vm: &mut Vm<'_>, args: &[Value], offset_index: usize, text: &str) -> NativeResult {
    let this = receiver(args)?;
    let offset = int_arg(args, offset_index)?;
    sb_insert(vm, &this, offset, text)?;
    Ok(this)
}
fn string_or_null(vm: &Vm<'_>, value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "null".into(),
        Some(v) => string_value(vm, v).unwrap_or_else(|_| "null".into()),
    }
}

fn sb_get(vm: &Vm<'_>, obj: &Value) -> Result<String, InterpError> {
    string_value(vm, &super::super::get_field(vm, obj, "value"))
}
fn sb_set(vm: &mut Vm<'_>, obj: &Value, s: String) -> Result<(), InterpError> {
    let value = alloc_string(vm, s)?;
    set_field(vm, obj, "value", value);
    Ok(())
}
fn sb_len(vm: &Vm<'_>, obj: &Value) -> Result<usize, InterpError> {
    Ok(super::super::utf16_len(&sb_get(vm, obj)?))
}
fn sb_chars(vm: &Vm<'_>, obj: &Value) -> Result<Vec<u16>, InterpError> {
    Ok(java_chars(&sb_get(vm, obj)?))
}

fn sb_append(vm: &mut Vm<'_>, obj: &Value, addition: &str) -> Result<(), InterpError> {
    let mut chars = sb_chars(vm, obj).unwrap_or_default();
    let mut addition = java_chars(addition);
    chars.append(&mut addition);
    sb_set(vm, obj, from_java_chars(&chars))?;
    let len = chars.len() as i32;
    if super::super::get_int(vm, obj, "capacity") < len {
        set_field(vm, obj, "capacity", Value::Int(len));
    }
    Ok(())
}

fn sb_insert(vm: &mut Vm<'_>, obj: &Value, offset: i32, addition: &str) -> Result<(), InterpError> {
    let chars = sb_chars(vm, obj)?;
    if offset < 0 || offset as usize > chars.len() {
        return Err(InterpError::ArrayIndexOutOfBounds {
            index: offset,
            length: chars.len(),
        });
    }
    let mut result = Vec::new();
    result.extend_from_slice(&chars[..offset as usize]);
    result.extend_from_slice(&java_chars(addition));
    result.extend_from_slice(&chars[offset as usize..]);
    sb_set(vm, obj, from_java_chars(&result))?;
    Ok(())
}

fn char_array(vm: &Vm<'_>, value: &Value) -> Result<Vec<u16>, InterpError> {
    if matches!(value, Value::Null) {
        return Err(InterpError::NullReference { pc: 0 });
    }
    match vm.heap().get(obj_ref(value)?) {
        Some(HeapEntry::Array(a)) if a.kind == ArrayKind::Char => Ok(a
            .elements
            .iter()
            .map(|v| v.as_int().unwrap_or(0) as u16)
            .collect()),
        _ => Err(InterpError::NullReference { pc: 0 }),
    }
}

fn write_char_array(
    vm: &mut Vm<'_>,
    dst: &Value,
    dst_begin: i32,
    chars: &[u16],
) -> Result<(), InterpError> {
    let r = obj_ref(dst)?;
    let Some(HeapEntry::Array(a)) = vm.heap_mut().get_mut(r) else {
        return Err(InterpError::NullReference { pc: 0 });
    };
    if dst_begin < 0 || dst_begin as usize + chars.len() > a.elements.len() {
        return Err(InterpError::ArrayIndexOutOfBounds {
            index: dst_begin,
            length: a.elements.len(),
        });
    }
    for (i, c) in chars.iter().enumerate() {
        a.elements[dst_begin as usize + i] = Value::Int(i32::from(*c));
    }
    Ok(())
}
