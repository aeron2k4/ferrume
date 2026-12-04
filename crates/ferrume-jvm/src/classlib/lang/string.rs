//! `java.lang.String` natives and UTF-16/UTF-8 helpers. Clean-room CLDC 1.1.

use crate::interpreter::ObjRef;
use crate::interpreter::heap::{ArrayKind, HeapEntry};
use crate::interpreter::{InterpError, Value, Vm};

use super::super::{
    INDEX_OUT_OF_BOUNDS, NativeResult, STRING, STRING_BUFFER, STRING_INDEX_OUT_OF_BOUNDS,
    UNSUPPORTED_ENCODING, alloc_string, from_java_chars, int_arg, java_chars, java_double_string,
    java_float_string, obj_ref, object_to_string, receiver, set_heap_string, string_value,
    throw_java, utf16_at, utf16_len,
};

pub(crate) fn register(vm: &mut Vm<'_>) {
    vm.register_native(STRING, "<init>", "()V", native_string_init);
    vm.register_native(
        STRING,
        "<init>",
        "(Ljava/lang/String;)V",
        native_string_init,
    );
    vm.register_native(
        STRING,
        "<init>",
        "(Ljava/lang/StringBuffer;)V",
        native_string_init,
    );
    vm.register_native(STRING, "<init>", "([C)V", native_string_init);
    vm.register_native(STRING, "<init>", "([CII)V", native_string_init);
    vm.register_native(STRING, "<init>", "([B)V", native_string_init);
    vm.register_native(STRING, "<init>", "([BII)V", native_string_init);
    vm.register_native(
        STRING,
        "<init>",
        "([BLjava/lang/String;)V",
        native_string_init,
    );
    vm.register_native(
        STRING,
        "<init>",
        "([BIILjava/lang/String;)V",
        native_string_init,
    );
    vm.register_native(STRING, "length", "()I", native_string_length);
    vm.register_native(STRING, "charAt", "(I)C", native_string_char_at);
    vm.register_native(STRING, "getChars", "(II[CI)V", native_string_get_chars);
    vm.register_native(STRING, "getBytes", "()[B", native_string_get_bytes);
    vm.register_native(
        STRING,
        "getBytes",
        "(Ljava/lang/String;)[B",
        native_string_get_bytes,
    );
    vm.register_native(
        STRING,
        "equals",
        "(Ljava/lang/Object;)Z",
        native_string_equals,
    );
    vm.register_native(
        STRING,
        "equalsIgnoreCase",
        "(Ljava/lang/String;)Z",
        native_string_equals_ignore_case,
    );
    vm.register_native(
        STRING,
        "compareTo",
        "(Ljava/lang/String;)I",
        native_string_compare_to,
    );
    vm.register_native(
        STRING,
        "regionMatches",
        "(ZILjava/lang/String;II)Z",
        native_string_region_matches,
    );
    vm.register_native(
        STRING,
        "startsWith",
        "(Ljava/lang/String;)Z",
        native_string_starts_with,
    );
    vm.register_native(
        STRING,
        "startsWith",
        "(Ljava/lang/String;I)Z",
        native_string_starts_with,
    );
    vm.register_native(
        STRING,
        "endsWith",
        "(Ljava/lang/String;)Z",
        native_string_ends_with,
    );
    vm.register_native(STRING, "hashCode", "()I", native_string_hash_code);
    vm.register_native(STRING, "indexOf", "(I)I", native_string_index_of_char);
    vm.register_native(STRING, "indexOf", "(II)I", native_string_index_of_char);
    vm.register_native(
        STRING,
        "indexOf",
        "(Ljava/lang/String;)I",
        native_string_index_of_string,
    );
    vm.register_native(
        STRING,
        "indexOf",
        "(Ljava/lang/String;I)I",
        native_string_index_of_string,
    );
    vm.register_native(
        STRING,
        "lastIndexOf",
        "(I)I",
        native_string_last_index_of_char,
    );
    vm.register_native(
        STRING,
        "lastIndexOf",
        "(II)I",
        native_string_last_index_of_char,
    );
    vm.register_native(
        STRING,
        "substring",
        "(I)Ljava/lang/String;",
        native_string_substring,
    );
    vm.register_native(
        STRING,
        "substring",
        "(II)Ljava/lang/String;",
        native_string_substring,
    );
    vm.register_native(
        STRING,
        "concat",
        "(Ljava/lang/String;)Ljava/lang/String;",
        native_string_concat,
    );
    vm.register_native(
        STRING,
        "replace",
        "(CC)Ljava/lang/String;",
        native_string_replace,
    );
    vm.register_native(
        STRING,
        "toLowerCase",
        "()Ljava/lang/String;",
        native_string_to_lower_case,
    );
    vm.register_native(
        STRING,
        "toUpperCase",
        "()Ljava/lang/String;",
        native_string_to_upper_case,
    );
    vm.register_native(STRING, "trim", "()Ljava/lang/String;", native_string_trim);
    vm.register_native(
        STRING,
        "toString",
        "()Ljava/lang/String;",
        native_string_to_string,
    );
    vm.register_native(STRING, "toCharArray", "()[C", native_string_to_char_array);
    vm.register_native(
        STRING,
        "valueOf",
        "(Z)Ljava/lang/String;",
        native_string_value_of_boolean,
    );
    vm.register_native(
        STRING,
        "valueOf",
        "(C)Ljava/lang/String;",
        native_string_value_of_char,
    );
    vm.register_native(
        STRING,
        "valueOf",
        "([C)Ljava/lang/String;",
        native_string_value_of_char_array,
    );
    vm.register_native(
        STRING,
        "valueOf",
        "([CII)Ljava/lang/String;",
        native_string_value_of_char_array_range,
    );
    vm.register_native(
        STRING,
        "valueOf",
        "(D)Ljava/lang/String;",
        native_string_value_of_double,
    );
    vm.register_native(
        STRING,
        "valueOf",
        "(F)Ljava/lang/String;",
        native_string_value_of_float,
    );
    vm.register_native(
        STRING,
        "valueOf",
        "(I)Ljava/lang/String;",
        native_string_value_of_int,
    );
    vm.register_native(
        STRING,
        "valueOf",
        "(J)Ljava/lang/String;",
        native_string_value_of_long,
    );
    vm.register_native(
        STRING,
        "valueOf",
        "(Ljava/lang/Object;)Ljava/lang/String;",
        native_string_value_of_object,
    );
    vm.register_native(
        STRING,
        "intern",
        "()Ljava/lang/String;",
        native_string_intern,
    );
}

