//! Class-file emission for `java.lang`.

use crate::classloader::classgen::{
    ACC_FINAL, ACC_NATIVE, ACC_PROTECTED, ACC_PUBLIC, ACC_STATIC, ACC_SUPER, ClassCode, ClassField,
    ClassMethod, ConstantValue, emit_class_with_methods, emit_class_with_methods_and_interfaces,
    emit_interface,
};

use super::{OBJECT, STRING, STRING_BUFFER};

fn method(name: &str, descriptor: &str, access_flags: u16, code: Option<ClassCode>) -> ClassMethod {
    ClassMethod {
        name: name.into(),
        descriptor: descriptor.into(),
        access_flags,
        code,
    }
}
fn native(name: &str, descriptor: &str, access_flags: u16) -> ClassMethod {
    method(name, descriptor, access_flags | ACC_NATIVE, None)
}
fn field(name: &str, descriptor: &str, access_flags: u16) -> ClassField {
    ClassField {
        name: name.into(),
        descriptor: descriptor.into(),
        access_flags,
        constant_value: None,
    }
}
fn void_return(max_locals: u16) -> ClassCode {
    ClassCode {
        max_stack: 1,
        max_locals,
        code: vec![0xb1],
        exception_table: vec![],
    }
}

pub(crate) fn object() -> Vec<u8> {
    emit_class_with_methods(
        OBJECT,
        None,
        ACC_PUBLIC | ACC_SUPER,
        &[],
        &[
            method("<init>", "()V", ACC_PUBLIC, Some(void_return(1))),
            native("getClass", "()Ljava/lang/Class;", ACC_PUBLIC | ACC_FINAL),
            native("hashCode", "()I", ACC_PUBLIC),
            native("equals", "(Ljava/lang/Object;)Z", ACC_PUBLIC),
            native("toString", "()Ljava/lang/String;", ACC_PUBLIC),
            native("notify", "()V", ACC_PUBLIC | ACC_FINAL),
            native("notifyAll", "()V", ACC_PUBLIC | ACC_FINAL),
            native("wait", "()V", ACC_PUBLIC | ACC_FINAL),
            native("wait", "(J)V", ACC_PUBLIC | ACC_FINAL),
            native("wait", "(JI)V", ACC_PUBLIC | ACC_FINAL),
        ],
    )
}

pub(crate) fn class() -> Vec<u8> {
    emit_class_with_methods(
        "java/lang/Class",
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER | ACC_FINAL,
        &[
            field("name", STRING, 0),
            field("array", "Z", 0),
            field("interface", "Z", 0),
        ],
        &[
            native(
                "forName",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                ACC_PUBLIC | ACC_STATIC,
            ),
            native("getName", "()Ljava/lang/String;", ACC_PUBLIC),
            native("toString", "()Ljava/lang/String;", ACC_PUBLIC),
            native("isInterface", "()Z", ACC_PUBLIC),
            native("isArray", "()Z", ACC_PUBLIC),
            native("isInstance", "(Ljava/lang/Object;)Z", ACC_PUBLIC),
            native("isAssignableFrom", "(Ljava/lang/Class;)Z", ACC_PUBLIC),
            native("newInstance", "()Ljava/lang/Object;", ACC_PUBLIC),
        ],
    )
}

pub(crate) fn runnable() -> Vec<u8> {
    emit_interface(
        "java/lang/Runnable",
        &[],
        &[native("run", "()V", ACC_PUBLIC)],
    )
}

