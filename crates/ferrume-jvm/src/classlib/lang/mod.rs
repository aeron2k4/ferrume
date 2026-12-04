//! `java.lang` clean-room CLDC 1.1 subset.

pub(crate) mod emit;
mod math;
mod object;
mod string;
mod string_buffer;
mod system;
mod thread;
pub(crate) mod throwable;

use crate::interpreter::Vm;

pub(crate) const OBJECT: &str = "java/lang/Object";
pub(crate) const STRING: &str = "java/lang/String";
pub(crate) const STRING_BUFFER: &str = "java/lang/StringBuffer";

pub(crate) const CLASS_NAMES: &[&str] = &[
    OBJECT,
    "java/lang/Class",
    "java/lang/Runnable",
    STRING,
    STRING_BUFFER,
    "java/lang/Math",
    "java/lang/System",
    "java/lang/Thread",
    "java/lang/Throwable",
    "java/lang/Exception",
    "java/lang/RuntimeException",
    "java/lang/Error",
    "java/lang/VirtualMachineError",
    "java/lang/NoClassDefFoundError",
    "java/lang/OutOfMemoryError",
    "java/lang/ArithmeticException",
    "java/lang/ArrayIndexOutOfBoundsException",
    "java/lang/ArrayStoreException",
    "java/lang/ClassCastException",
    "java/lang/ClassNotFoundException",
    "java/lang/IllegalAccessException",
    "java/lang/IllegalArgumentException",
    "java/lang/IllegalMonitorStateException",
    "java/lang/IllegalStateException",
    "java/lang/IllegalThreadStateException",
    "java/lang/IndexOutOfBoundsException",
    "java/lang/InstantiationException",
    "java/lang/InterruptedException",
    "java/lang/NegativeArraySizeException",
    "java/lang/NullPointerException",
    "java/lang/NumberFormatException",
    "java/lang/SecurityException",
    "java/lang/StringIndexOutOfBoundsException",
];

pub(crate) fn system_class(name: &str) -> Option<Vec<u8>> {
    match name {
        OBJECT => Some(emit::object()),
        "java/lang/Class" => Some(emit::class()),
        "java/lang/Runnable" => Some(emit::runnable()),
        STRING => Some(emit::string()),
        STRING_BUFFER => Some(emit::string_buffer()),
        "java/lang/Math" => Some(emit::math()),
        "java/lang/System" => Some(emit::system()),
        "java/lang/Thread" => Some(emit::thread()),
        _ => throwable::system_class(name),
    }
}

pub(crate) fn register(vm: &mut Vm<'_>) {
    object::register(vm);
    string::register(vm);
    string_buffer::register(vm);
    math::register(vm);
    system::register(vm);
    thread::register(vm);
    throwable::register(vm);
}