fn native_string_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let value = constructor_string(vm, args)?;
    set_heap_string(vm, &this, value);
    Ok(Value::Null)
}

fn constructor_string(vm: &mut Vm<'_>, args: &[Value]) -> Result<String, InterpError> {
    match args.len().saturating_sub(1) {
        0 => Ok(String::new()),
        1 => {
            let source = args.get(1).cloned().unwrap_or(Value::Null);
            if matches!(source, Value::Null) {
                return Err(InterpError::NullReference { pc: 0 });
            }
            match vm.heap().get(obj_ref(&source)?) {
                Some(HeapEntry::String(_)) => string_value(vm, &source),
                Some(HeapEntry::Object(o)) if o.class_name == STRING_BUFFER => {
                    let value = o.fields.get("value").cloned().unwrap_or(Value::Null);
                    string_value(vm, &value)
                }
                Some(HeapEntry::Array(a)) => {
                    if a.kind == ArrayKind::Char {
                        Ok(from_java_chars(&array_ints(a)))
                    } else {
                        bytes_to_string(&array_bytes(a), "UTF-8").map_err(|_| throw_unsupported(vm))
                    }
                }
                _ => string_value(vm, &source),
            }
        }
        2 => {
            let source = args.get(1).cloned().unwrap_or(Value::Null);
            let enc = string_value(vm, args.get(2).unwrap_or(&Value::Null))?;
            let (bytes, _) = byte_array(vm, &source)?;
            bytes_to_string(&bytes, &enc).map_err(|_| throw_unsupported(vm))
        }
        3 => {
            let source = args.get(1).cloned().unwrap_or(Value::Null);
            let off = int_arg(args, 2)?;
            let count = int_arg(args, 3)?;
            let enc = if args.len() >= 5 {
                Some(string_value(vm, args.get(4).unwrap_or(&Value::Null))?)
            } else {
                None
            };
            subarray_string(vm, &source, off, count, enc.as_deref())
        }
        _ => Ok(String::new()),
    }
}