pub(crate) fn string() -> Vec<u8> {
    let mut methods = vec![
        native("<init>", "()V", ACC_PUBLIC),
        native("<init>", "(Ljava/lang/String;)V", ACC_PUBLIC),
        native("<init>", "(Ljava/lang/StringBuffer;)V", ACC_PUBLIC),
        native("<init>", "([C)V", ACC_PUBLIC),
        native("<init>", "([CII)V", ACC_PUBLIC),
        native("<init>", "([B)V", ACC_PUBLIC),
        native("<init>", "([BII)V", ACC_PUBLIC),
        native("<init>", "([BLjava/lang/String;)V", ACC_PUBLIC),
        native("<init>", "([BIILjava/lang/String;)V", ACC_PUBLIC),
        native("length", "()I", ACC_PUBLIC),
        native("charAt", "(I)C", ACC_PUBLIC),
        native("getChars", "(II[CI)V", ACC_PUBLIC),
        native("getBytes", "()[B", ACC_PUBLIC),
        native("getBytes", "(Ljava/lang/String;)[B", ACC_PUBLIC),
        native("equals", "(Ljava/lang/Object;)Z", ACC_PUBLIC),
        native("equalsIgnoreCase", "(Ljava/lang/String;)Z", ACC_PUBLIC),
        native("compareTo", "(Ljava/lang/String;)I", ACC_PUBLIC),
        native("regionMatches", "(ZILjava/lang/String;II)Z", ACC_PUBLIC),
        native("startsWith", "(Ljava/lang/String;)Z", ACC_PUBLIC),
        native("startsWith", "(Ljava/lang/String;I)Z", ACC_PUBLIC),
        native("endsWith", "(Ljava/lang/String;)Z", ACC_PUBLIC),
        native("hashCode", "()I", ACC_PUBLIC),
        native("indexOf", "(I)I", ACC_PUBLIC),
        native("indexOf", "(II)I", ACC_PUBLIC),
        native("indexOf", "(Ljava/lang/String;)I", ACC_PUBLIC),
        native("indexOf", "(Ljava/lang/String;I)I", ACC_PUBLIC),
        native("lastIndexOf", "(I)I", ACC_PUBLIC),
        native("lastIndexOf", "(II)I", ACC_PUBLIC),
        native("substring", "(I)Ljava/lang/String;", ACC_PUBLIC),
        native("substring", "(II)Ljava/lang/String;", ACC_PUBLIC),
        native(
            "concat",
            "(Ljava/lang/String;)Ljava/lang/String;",
            ACC_PUBLIC,
        ),
        native("replace", "(CC)Ljava/lang/String;", ACC_PUBLIC),
        native("toLowerCase", "()Ljava/lang/String;", ACC_PUBLIC),
        native("toUpperCase", "()Ljava/lang/String;", ACC_PUBLIC),
        native("trim", "()Ljava/lang/String;", ACC_PUBLIC),
        native("toString", "()Ljava/lang/String;", ACC_PUBLIC),
        native("toCharArray", "()[C", ACC_PUBLIC),
    ];
    for (name, descriptor) in string_value_of_signatures() {
        methods.push(native(name, descriptor, ACC_PUBLIC | ACC_STATIC));
    }
    methods.push(native("intern", "()Ljava/lang/String;", ACC_PUBLIC));
    emit_class_with_methods(
        STRING,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER | ACC_FINAL,
        &[],
        &methods,
    )
}

pub(crate) fn string_value_of_signatures() -> Vec<(&'static str, &'static str)> {
    vec![
        ("valueOf", "(Z)Ljava/lang/String;"),
        ("valueOf", "(C)Ljava/lang/String;"),
        ("valueOf", "([C)Ljava/lang/String;"),
        ("valueOf", "([CII)Ljava/lang/String;"),
        ("valueOf", "(D)Ljava/lang/String;"),
        ("valueOf", "(F)Ljava/lang/String;"),
        ("valueOf", "(I)Ljava/lang/String;"),
        ("valueOf", "(J)Ljava/lang/String;"),
        ("valueOf", "(Ljava/lang/Object;)Ljava/lang/String;"),
    ]
}

pub(crate) fn string_buffer() -> Vec<u8> {
    let mut methods = vec![
        native("<init>", "()V", ACC_PUBLIC),
        native("<init>", "(I)V", ACC_PUBLIC),
        native("<init>", "(Ljava/lang/String;)V", ACC_PUBLIC),
        native("length", "()I", ACC_PUBLIC),
        native("capacity", "()I", ACC_PUBLIC),
        native("ensureCapacity", "(I)V", ACC_PUBLIC),
        native("setLength", "(I)V", ACC_PUBLIC),
        native("charAt", "(I)C", ACC_PUBLIC),
        native("setCharAt", "(IC)V", ACC_PUBLIC),
        native("getChars", "(II[CI)V", ACC_PUBLIC),
        native("toString", "()Ljava/lang/String;", ACC_PUBLIC),
        native("reverse", "()Ljava/lang/StringBuffer;", ACC_PUBLIC),
    ];
    for (name, descriptor) in string_buffer_signatures() {
        methods.push(native(name, descriptor, ACC_PUBLIC));
    }
    emit_class_with_methods(
        STRING_BUFFER,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER | ACC_FINAL,
        &[field("value", STRING, 0), field("capacity", "I", 0)],
        &methods,
    )
}

