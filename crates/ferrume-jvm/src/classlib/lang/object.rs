//! `java.lang.Object` and `java.lang.Class` natives. No #5 shim remains.

use crate::interpreter::{InterpError, InvokeKindKind, Value, Vm};

use super::super::{
    NativeResult, alloc_string, class_name, default_object_to_string, get_field, identity_hash,
    receiver, set_field, set_string_field, throw_java,
};

pub(crate) fn register(vm: &mut Vm<'_>) {
    let object = super::OBJECT;
    vm.register_native(
        object,
        "getClass",
        "()Ljava/lang/Class;",
        native_object_get_class,
    );
    vm.register_native(object, "hashCode", "()I", native_object_hash_code);
    vm.register_native(
        object,
        "equals",
        "(Ljava/lang/Object;)Z",
        native_object_equals,
    );
    vm.register_native(
        object,
        "toString",
        "()Ljava/lang/String;",
        native_object_to_string,
    );
    vm.register_native(object, "notify", "()V", native_object_notify);
    vm.register_native(object, "notifyAll", "()V", native_object_notify_all);
    vm.register_native(object, "wait", "()V", native_object_wait);
    vm.register_native(object, "wait", "(J)V", native_object_wait);
    vm.register_native(object, "wait", "(JI)V", native_object_wait);

    let class = "java/lang/Class";
    vm.register_native(
        class,
        "forName",
        "(Ljava/lang/String;)Ljava/lang/Class;",
        native_class_for_name,
    );
    vm.register_native(
        class,
        "getName",
        "()Ljava/lang/String;",
        native_class_get_name,
    );
    vm.register_native(
        class,
        "toString",
        "()Ljava/lang/String;",
        native_class_to_string,
    );
    vm.register_native(class, "isInterface", "()Z", native_class_is_interface);
    vm.register_native(class, "isArray", "()Z", native_class_is_array);
    vm.register_native(
        class,
        "isInstance",
        "(Ljava/lang/Object;)Z",
        native_class_is_instance,
    );
    vm.register_native(
        class,
        "isAssignableFrom",
        "(Ljava/lang/Class;)Z",
        native_class_is_assignable_from,
    );
    vm.register_native(
        class,
        "newInstance",
        "()Ljava/lang/Object;",
        native_class_new_instance,
    );
}

fn native_object_get_class(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    class_object(vm, &class_name(vm, &this))
}

fn native_object_hash_code(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(identity_hash(vm, &receiver(args)?)))
}

fn native_object_equals(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(i32::from(
        this == args.get(1).cloned().unwrap_or(Value::Null),
    )))
}

fn native_object_to_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    alloc_string(vm, default_object_to_string(vm, &receiver(args)?))
}

fn native_object_notify(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let object = receiver(args)?;
    vm.notify_current(&object, false).map_err(|_| {
        throw_java(
            vm,
            super::super::ILLEGAL_MONITOR_STATE,
            Some("not owner".into()),
        )
    })?;
    Ok(Value::Null)
}

fn native_object_notify_all(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let object = receiver(args)?;
    vm.notify_current(&object, true).map_err(|_| {
        throw_java(
            vm,
            super::super::ILLEGAL_MONITOR_STATE,
            Some("not owner".into()),
        )
    })?;
    Ok(Value::Null)
}

fn native_object_wait(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let object = receiver(args)?;
    let millis = args
        .get(1)
        .map(|value| value.as_long())
        .transpose()
        .map_err(|_| super::super::native_error("expected long argument"))?
        .unwrap_or(0);
    if millis < 0 {
        return Err(throw_java(
            vm,
            super::super::ILLEGAL_ARGUMENT,
            Some("timeout < 0".into()),
        ));
    }
    let nanos = args
        .get(2)
        .map(|value| value.as_int())
        .transpose()
        .map_err(|_| super::super::native_error("expected int argument"))?
        .unwrap_or(0);
    if !(0..=999_999).contains(&nanos) {
        return Err(throw_java(vm, super::super::ILLEGAL_ARGUMENT, None));
    }
    vm.wait_current(&object, millis as u64, nanos as u32)
        .map_err(|error| match error {
            InterpError::Monitor { .. } => throw_java(
                vm,
                super::super::ILLEGAL_MONITOR_STATE,
                Some("not owner".into()),
            ),
            other => other,
        })?;
    Ok(Value::Null)
}

fn native_class_for_name(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let name = super::super::string_arg(vm, args, 0)?;
    let internal = name.replace('.', "/");
    if !internal.starts_with('[') {
        vm.new_object(&internal)
            .map_err(|_| throw_java(vm, "java/lang/ClassNotFoundException", Some(name.clone())))?;
    }
    class_object(vm, &internal)
}

fn native_class_get_name(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let name = get_field(vm, &receiver(args)?, "name");
    let name = super::super::string_value(vm, &name)?;
    alloc_string(vm, name)
}

fn native_class_to_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let name = native_class_get_name(vm, args)?;
    let name = super::super::string_value(vm, &name)?;
    let kind = if bool_field(vm, &receiver(args)?, "interface") {
        "interface "
    } else {
        "class "
    };
    alloc_string(vm, format!("{kind}{name}"))
}

fn native_class_is_interface(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(bool_field(
        vm,
        &receiver(args)?,
        "interface",
    ))))
}
fn native_class_is_array(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(bool_field(
        vm,
        &receiver(args)?,
        "array",
    ))))
}

fn native_class_is_instance(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let target = class_string(vm, &receiver(args)?)?.replace('.', "/");
    Ok(Value::Int(i32::from(vm.is_instance_of(
        args.get(1).unwrap_or(&Value::Null),
        &target,
    ))))
}

fn native_class_is_assignable_from(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let target = class_string(vm, &receiver(args)?)?.replace('.', "/");
    let source = class_string(vm, args.get(1).unwrap_or(&Value::Null))?.replace('.', "/");
    let yes = target == source
        || vm.is_subclass_of(&source, &target)
        || (target.starts_with('[') && source.starts_with('['));
    Ok(Value::Int(i32::from(yes)))
}

fn native_class_new_instance(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let name = class_string(vm, &receiver(args)?)?.replace('.', "/");
    let obj = vm
        .new_object(&name)
        .map_err(|_| throw_java(vm, "java/lang/InstantiationException", None))?;
    vm.invoke_virtual(
        &name,
        "<init>",
        "()V",
        obj.clone(),
        vec![],
        InvokeKindKind::Special,
    )?;
    Ok(obj)
}

fn class_object(vm: &mut Vm<'_>, internal: &str) -> Result<Value, InterpError> {
    let class = Value::Reference(
        vm.heap_mut()
            .alloc_object("java/lang/Class".into(), Default::default())?,
    );
    set_string_field(vm, &class, "name", internal.replace('/', "."))?;
    set_field(
        vm,
        &class,
        "array",
        Value::Int(i32::from(internal.starts_with('['))),
    );
    set_field(vm, &class, "interface", Value::Int(0));
    Ok(class)
}

fn class_string(vm: &mut Vm<'_>, value: &Value) -> Result<String, InterpError> {
    super::super::string_value(vm, &get_field(vm, value, "name"))
}

fn bool_field(vm: &mut Vm<'_>, value: &Value, name: &str) -> bool {
    get_field(vm, value, name).as_int().unwrap_or(0) != 0
}