fn throw_unsupported(vm: &mut Vm<'_>) -> InterpError {
    throw_java(vm, UNSUPPORTED_ENCODING, None)
}

fn byte_array(vm: &Vm<'_>, source: &Value) -> Result<(Vec<u8>, usize), InterpError> {
    match vm.heap().get(obj_ref(source)?) {
        Some(HeapEntry::Array(a)) => Ok((array_bytes(a), a.elements.len())),
        _ => Err(InterpError::NullReference { pc: 0 }),
    }
}

fn subarray_string(
    vm: &mut Vm<'_>,
    source: &Value,
    off: i32,
    count: i32,
    enc: Option<&str>,
) -> Result<String, InterpError> {
    if off < 0 || count < 0 {
        return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
    }
    match vm.heap().get(obj_ref(source)?) {
        Some(HeapEntry::Array(a)) => {
            let len = a.elements.len();
            let off = off as usize;
            let count = count as usize;
            if off.checked_add(count).is_none_or(|end| end > len) {
                return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
            }
            if a.kind == ArrayKind::Char {
                Ok(from_java_chars(&array_ints(a)[off..off + count]))
            } else {
                let bytes = array_bytes(a);
                bytes_to_string(&bytes[off..off + count], enc.unwrap_or("UTF-8"))
                    .map_err(|_| throw_unsupported(vm))
            }
        }
        _ => Err(InterpError::NullReference { pc: 0 }),
    }
}

fn native_string_length(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(
        utf16_len(&string_value(vm, &receiver(args)?)?) as i32
    ))
}

fn native_string_char_at(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = string_value(vm, &receiver(args)?)?;
    let index = int_arg(args, 1)?;
    if index < 0 || index as usize >= utf16_len(&s) {
        return Err(throw_java(vm, STRING_INDEX_OUT_OF_BOUNDS, None));
    }
    Ok(Value::Int(i32::from(
        utf16_at(&s, index as usize).unwrap_or(0),
    )))
}

fn native_string_get_chars(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    let begin = int_arg(args, 1)?;
    let end = int_arg(args, 2)?;
    let dst_begin = int_arg(args, 4)?;
    if begin < 0 || end < begin || end as usize > s.len() {
        return Err(throw_java(vm, STRING_INDEX_OUT_OF_BOUNDS, None));
    }
    write_char_array(
        vm,
        args.get(3).unwrap_or(&Value::Null),
        dst_begin,
        &s[begin as usize..end as usize],
    )?;
    Ok(Value::Null)
}

fn native_string_get_bytes(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = string_value(vm, &receiver(args)?)?;
    let enc = if args.len() >= 2 {
        super::super::string_arg(vm, args, 1)?
    } else {
        "UTF-8".into()
    };
    let bytes = string_to_bytes(&s, &enc).map_err(|_| throw_unsupported(vm))?;
    Ok(Value::Reference(
        vm.heap_mut().alloc_array(
            ArrayKind::Byte,
            None,
            bytes
                .into_iter()
                .map(|b| Value::Int(i32::from(b as i8)))
                .collect(),
        ),
    ))
}