pub(crate) fn string_buffer_signatures() -> Vec<(&'static str, &'static str)> {
    vec![
        ("append", "(Z)Ljava/lang/StringBuffer;"),
        ("append", "(C)Ljava/lang/StringBuffer;"),
        ("append", "([C)Ljava/lang/StringBuffer;"),
        ("append", "([CII)Ljava/lang/StringBuffer;"),
        ("append", "(D)Ljava/lang/StringBuffer;"),
        ("append", "(F)Ljava/lang/StringBuffer;"),
        ("append", "(I)Ljava/lang/StringBuffer;"),
        ("append", "(J)Ljava/lang/StringBuffer;"),
        ("append", "(Ljava/lang/Object;)Ljava/lang/StringBuffer;"),
        ("append", "(Ljava/lang/String;)Ljava/lang/StringBuffer;"),
        ("insert", "(IZ)Ljava/lang/StringBuffer;"),
        ("insert", "(IC)Ljava/lang/StringBuffer;"),
        ("insert", "(I[C)Ljava/lang/StringBuffer;"),
        ("insert", "(ID)Ljava/lang/StringBuffer;"),
        ("insert", "(IF)Ljava/lang/StringBuffer;"),
        ("insert", "(II)Ljava/lang/StringBuffer;"),
        ("insert", "(IJ)Ljava/lang/StringBuffer;"),
        ("insert", "(ILjava/lang/Object;)Ljava/lang/StringBuffer;"),
        ("insert", "(ILjava/lang/String;)Ljava/lang/StringBuffer;"),
        ("delete", "(II)Ljava/lang/StringBuffer;"),
        ("deleteCharAt", "(I)Ljava/lang/StringBuffer;"),
    ]
}

pub(crate) fn math() -> Vec<u8> {
    let fields = [
        ClassField {
            name: "E".into(),
            descriptor: "D".into(),
            access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
            constant_value: Some(ConstantValue::Double(std::f64::consts::E)),
        },
        ClassField {
            name: "PI".into(),
            descriptor: "D".into(),
            access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
            constant_value: Some(ConstantValue::Double(std::f64::consts::PI)),
        },
    ];
    let mut methods = vec![];
    for (name, descriptor) in math_signatures() {
        methods.push(native(name, descriptor, ACC_PUBLIC | ACC_STATIC));
    }
    emit_class_with_methods(
        "java/lang/Math",
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER | ACC_FINAL,
        &fields,
        &methods,
    )
}

pub(crate) fn math_signatures() -> Vec<(&'static str, &'static str)> {
    vec![
        ("abs", "(I)I"),
        ("abs", "(J)J"),
        ("abs", "(F)F"),
        ("abs", "(D)D"),
        ("ceil", "(D)D"),
        ("floor", "(D)D"),
        ("sin", "(D)D"),
        ("cos", "(D)D"),
        ("tan", "(D)D"),
        ("sqrt", "(D)D"),
        ("toDegrees", "(D)D"),
        ("toRadians", "(D)D"),
        ("max", "(II)I"),
        ("max", "(JJ)J"),
        ("max", "(FF)F"),
        ("max", "(DD)D"),
        ("min", "(II)I"),
        ("min", "(JJ)J"),
        ("min", "(FF)F"),
        ("min", "(DD)D"),
    ]
}

