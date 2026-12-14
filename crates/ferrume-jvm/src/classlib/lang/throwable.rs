//! `java.lang.Throwable` and CLDC exception hierarchy. No synthetic backtrace in #7.

use crate::interpreter::{Value, Vm};

use super::super::{
    NativeResult, alloc_string, class_name, get_field, receiver, set_field, string_value,
};
use super::emit;

const THROWABLE: &str = "java/lang/Throwable";

pub(crate) fn system_class(name: &str) -> Option<Vec<u8>> {
    match name {
        THROWABLE => Some(emit::throwable(THROWABLE, "java/lang/Object")),
        "java/lang/Exception" => Some(emit::throwable("java/lang/Exception", THROWABLE)),
        "java/lang/RuntimeException" => Some(emit::throwable(
            "java/lang/RuntimeException",
            "java/lang/Exception",
        )),
        "java/lang/Error" => Some(emit::throwable("java/lang/Error", THROWABLE)),
        "java/lang/VirtualMachineError" => Some(emit::throwable(
            "java/lang/VirtualMachineError",
            "java/lang/Error",
        )),
        "java/lang/NoClassDefFoundError" => Some(emit::throwable(
            "java/lang/NoClassDefFoundError",
            "java/lang/VirtualMachineError",
        )),
        "java/lang/OutOfMemoryError" => Some(emit::throwable(
            "java/lang/OutOfMemoryError",
            "java/lang/VirtualMachineError",
        )),
        "java/lang/ArithmeticException" => Some(emit::throwable(
            "java/lang/ArithmeticException",
            "java/lang/RuntimeException",
        )),
        "java/lang/ArrayIndexOutOfBoundsException" => Some(emit::throwable(
            "java/lang/ArrayIndexOutOfBoundsException",
            "java/lang/IndexOutOfBoundsException",
        )),
        "java/lang/ArrayStoreException" => Some(emit::throwable(
            "java/lang/ArrayStoreException",
            "java/lang/RuntimeException",
        )),
        "java/lang/ClassCastException" => Some(emit::throwable(
            "java/lang/ClassCastException",
            "java/lang/RuntimeException",
        )),
        "java/lang/ClassNotFoundException" => Some(emit::throwable(
            "java/lang/ClassNotFoundException",
            "java/lang/Exception",
        )),
        "java/lang/IllegalAccessException" => Some(emit::throwable(
            "java/lang/IllegalAccessException",
            "java/lang/Exception",
        )),
        "java/lang/IllegalArgumentException" => Some(emit::throwable(
            "java/lang/IllegalArgumentException",
            "java/lang/RuntimeException",
        )),
        "java/lang/IllegalMonitorStateException" => Some(emit::throwable(
            "java/lang/IllegalMonitorStateException",
            "java/lang/RuntimeException",
        )),
        "java/lang/IllegalStateException" => Some(emit::throwable(
            "java/lang/IllegalStateException",
            "java/lang/RuntimeException",
        )),
        "java/lang/IllegalThreadStateException" => Some(emit::throwable(
            "java/lang/IllegalThreadStateException",
            "java/lang/IllegalArgumentException",
        )),
        "java/lang/IndexOutOfBoundsException" => Some(emit::throwable(
            "java/lang/IndexOutOfBoundsException",
            "java/lang/RuntimeException",
        )),
        "java/lang/InstantiationException" => Some(emit::throwable(
            "java/lang/InstantiationException",
            "java/lang/Exception",
        )),
        "java/lang/InterruptedException" => Some(emit::throwable(
            "java/lang/InterruptedException",
            "java/lang/Exception",
        )),
        "java/lang/NegativeArraySizeException" => Some(emit::throwable(
            "java/lang/NegativeArraySizeException",
            "java/lang/RuntimeException",
        )),
        "java/lang/NullPointerException" => Some(emit::throwable(
            "java/lang/NullPointerException",
            "java/lang/RuntimeException",
        )),
        "java/lang/NumberFormatException" => Some(emit::throwable(
            "java/lang/NumberFormatException",
            "java/lang/IllegalArgumentException",
        )),
        "java/lang/SecurityException" => Some(emit::throwable(
            "java/lang/SecurityException",
            "java/lang/RuntimeException",
        )),
        "java/lang/StringIndexOutOfBoundsException" => Some(emit::throwable(
            "java/lang/StringIndexOutOfBoundsException",
            "java/lang/IndexOutOfBoundsException",
        )),
        _ => None,
    }
}

pub(crate) fn register(vm: &mut Vm<'_>) {
    for class in super::CLASS_NAMES.iter().filter(|n| {
        n.starts_with("java/lang/")
            && (n.contains("Exception") || n.ends_with("Error") || **n == THROWABLE)
    }) {
        register_throwable(vm, class);
    }
}

pub(crate) fn register_throwable(vm: &mut Vm<'_>, class: &str) {
    vm.register_native(class, "<init>", "()V", native_throwable_init);
    vm.register_native(
        class,
        "<init>",
        "(Ljava/lang/String;)V",
        native_throwable_init,
    );
    vm.register_native(
        class,
        "getMessage",
        "()Ljava/lang/String;",
        native_throwable_get_message,
    );
    vm.register_native(
        class,
        "toString",
        "()Ljava/lang/String;",
        native_throwable_to_string,
    );
    vm.register_native(
        class,
        "printStackTrace",
        "()V",
        native_throwable_print_stack_trace,
    );
}

fn native_throwable_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let message = if args.len() >= 2 {
        args.get(1).cloned().unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    set_field(vm, &this, "message", message);
    Ok(Value::Null)
}

fn native_throwable_get_message(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(get_field(vm, &receiver(args)?, "message"))
}
fn native_throwable_to_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let class = class_name(vm, &this).replace('/', ".");
    let message = get_field(vm, &this, "message");
    let text = if matches!(message, Value::Null) {
        class
    } else {
        format!(
            "{class}: {}",
            string_value(vm, &message).unwrap_or_default()
        )
    };
    alloc_string(vm, text)
}
fn native_throwable_print_stack_trace(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let text = native_throwable_to_string(vm, args)?;
    let message = string_value(vm, &text).unwrap_or_default();
    if let Some(log) = vm.native_state::<ferrume_core::InstanceLog>() {
        log.append(format!("{message}\n").as_bytes());
    } else {
        eprintln!("{message}");
    }
    Ok(Value::Null)
}