fn native_string_equals(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = string_value(vm, &receiver(args)?)?;
    let other = args.get(1).cloned().unwrap_or(Value::Null);
    let equal = match &other {
        Value::Reference(r) => match vm.heap().get(*r) {
            Some(HeapEntry::String(s)) => *s == this,
            Some(HeapEntry::Object(o)) if o.class_name == STRING => {
                string_value(vm, &other).unwrap_or_default() == this
            }
            _ => false,
        },
        _ => false,
    };
    Ok(Value::Int(i32::from(equal)))
}

fn native_string_equals_ignore_case(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let a = string_value(vm, &receiver(args)?)?;
    let b = super::super::string_arg(vm, args, 1)?;
    let ok = java_chars(&a).len() == java_chars(&b).len()
        && a.to_lowercase() == b.to_lowercase()
        && a.to_uppercase() == b.to_uppercase();
    Ok(Value::Int(i32::from(ok)))
}

fn native_string_compare_to(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let a = java_chars(&string_value(vm, &receiver(args)?)?);
    let b = java_chars(&super::super::string_arg(vm, args, 1)?);
    for i in 0..a.len().min(b.len()) {
        if a[i] != b[i] {
            return Ok(Value::Int(i32::from(a[i]) - i32::from(b[i])));
        }
    }
    Ok(Value::Int(a.len() as i32 - b.len() as i32))
}

fn native_string_region_matches(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let a = java_chars(&string_value(vm, &receiver(args)?)?);
    let ignore = super::super::bool_arg(args, 1);
    let toffset = int_arg(args, 2)?;
    let b = java_chars(&super::super::string_arg(vm, args, 3)?);
    let ooffset = int_arg(args, 4)?;
    let len = int_arg(args, 5)?;
    if toffset < 0 || ooffset < 0 || len < 0 {
        return Ok(Value::Int(0));
    }
    let (t, o, n) = (toffset as usize, ooffset as usize, len as usize);
    if t.checked_add(n).is_none_or(|x| x > a.len()) || o.checked_add(n).is_none_or(|x| x > b.len())
    {
        return Ok(Value::Int(0));
    }
    for i in 0..n {
        if !chars_equal(a[t + i], b[o + i], ignore) {
            return Ok(Value::Int(0));
        }
    }
    Ok(Value::Int(1))
}

fn chars_equal(a: u16, b: u16, ignore_case: bool) -> bool {
    if a == b {
        return true;
    }
    if !ignore_case {
        return false;
    }
    let ca = char::from_u32(u32::from(a));
    let cb = char::from_u32(u32::from(b));
    ca.zip(cb).is_some_and(|(a, b)| {
        a.to_lowercase().to_string() == b.to_lowercase().to_string()
            || a.to_uppercase().to_string() == b.to_uppercase().to_string()
    })
}

fn native_string_starts_with(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    let prefix = java_chars(&super::super::string_arg(vm, args, 1)?);
    let offset = if args.len() >= 3 {
        int_arg(args, 2)?
    } else {
        0
    };
    if offset < 0 || offset as usize > s.len() {
        return Ok(Value::Int(0));
    }
    let offset = offset as usize;
    let ok = offset + prefix.len() <= s.len() && s[offset..offset + prefix.len()] == prefix;
    Ok(Value::Int(i32::from(ok)))
}

fn native_string_ends_with(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    let suffix = java_chars(&super::super::string_arg(vm, args, 1)?);
    let ok = suffix.len() <= s.len() && s[s.len() - suffix.len()..] == suffix;
    Ok(Value::Int(i32::from(ok)))
}

fn native_string_hash_code(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let mut hash = 0i32;
    for c in java_chars(&string_value(vm, &receiver(args)?)?) {
        hash = hash.wrapping_mul(31).wrapping_add(i32::from(c));
    }
    Ok(Value::Int(hash))
}

fn native_string_index_of_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    let ch = int_arg(args, 1)?;
    let from = if args.len() >= 3 {
        int_arg(args, 2)?.max(0) as usize
    } else {
        0
    };
    for (i, &c) in s.iter().enumerate().skip(from) {
        if i32::from(c) == ch {
            return Ok(Value::Int(i as i32));
        }
    }
    Ok(Value::Int(-1))
}

