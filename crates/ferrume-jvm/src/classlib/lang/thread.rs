//! `java.lang.Thread` API only. Green-thread scheduling is explicitly #9.

use crate::interpreter::{Value, Vm};

use super::super::{
    ILLEGAL_ARGUMENT, ILLEGAL_THREAD_STATE, NativeResult, alloc_string, get_field, get_int,
    int_arg, long_arg, native_error, receiver, set_field, string_value, throw_java,
};

pub(crate) fn register(vm: &mut Vm<'_>) {
    let thread = "java/lang/Thread";
    vm.register_native(thread, "<init>", "()V", native_thread_init);
    vm.register_native(
        thread,
        "<init>",
        "(Ljava/lang/String;)V",
        native_thread_init,
    );
    vm.register_native(
        thread,
        "<init>",
        "(Ljava/lang/Runnable;)V",
        native_thread_init,
    );
    vm.register_native(
        thread,
        "<init>",
        "(Ljava/lang/Runnable;Ljava/lang/String;)V",
        native_thread_init,
    );
    vm.register_native(
        thread,
        "currentThread",
        "()Ljava/lang/Thread;",
        native_thread_current,
    );
    vm.register_native(thread, "activeCount", "()I", native_thread_active_count);
    vm.register_native(
        thread,
        "getName",
        "()Ljava/lang/String;",
        native_thread_get_name,
    );
    vm.register_native(thread, "getPriority", "()I", native_thread_get_priority);
    vm.register_native(thread, "setPriority", "(I)V", native_thread_set_priority);
    vm.register_native(thread, "interrupt", "()V", native_thread_interrupt);
    vm.register_native(thread, "isAlive", "()Z", native_thread_is_alive);
    vm.register_native(thread, "join", "()V", native_thread_join);
    vm.register_native(thread, "run", "()V", native_thread_run);
    vm.register_native(thread, "sleep", "(J)V", native_thread_sleep);
    vm.register_native(thread, "start", "()V", native_thread_start);
    vm.register_native(
        thread,
        "toString",
        "()Ljava/lang/String;",
        native_thread_to_string,
    );
    vm.register_native(thread, "yield", "()V", native_thread_yield);
}

fn native_thread_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let mut target = Value::Null;
    let mut name = "Thread".to_owned();
    let argc = args.len().saturating_sub(1);
    if argc == 1 {
        match args.get(1).cloned().unwrap_or(Value::Null) {
            Value::Null => {}
            Value::Reference(r)
                if vm.heap().class_name_of(r).as_deref() == Some("java/lang/String") =>
            {
                name = string_value(vm, &Value::Reference(r))?
            }
            v => target = v,
        }
    } else if argc == 2 {
        target = args.get(1).cloned().unwrap_or(Value::Null);
        if !matches!(target, Value::Null) {
            name = super::super::string_arg(vm, args, 2)?;
        }
    }
    let name_ref = alloc_string(vm, name)?;
    set_field(vm, &this, "name", name_ref);
    set_field(vm, &this, "priority", Value::Int(5));
    set_field(vm, &this, "target", target);
    set_field(vm, &this, "alive", Value::Int(0));
    set_field(vm, &this, "started", Value::Int(0));
    set_field(vm, &this, "interrupted", Value::Int(0));
    Ok(Value::Null)
}

fn native_thread_current(vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    if !matches!(vm.current_thread(), Value::Reference(_)) {
        let thread = Value::Reference(
            vm.heap_mut()
                .alloc_object("java/lang/Thread".into(), Default::default())?,
        );
        let name = alloc_string(vm, "main")?;
        set_field(vm, &thread, "name", name);
        set_field(vm, &thread, "priority", Value::Int(5));
        set_field(vm, &thread, "target", Value::Null);
        set_field(vm, &thread, "alive", Value::Int(1));
        set_field(vm, &thread, "started", Value::Int(1));
        set_field(vm, &thread, "interrupted", Value::Int(0));
        vm.set_current_thread(thread);
    }
    Ok(vm.current_thread().clone())
}

fn native_thread_active_count(vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Int(vm.active_thread_count() as i32))
}

fn native_thread_get_name(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let name = get_field(vm, &receiver(args)?, "name");
    if matches!(name, Value::Null) {
        alloc_string(vm, "Thread")
    } else {
        Ok(name)
    }
}

fn native_thread_get_priority(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(get_int(vm, &receiver(args)?, "priority")))
}

fn native_thread_set_priority(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let p = int_arg(args, 1)?;
    if !(1..=10).contains(&p) {
        return Err(throw_java(vm, ILLEGAL_ARGUMENT, Some("priority".into())));
    }
    set_field(vm, &receiver(args)?, "priority", Value::Int(p));
    Ok(Value::Null)
}

fn native_thread_is_alive(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(
        get_int(vm, &receiver(args)?, "alive") != 0,
    )))
}
fn native_thread_interrupt(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    set_field(vm, &receiver(args)?, "interrupted", Value::Int(1));
    Ok(Value::Null)
}
fn native_thread_join(_vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Null)
}

fn native_thread_sleep(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let millis = long_arg(args, 0)?;
    if millis < 0 {
        return Err(throw_java(vm, ILLEGAL_ARGUMENT, Some("timeout < 0".into())));
    }
    vm.sleep_current(millis as u64);
    Ok(Value::Null)
}

fn native_thread_start(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    if get_int(vm, &this, "started") != 0 {
        return Err(throw_java(
            vm,
            ILLEGAL_THREAD_STATE,
            Some("already started".into()),
        ));
    }
    vm.start_thread(this.clone())
        .map_err(|error| native_error(error.to_string()))?;
    set_field(vm, &this, "started", Value::Int(1));
    set_field(vm, &this, "alive", Value::Int(1));
    Ok(Value::Null)
}

fn native_thread_run(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let target = get_field(vm, &receiver(args)?, "target");
    if !matches!(target, Value::Null) {
        vm.run_thread_target(target)?;
    }
    Ok(Value::Null)
}

fn native_thread_to_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let name = get_field(vm, &this, "name");
    let name = if matches!(name, Value::Null) {
        "Thread".into()
    } else {
        string_value(vm, &name)?
    };
    let priority = get_int(vm, &this, "priority");
    alloc_string(vm, format!("Thread[{name},{priority}]"))
}

fn native_thread_yield(vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    vm.request_yield();
    Ok(Value::Null)
}