pub(crate) fn system() -> Vec<u8> {
    let print_stream = "java/io/PrintStream";
    emit_class_with_methods(
        "java/lang/System",
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER | ACC_FINAL,
        &[
            ClassField {
                name: "out".into(),
                descriptor: format!("L{print_stream};"),
                access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
                constant_value: None,
            },
            ClassField {
                name: "err".into(),
                descriptor: format!("L{print_stream};"),
                access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
                constant_value: None,
            },
        ],
        &[
            native("currentTimeMillis", "()J", ACC_PUBLIC | ACC_STATIC),
            native(
                "arraycopy",
                "(Ljava/lang/Object;ILjava/lang/Object;II)V",
                ACC_PUBLIC | ACC_STATIC,
            ),
            native("exit", "(I)V", ACC_PUBLIC | ACC_STATIC),
            native("gc", "()V", ACC_PUBLIC | ACC_STATIC),
            native(
                "getProperty",
                "(Ljava/lang/String;)Ljava/lang/String;",
                ACC_PUBLIC | ACC_STATIC,
            ),
            native(
                "identityHashCode",
                "(Ljava/lang/Object;)I",
                ACC_PUBLIC | ACC_STATIC,
            ),
        ],
    )
}

pub(crate) fn thread() -> Vec<u8> {
    emit_class_with_methods_and_interfaces(
        "java/lang/Thread",
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER,
        &["java/lang/Runnable"],
        &[
            field("name", STRING, ACC_PROTECTED),
            field("priority", "I", ACC_PROTECTED),
            field("target", "Ljava/lang/Runnable;", ACC_PROTECTED),
            field("alive", "Z", ACC_PROTECTED),
            field("started", "Z", ACC_PROTECTED),
            field("interrupted", "Z", ACC_PROTECTED),
            ClassField {
                name: "MIN_PRIORITY".into(),
                descriptor: "I".into(),
                access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
                constant_value: Some(ConstantValue::Int(1)),
            },
            ClassField {
                name: "NORM_PRIORITY".into(),
                descriptor: "I".into(),
                access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
                constant_value: Some(ConstantValue::Int(5)),
            },
            ClassField {
                name: "MAX_PRIORITY".into(),
                descriptor: "I".into(),
                access_flags: ACC_PUBLIC | ACC_STATIC | ACC_FINAL,
                constant_value: Some(ConstantValue::Int(10)),
            },
        ],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("<init>", "(Ljava/lang/String;)V", ACC_PUBLIC),
            native("<init>", "(Ljava/lang/Runnable;)V", ACC_PUBLIC),
            native(
                "<init>",
                "(Ljava/lang/Runnable;Ljava/lang/String;)V",
                ACC_PUBLIC,
            ),
            native(
                "currentThread",
                "()Ljava/lang/Thread;",
                ACC_PUBLIC | ACC_STATIC,
            ),
            native("activeCount", "()I", ACC_PUBLIC | ACC_STATIC),
            native("getName", "()Ljava/lang/String;", ACC_PUBLIC | ACC_FINAL),
            native("getPriority", "()I", ACC_PUBLIC | ACC_FINAL),
            native("setPriority", "(I)V", ACC_PUBLIC | ACC_FINAL),
            native("interrupt", "()V", ACC_PUBLIC),
            native("isAlive", "()Z", ACC_PUBLIC | ACC_FINAL),
            native("join", "()V", ACC_PUBLIC | ACC_FINAL),
            native("run", "()V", ACC_PUBLIC),
            native("sleep", "(J)V", ACC_PUBLIC | ACC_STATIC),
            native("start", "()V", ACC_PUBLIC),
            native("toString", "()Ljava/lang/String;", ACC_PUBLIC),
            native("yield", "()V", ACC_PUBLIC | ACC_STATIC),
        ],
    )
}

pub(crate) fn throwable(name: &str, super_name: &str) -> Vec<u8> {
    let fields = if name == "java/lang/Throwable" {
        &[field("message", STRING, ACC_PROTECTED)][..]
    } else {
        &[][..]
    };
    emit_class_with_methods(
        name,
        Some(super_name),
        ACC_PUBLIC | ACC_SUPER,
        fields,
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("<init>", "(Ljava/lang/String;)V", ACC_PUBLIC),
            native("getMessage", "()Ljava/lang/String;", ACC_PUBLIC),
            native("toString", "()Ljava/lang/String;", ACC_PUBLIC),
            native("printStackTrace", "()V", ACC_PUBLIC),
        ],
    )
}