fn native_string_index_of_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    let needle = java_chars(&super::super::string_arg(vm, args, 1)?);
    let from = if args.len() >= 3 {
        int_arg(args, 2)?.max(0) as usize
    } else {
        0
    };
    if from > s.len() {
        return Ok(Value::Int(-1));
    }
    if needle.is_empty() {
        return Ok(Value::Int(from.min(s.len()) as i32));
    }
    if needle.len() > s.len().saturating_sub(from) {
        return Ok(Value::Int(-1));
    }
    for i in from..=s.len() - needle.len() {
        if s[i..i + needle.len()] == needle {
            return Ok(Value::Int(i as i32));
        }
    }
    Ok(Value::Int(-1))
}

fn native_string_last_index_of_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    let ch = int_arg(args, 1)?;
    let mut i = if args.len() >= 3 {
        int_arg(args, 2)?
    } else {
        s.len() as i32 - 1
    };
    if i < 0 {
        return Ok(Value::Int(-1));
    }
    i = i.min(s.len() as i32 - 1);
    while i >= 0 {
        if i32::from(s[i as usize]) == ch {
            return Ok(Value::Int(i));
        }
        i -= 1;
    }
    Ok(Value::Int(-1))
}

fn native_string_substring(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    let begin = int_arg(args, 1)?;
    let end = if args.len() >= 3 {
        int_arg(args, 2)?
    } else {
        s.len() as i32
    };
    if begin < 0 || end < begin || end as usize > s.len() {
        return Err(throw_java(vm, STRING_INDEX_OUT_OF_BOUNDS, None));
    }
    Ok(alloc_string(
        vm,
        from_java_chars(&s[begin as usize..end as usize]),
    ))
}

fn native_string_concat(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let a = string_value(vm, &receiver(args)?)?;
    let b = super::super::string_arg(vm, args, 1)?;
    Ok(alloc_string(vm, format!("{a}{b}")))
}

fn native_string_replace(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = string_value(vm, &receiver(args)?)?;
    let old = int_arg(args, 1)?;
    let new = int_arg(args, 2)? as u16;
    let mut chars = java_chars(&s);
    for c in &mut chars {
        if i32::from(*c) == old {
            *c = new;
        }
    }
    Ok(alloc_string(vm, from_java_chars(&chars)))
}

fn native_string_to_lower_case(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(
        vm,
        string_value(vm, &receiver(args)?)?.to_lowercase(),
    ))
}
fn native_string_to_upper_case(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(
        vm,
        string_value(vm, &receiver(args)?)?.to_uppercase(),
    ))
}
fn native_string_to_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(vm, string_value(vm, &receiver(args)?)?))
}

fn native_string_trim(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    let mut start = 0;
    let mut end = s.len();
    while start < end && s[start] <= 0x20 {
        start += 1;
    }
    while end > start && s[end - 1] <= 0x20 {
        end -= 1;
    }
    Ok(alloc_string(vm, from_java_chars(&s[start..end])))
}

fn native_string_to_char_array(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = java_chars(&string_value(vm, &receiver(args)?)?);
    Ok(Value::Reference(vm.heap_mut().alloc_array(
        ArrayKind::Char,
        None,
        s.into_iter().map(|c| Value::Int(i32::from(c))).collect(),
    )))
}

fn native_string_value_of_boolean(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(
        vm,
        if super::super::bool_arg(args, 0) {
            "true"
        } else {
            "false"
        },
    ))
}
fn native_string_value_of_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(
        vm,
        from_java_chars(&[int_arg(args, 0)? as u16]),
    ))
}
fn native_string_value_of_int(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(vm, int_arg(args, 0)?.to_string()))
}
fn native_string_value_of_long(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(
        vm,
        super::super::long_arg(args, 0)?.to_string(),
    ))
}
fn native_string_value_of_float(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(
        vm,
        java_float_string(super::super::float_arg(args, 0)?),
    ))
}
fn native_string_value_of_double(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(alloc_string(
        vm,
        java_double_string(super::super::double_arg(args, 0)?),
    ))
}

fn native_string_value_of_char_array(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let data = args.first().cloned().unwrap_or(Value::Null);
    if matches!(data, Value::Null) {
        return Err(InterpError::NullReference { pc: 0 });
    }
    match vm.heap().get(obj_ref(&data)?) {
        Some(HeapEntry::Array(a)) => Ok(alloc_string(vm, from_java_chars(&array_ints(a)))),
        _ => Err(InterpError::NullReference { pc: 0 }),
    }
}

fn native_string_value_of_char_array_range(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let data = args.first().cloned().unwrap_or(Value::Null);
    if matches!(data, Value::Null) {
        return Err(InterpError::NullReference { pc: 0 });
    }
    let offset = int_arg(args, 1)?;
    let count = int_arg(args, 2)?;
    match vm.heap().get(obj_ref(&data)?) {
        Some(HeapEntry::Array(a)) => {
            let chars = array_ints(a);
            if offset < 0 || count < 0 || offset as usize + count as usize > chars.len() {
                return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
            }
            Ok(alloc_string(
                vm,
                from_java_chars(&chars[offset as usize..offset as usize + count as usize]),
            ))
        }
        _ => Err(InterpError::NullReference { pc: 0 }),
    }
}

fn native_string_value_of_object(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = object_to_string(vm, args.first().unwrap_or(&Value::Null))?;
    Ok(alloc_string(vm, text))
}

fn native_string_intern(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let s = string_value(vm, &receiver(args)?)?;
    for (i, entry) in vm.heap().entries().iter().enumerate() {
        if let HeapEntry::String(existing) = entry
            && existing == &s
        {
            return Ok(Value::Reference(ObjRef(i)));
        }
    }
    Ok(alloc_string(vm, s))
}

pub(crate) fn array_ints(a: &crate::interpreter::heap::Array) -> Vec<u16> {
    a.elements
        .iter()
        .map(|v| v.as_int().unwrap_or(0) as u16)
        .collect()
}
pub(crate) fn array_bytes(a: &crate::interpreter::heap::Array) -> Vec<u8> {
    a.elements
        .iter()
        .map(|v| v.as_int().unwrap_or(0) as i8 as u8)
        .collect()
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

pub(crate) fn bytes_to_string(bytes: &[u8], enc: &str) -> Result<String, ()> {
    match normalize_encoding(enc) {
        e if e == "UTF-8" => Ok(String::from_utf8_lossy(bytes).into_owned()),
        e if e == "ISO-8859-1" => Ok(bytes.iter().map(|b| char::from(*b)).collect()),
        e if e == "US-ASCII" => Ok(bytes
            .iter()
            .map(|b| {
                if b.is_ascii() {
                    char::from(*b)
                } else {
                    '\u{FFFD}'
                }
            })
            .collect()),
        _ => Err(()),
    }
}

pub(crate) fn string_to_bytes(s: &str, enc: &str) -> Result<Vec<u8>, ()> {
    match normalize_encoding(enc) {
        e if e == "UTF-8" => Ok(s.as_bytes().to_vec()),
        e if e == "ISO-8859-1" => Ok(s
            .chars()
            .map(|c| if (c as u32) <= 0xFF { c as u8 } else { b'?' })
            .collect()),
        e if e == "US-ASCII" => Ok(s
            .chars()
            .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
            .collect()),
        _ => Err(()),
    }
}

fn normalize_encoding(enc: &str) -> String {
    let e = enc.trim().to_ascii_uppercase().replace('_', "-");
    match e.as_str() {
        "UTF8" | "UTF-8" => "UTF-8".into(),
        "ISO8859-1" | "ISO-8859-1" | "8859-1" | "LATIN1" => "ISO-8859-1".into(),
        "ASCII" | "US-ASCII" => "US-ASCII".into(),
        _ => e,
    }
}
