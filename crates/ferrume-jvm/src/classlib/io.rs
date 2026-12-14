//! `java.io` CLDC 1.1 subset (issue #7).
//!
//! Clean-room Rust from the public CLDC 1.1 API shape; no Java source copied.
//! `InputStream`/`OutputStream` are abstract; subclasses implement the single
//! abstract method and inherit the default bulk operations. `DataInputStream`
//! reads big-endian values (CLDC data-stream format) and modified UTF-8
//! (`readUTF`); `DataOutputStream` writes them. `PrintStream` (`java.lang
//! .System.out`/`err`) writes to an inner `OutputStream` when present,
//! otherwise to the VM's optional `InstanceLog` or process stdout. CLDC `java.io` failures are Java
//! `IOException` subclasses, never `InterpError`. No scheduler. GC mark-sweep
//! (#8) chạy ở điểm an toàn; hết heap ném `java/lang/OutOfMemoryError`.

use std::io::Write;

use crate::classloader::classgen::{
    ACC_ABSTRACT, ACC_NATIVE, ACC_PUBLIC, ACC_SUPER, ClassField, ClassMethod,
    emit_class_with_methods, emit_class_with_methods_and_interfaces, emit_interface,
};
use crate::interpreter::heap::{ArrayKind, HeapEntry};
use crate::interpreter::{InterpError, InvokeKindKind, ObjRef, Value, Vm};

use super::lang::emit;
use super::lang::throwable::register_throwable;
use super::{
    EOF_EXCEPTION, INDEX_OUT_OF_BOUNDS, IO_EXCEPTION, NativeResult, OBJECT, UTF_DATA_FORMAT,
    alloc_string, int_arg, receiver, reference_arg, set_field, string_value, throw_java,
};

pub(crate) const INPUT_STREAM: &str = "java/io/InputStream";
pub(crate) const OUTPUT_STREAM: &str = "java/io/OutputStream";
pub(crate) const DATA_INPUT_STREAM: &str = "java/io/DataInputStream";
pub(crate) const DATA_OUTPUT_STREAM: &str = "java/io/DataOutputStream";
pub(crate) const BYTE_ARRAY_INPUT_STREAM: &str = "java/io/ByteArrayInputStream";
pub(crate) const BYTE_ARRAY_OUTPUT_STREAM: &str = "java/io/ByteArrayOutputStream";
pub(crate) const PRINT_STREAM: &str = "java/io/PrintStream";
pub(crate) const DATA_INPUT: &str = "java/io/DataInput";
pub(crate) const DATA_OUTPUT: &str = "java/io/DataOutput";

pub(crate) const CLASS_NAMES: &[&str] = &[
    INPUT_STREAM,
    OUTPUT_STREAM,
    DATA_INPUT_STREAM,
    DATA_OUTPUT_STREAM,
    BYTE_ARRAY_INPUT_STREAM,
    BYTE_ARRAY_OUTPUT_STREAM,
    PRINT_STREAM,
    DATA_INPUT,
    DATA_OUTPUT,
    IO_EXCEPTION,
    EOF_EXCEPTION,
    UTF_DATA_FORMAT,
    super::UNSUPPORTED_ENCODING,
];

const BYTE_ARRAY: &str = "[B";

// ---------------------------------------------------------------------------
// emission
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

fn field_spec(name: &str, descriptor: &str) -> ClassField {
    ClassField {
        name: name.into(),
        descriptor: descriptor.into(),
        access_flags: 0,
        constant_value: None,
    }
}

fn emit_input_stream() -> Vec<u8> {
    emit_class_with_methods(
        INPUT_STREAM,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER | ACC_ABSTRACT,
        &[],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            abstract_method("read", "()I"),
            native("read", "([B)I", ACC_PUBLIC),
            native("read", "([BII)I", ACC_PUBLIC),
            native("skip", "(J)J", ACC_PUBLIC),
            native("available", "()I", ACC_PUBLIC),
            native("close", "()V", ACC_PUBLIC),
            native("mark", "(I)V", ACC_PUBLIC),
            native("reset", "()V", ACC_PUBLIC),
            native("markSupported", "()Z", ACC_PUBLIC),
        ],
    )
}

fn emit_output_stream() -> Vec<u8> {
    emit_class_with_methods(
        OUTPUT_STREAM,
        Some(OBJECT),
        ACC_PUBLIC | ACC_SUPER | ACC_ABSTRACT,
        &[],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            abstract_method("write", "(I)V"),
            native("write", "([B)V", ACC_PUBLIC),
            native("write", "([BII)V", ACC_PUBLIC),
            native("flush", "()V", ACC_PUBLIC),
            native("close", "()V", ACC_PUBLIC),
        ],
    )
}

fn emit_data_input_interface() -> Vec<u8> {
    emit_interface(
        DATA_INPUT,
        &[],
        &[
            native("readBoolean", "()Z", ACC_PUBLIC),
            native("readByte", "()B", ACC_PUBLIC),
            native("readChar", "()C", ACC_PUBLIC),
            native("readDouble", "()D", ACC_PUBLIC),
            native("readFloat", "()F", ACC_PUBLIC),
            native("readFully", "([B)V", ACC_PUBLIC),
            native("readFully", "([BII)V", ACC_PUBLIC),
            native("readInt", "()I", ACC_PUBLIC),
            native("readLine", "()Ljava/lang/String;", ACC_PUBLIC),
            native("readLong", "()J", ACC_PUBLIC),
            native("readShort", "()S", ACC_PUBLIC),
            native("readUnsignedByte", "()I", ACC_PUBLIC),
            native("readUnsignedShort", "()I", ACC_PUBLIC),
            native("readUTF", "()Ljava/lang/String;", ACC_PUBLIC),
            native("skipBytes", "(I)I", ACC_PUBLIC),
        ],
    )
}

fn emit_data_output_interface() -> Vec<u8> {
    emit_interface(
        DATA_OUTPUT,
        &[],
        &[
            native("write", "(I)V", ACC_PUBLIC),
            native("write", "([B)V", ACC_PUBLIC),
            native("write", "([BII)V", ACC_PUBLIC),
            native("writeBoolean", "(Z)V", ACC_PUBLIC),
            native("writeByte", "(I)V", ACC_PUBLIC),
            native("writeBytes", "(Ljava/lang/String;)V", ACC_PUBLIC),
            native("writeChar", "(I)V", ACC_PUBLIC),
            native("writeChars", "(Ljava/lang/String;)V", ACC_PUBLIC),
            native("writeDouble", "(D)V", ACC_PUBLIC),
            native("writeFloat", "(F)V", ACC_PUBLIC),
            native("writeInt", "(I)V", ACC_PUBLIC),
            native("writeLong", "(J)V", ACC_PUBLIC),
            native("writeShort", "(I)V", ACC_PUBLIC),
            native("writeUTF", "(Ljava/lang/String;)V", ACC_PUBLIC),
        ],
    )
}

fn emit_data_input_stream() -> Vec<u8> {
    emit_class_with_methods_and_interfaces(
        DATA_INPUT_STREAM,
        Some(INPUT_STREAM),
        ACC_PUBLIC | ACC_SUPER,
        &[DATA_INPUT],
        &[field_spec("in", INPUT_STREAM)],
        &[
            native("<init>", "(Ljava/io/InputStream;)V", ACC_PUBLIC),
            native("close", "()V", ACC_PUBLIC),
            native(
                "readBoolean",
                "()Z",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readByte",
                "()B",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readChar",
                "()C",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readDouble",
                "()D",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readFloat",
                "()F",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readFully",
                "([B)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readFully",
                "([BII)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readInt",
                "()I",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readLine",
                "()Ljava/lang/String;",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readLong",
                "()J",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readShort",
                "()S",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readUnsignedByte",
                "()I",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readUnsignedShort",
                "()I",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "readUTF",
                "()Ljava/lang/String;",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "skipBytes",
                "(I)I",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native("read", "()I", ACC_PUBLIC),
        ],
    )
}

fn emit_data_output_stream() -> Vec<u8> {
    emit_class_with_methods_and_interfaces(
        DATA_OUTPUT_STREAM,
        Some(OUTPUT_STREAM),
        ACC_PUBLIC | ACC_SUPER,
        &[DATA_OUTPUT],
        &[field_spec("out", OUTPUT_STREAM), field_spec("written", "I")],
        &[
            native("<init>", "(Ljava/io/OutputStream;)V", ACC_PUBLIC),
            native("write", "(I)V", ACC_PUBLIC),
            native(
                "writeBoolean",
                "(Z)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeByte",
                "(I)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeBytes",
                "(Ljava/lang/String;)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeChar",
                "(I)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeChars",
                "(Ljava/lang/String;)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeDouble",
                "(D)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeFloat",
                "(F)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeInt",
                "(I)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeLong",
                "(J)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeShort",
                "(I)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native(
                "writeUTF",
                "(Ljava/lang/String;)V",
                ACC_PUBLIC | crate::classloader::classgen::ACC_FINAL,
            ),
            native("flush", "()V", ACC_PUBLIC),
            native("close", "()V", ACC_PUBLIC),
            native("size", "()I", ACC_PUBLIC),
        ],
    )
}

fn emit_byte_array_input_stream() -> Vec<u8> {
    emit_class_with_methods(
        BYTE_ARRAY_INPUT_STREAM,
        Some(INPUT_STREAM),
        ACC_PUBLIC | ACC_SUPER,
        &[
            field_spec("buf", BYTE_ARRAY),
            field_spec("pos", "I"),
            field_spec("count", "I"),
            field_spec("mark", "I"),
        ],
        &[
            native("<init>", "([B)V", ACC_PUBLIC),
            native("<init>", "([BII)V", ACC_PUBLIC),
            native("read", "()I", ACC_PUBLIC),
            native("read", "([BII)I", ACC_PUBLIC),
            native("skip", "(J)J", ACC_PUBLIC),
            native("available", "()I", ACC_PUBLIC),
            native("markSupported", "()Z", ACC_PUBLIC),
            native("mark", "(I)V", ACC_PUBLIC),
            native("reset", "()V", ACC_PUBLIC),
            native("close", "()V", ACC_PUBLIC),
        ],
    )
}

fn emit_byte_array_output_stream() -> Vec<u8> {
    emit_class_with_methods(
        BYTE_ARRAY_OUTPUT_STREAM,
        Some(OUTPUT_STREAM),
        ACC_PUBLIC | ACC_SUPER,
        &[field_spec("buf", BYTE_ARRAY), field_spec("count", "I")],
        &[
            native("<init>", "()V", ACC_PUBLIC),
            native("<init>", "(I)V", ACC_PUBLIC),
            native("write", "(I)V", ACC_PUBLIC),
            native("write", "([BII)V", ACC_PUBLIC),
            native("reset", "()V", ACC_PUBLIC),
            native("size", "()I", ACC_PUBLIC),
            native("toByteArray", "()[B", ACC_PUBLIC),
            native("toString", "()Ljava/lang/String;", ACC_PUBLIC),
            native(
                "toString",
                "(Ljava/lang/String;)Ljava/lang/String;",
                ACC_PUBLIC,
            ),
            native("close", "()V", ACC_PUBLIC),
        ],
    )
}

fn emit_print_stream() -> Vec<u8> {
    emit_class_with_methods(
        PRINT_STREAM,
        Some(OUTPUT_STREAM),
        ACC_PUBLIC | ACC_SUPER,
        &[field_spec("out", OUTPUT_STREAM)],
        &[
            native("<init>", "(Ljava/io/OutputStream;)V", ACC_PUBLIC),
            native("write", "(I)V", ACC_PUBLIC),
            native("print", "(Z)V", ACC_PUBLIC),
            native("print", "(C)V", ACC_PUBLIC),
            native("print", "(I)V", ACC_PUBLIC),
            native("print", "(J)V", ACC_PUBLIC),
            native("print", "(F)V", ACC_PUBLIC),
            native("print", "(D)V", ACC_PUBLIC),
            native("print", "(Ljava/lang/String;)V", ACC_PUBLIC),
            native("print", "(Ljava/lang/Object;)V", ACC_PUBLIC),
            native("println", "()V", ACC_PUBLIC),
            native("println", "(Z)V", ACC_PUBLIC),
            native("println", "(C)V", ACC_PUBLIC),
            native("println", "(I)V", ACC_PUBLIC),
            native("println", "(J)V", ACC_PUBLIC),
            native("println", "(F)V", ACC_PUBLIC),
            native("println", "(D)V", ACC_PUBLIC),
            native("println", "(Ljava/lang/String;)V", ACC_PUBLIC),
            native("println", "(Ljava/lang/Object;)V", ACC_PUBLIC),
            native("flush", "()V", ACC_PUBLIC),
            native("close", "()V", ACC_PUBLIC),
        ],
    )
}

fn emit_io_exception(name: &str, super_name: &str) -> Vec<u8> {
    emit::throwable(name, super_name)
}

pub(crate) fn system_class(name: &str) -> Option<Vec<u8>> {
    match name {
        INPUT_STREAM => Some(emit_input_stream()),
        OUTPUT_STREAM => Some(emit_output_stream()),
        DATA_INPUT_STREAM => Some(emit_data_input_stream()),
        DATA_OUTPUT_STREAM => Some(emit_data_output_stream()),
        BYTE_ARRAY_INPUT_STREAM => Some(emit_byte_array_input_stream()),
        BYTE_ARRAY_OUTPUT_STREAM => Some(emit_byte_array_output_stream()),
        PRINT_STREAM => Some(emit_print_stream()),
        DATA_INPUT => Some(emit_data_input_interface()),
        DATA_OUTPUT => Some(emit_data_output_interface()),
        IO_EXCEPTION => Some(emit_io_exception(IO_EXCEPTION, "java/lang/Exception")),
        EOF_EXCEPTION => Some(emit_io_exception(EOF_EXCEPTION, IO_EXCEPTION)),
        UTF_DATA_FORMAT => Some(emit_io_exception(UTF_DATA_FORMAT, IO_EXCEPTION)),
        super::UNSUPPORTED_ENCODING => {
            Some(emit_io_exception(super::UNSUPPORTED_ENCODING, IO_EXCEPTION))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// registration
// ---------------------------------------------------------------------------

pub(crate) fn register(vm: &mut Vm<'_>) {
    // InputStream
    vm.register_native(INPUT_STREAM, "<init>", "()V", noop_init);
    vm.register_native(INPUT_STREAM, "read", "([B)I", input_stream_read_array);
    vm.register_native(
        INPUT_STREAM,
        "read",
        "([BII)I",
        input_stream_read_array_range,
    );
    vm.register_native(INPUT_STREAM, "skip", "(J)J", input_stream_skip);
    vm.register_native(INPUT_STREAM, "available", "()I", input_stream_available);
    vm.register_native(INPUT_STREAM, "close", "()V", noop);
    vm.register_native(INPUT_STREAM, "mark", "(I)V", noop_mark);
    vm.register_native(INPUT_STREAM, "reset", "()V", input_stream_reset);
    vm.register_native(INPUT_STREAM, "markSupported", "()Z", false_native);

    // OutputStream
    vm.register_native(OUTPUT_STREAM, "<init>", "()V", noop_init);
    vm.register_native(OUTPUT_STREAM, "write", "([B)V", output_stream_write_array);
    vm.register_native(
        OUTPUT_STREAM,
        "write",
        "([BII)V",
        output_stream_write_array_range,
    );
    vm.register_native(OUTPUT_STREAM, "flush", "()V", noop);
    vm.register_native(OUTPUT_STREAM, "close", "()V", noop);

    // DataInputStream
    vm.register_native(
        DATA_INPUT_STREAM,
        "<init>",
        "(Ljava/io/InputStream;)V",
        data_input_stream_init,
    );
    vm.register_native(DATA_INPUT_STREAM, "read", "()I", data_input_stream_read);
    vm.register_native(DATA_INPUT_STREAM, "close", "()V", data_input_stream_close);
    vm.register_native(
        DATA_INPUT_STREAM,
        "readBoolean",
        "()Z",
        data_input_stream_read_boolean,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readByte",
        "()B",
        data_input_stream_read_byte,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readChar",
        "()C",
        data_input_stream_read_char,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readDouble",
        "()D",
        data_input_stream_read_double,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readFloat",
        "()F",
        data_input_stream_read_float,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readFully",
        "([B)V",
        data_input_stream_read_fully,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readFully",
        "([BII)V",
        data_input_stream_read_fully_range,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readInt",
        "()I",
        data_input_stream_read_int,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readLine",
        "()Ljava/lang/String;",
        data_input_stream_read_line,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readLong",
        "()J",
        data_input_stream_read_long,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readShort",
        "()S",
        data_input_stream_read_short,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readUnsignedByte",
        "()I",
        data_input_stream_read_unsigned_byte,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readUnsignedShort",
        "()I",
        data_input_stream_read_unsigned_short,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "readUTF",
        "()Ljava/lang/String;",
        data_input_stream_read_utf,
    );
    vm.register_native(
        DATA_INPUT_STREAM,
        "skipBytes",
        "(I)I",
        data_input_stream_skip_bytes,
    );

    // DataOutputStream
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "<init>",
        "(Ljava/io/OutputStream;)V",
        data_output_stream_init,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "write",
        "(I)V",
        data_output_stream_write,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeBoolean",
        "(Z)V",
        data_output_stream_write_boolean,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeByte",
        "(I)V",
        data_output_stream_write_byte,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeBytes",
        "(Ljava/lang/String;)V",
        data_output_stream_write_bytes,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeChar",
        "(I)V",
        data_output_stream_write_char,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeChars",
        "(Ljava/lang/String;)V",
        data_output_stream_write_chars,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeDouble",
        "(D)V",
        data_output_stream_write_double,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeFloat",
        "(F)V",
        data_output_stream_write_float,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeInt",
        "(I)V",
        data_output_stream_write_int,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeLong",
        "(J)V",
        data_output_stream_write_long,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeShort",
        "(I)V",
        data_output_stream_write_short,
    );
    vm.register_native(
        DATA_OUTPUT_STREAM,
        "writeUTF",
        "(Ljava/lang/String;)V",
        data_output_stream_write_utf,
    );
    vm.register_native(DATA_OUTPUT_STREAM, "flush", "()V", data_output_stream_flush);
    vm.register_native(DATA_OUTPUT_STREAM, "close", "()V", data_output_stream_close);
    vm.register_native(DATA_OUTPUT_STREAM, "size", "()I", data_output_stream_size);

    // ByteArrayInputStream
    vm.register_native(
        BYTE_ARRAY_INPUT_STREAM,
        "<init>",
        "([B)V",
        byte_array_input_stream_init,
    );
    vm.register_native(
        BYTE_ARRAY_INPUT_STREAM,
        "<init>",
        "([BII)V",
        byte_array_input_stream_init_range,
    );
    vm.register_native(
        BYTE_ARRAY_INPUT_STREAM,
        "read",
        "()I",
        byte_array_input_stream_read,
    );
    vm.register_native(
        BYTE_ARRAY_INPUT_STREAM,
        "read",
        "([BII)I",
        byte_array_input_stream_read_range,
    );
    vm.register_native(
        BYTE_ARRAY_INPUT_STREAM,
        "skip",
        "(J)J",
        byte_array_input_stream_skip,
    );
    vm.register_native(
        BYTE_ARRAY_INPUT_STREAM,
        "available",
        "()I",
        byte_array_input_stream_available,
    );
    vm.register_native(BYTE_ARRAY_INPUT_STREAM, "markSupported", "()Z", true_native);
    vm.register_native(
        BYTE_ARRAY_INPUT_STREAM,
        "mark",
        "(I)V",
        byte_array_input_stream_mark,
    );
    vm.register_native(
        BYTE_ARRAY_INPUT_STREAM,
        "reset",
        "()V",
        byte_array_input_stream_reset,
    );
    vm.register_native(BYTE_ARRAY_INPUT_STREAM, "close", "()V", noop);

    // ByteArrayOutputStream
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "<init>",
        "()V",
        byte_array_output_stream_init,
    );
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "<init>",
        "(I)V",
        byte_array_output_stream_init_capacity,
    );
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "write",
        "(I)V",
        byte_array_output_stream_write,
    );
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "write",
        "([BII)V",
        byte_array_output_stream_write_range,
    );
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "reset",
        "()V",
        byte_array_output_stream_reset,
    );
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "size",
        "()I",
        byte_array_output_stream_size,
    );
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "toByteArray",
        "()[B",
        byte_array_output_stream_to_byte_array,
    );
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "toString",
        "()Ljava/lang/String;",
        byte_array_output_stream_to_string,
    );
    vm.register_native(
        BYTE_ARRAY_OUTPUT_STREAM,
        "toString",
        "(Ljava/lang/String;)Ljava/lang/String;",
        byte_array_output_stream_to_string,
    );
    vm.register_native(BYTE_ARRAY_OUTPUT_STREAM, "close", "()V", noop);

    // PrintStream
    vm.register_native(
        PRINT_STREAM,
        "<init>",
        "(Ljava/io/OutputStream;)V",
        print_stream_init,
    );
    vm.register_native(PRINT_STREAM, "write", "(I)V", print_stream_write);
    vm.register_native(PRINT_STREAM, "print", "(Z)V", print_stream_print_boolean);
    vm.register_native(PRINT_STREAM, "print", "(C)V", print_stream_print_char);
    vm.register_native(PRINT_STREAM, "print", "(I)V", print_stream_print_int);
    vm.register_native(PRINT_STREAM, "print", "(J)V", print_stream_print_long);
    vm.register_native(PRINT_STREAM, "print", "(F)V", print_stream_print_float);
    vm.register_native(PRINT_STREAM, "print", "(D)V", print_stream_print_double);
    vm.register_native(
        PRINT_STREAM,
        "print",
        "(Ljava/lang/String;)V",
        print_stream_print_string,
    );
    vm.register_native(
        PRINT_STREAM,
        "print",
        "(Ljava/lang/Object;)V",
        print_stream_print_object,
    );
    vm.register_native(PRINT_STREAM, "println", "()V", print_stream_println_void);
    vm.register_native(
        PRINT_STREAM,
        "println",
        "(Z)V",
        print_stream_println_boolean,
    );
    vm.register_native(PRINT_STREAM, "println", "(C)V", print_stream_println_char);
    vm.register_native(PRINT_STREAM, "println", "(I)V", print_stream_println_int);
    vm.register_native(PRINT_STREAM, "println", "(J)V", print_stream_println_long);
    vm.register_native(PRINT_STREAM, "println", "(F)V", print_stream_println_float);
    vm.register_native(PRINT_STREAM, "println", "(D)V", print_stream_println_double);
    vm.register_native(
        PRINT_STREAM,
        "println",
        "(Ljava/lang/String;)V",
        print_stream_println_string,
    );
    vm.register_native(
        PRINT_STREAM,
        "println",
        "(Ljava/lang/Object;)V",
        print_stream_println_object,
    );
    vm.register_native(PRINT_STREAM, "flush", "()V", noop);
    vm.register_native(PRINT_STREAM, "close", "()V", noop);

    // I/O exception hierarchy
    for class in [
        IO_EXCEPTION,
        EOF_EXCEPTION,
        UTF_DATA_FORMAT,
        super::UNSUPPORTED_ENCODING,
    ] {
        register_throwable(vm, class);
    }
}

fn noop(_vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Null)
}

fn noop_init(_vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Null)
}

fn noop_mark(_vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Null)
}

fn false_native(_vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Int(0))
}

fn true_native(_vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Int(1))
}

// ---------------------------------------------------------------------------
// shared helpers
// ---------------------------------------------------------------------------

fn obj_ref(value: &Value) -> Option<ObjRef> {
    value.as_reference().ok().flatten()
}

fn array_len(vm: &Vm<'_>, value: &Value) -> usize {
    match obj_ref(value).and_then(|r| vm.heap().get(r)) {
        Some(HeapEntry::Array(a)) => a.elements.len(),
        _ => 0,
    }
}

fn read_array(vm: &Vm<'_>, value: &Value) -> Vec<Value> {
    match obj_ref(value).and_then(|r| vm.heap().get(r)) {
        Some(HeapEntry::Array(a)) => a.elements.clone(),
        _ => Vec::new(),
    }
}

fn class_of(vm: &Vm<'_>, value: &Value) -> String {
    match obj_ref(value).and_then(|r| vm.heap().class_name_of(r)) {
        Some(c) => c,
        None => OBJECT.to_owned(),
    }
}

fn invoke_read(vm: &mut Vm<'_>, stream: &Value) -> Result<i32, crate::interpreter::InterpError> {
    let class = class_of(vm, stream);
    let result = vm.invoke_virtual(
        &class,
        "read",
        "()I",
        stream.clone(),
        Vec::new(),
        InvokeKindKind::Virtual,
    )?;
    Ok(result.as_int().unwrap_or(-1))
}

fn invoke_write(
    vm: &mut Vm<'_>,
    stream: &Value,
    byte: i32,
) -> Result<(), crate::interpreter::InterpError> {
    let class = class_of(vm, stream);
    vm.invoke_virtual(
        &class,
        "write",
        "(I)V",
        stream.clone(),
        vec![Value::Int(byte & 0xff)],
        InvokeKindKind::Virtual,
    )?;
    Ok(())
}

fn field(vm: &Vm<'_>, obj: &Value, name: &str) -> Value {
    super::get_field(vm, obj, name)
}

fn set_int_field(vm: &mut Vm<'_>, obj: &Value, name: &str, value: i32) {
    set_field(vm, obj, name, Value::Int(value));
}

// byte-array element <-> byte conversions
fn byte_at(vm: &Vm<'_>, array: &Value, index: usize) -> i32 {
    read_array(vm, array)
        .get(index)
        .and_then(|v| v.as_int().ok())
        .unwrap_or(0)
}

fn put_byte(vm: &mut Vm<'_>, array: &Value, index: usize, value: i32) {
    if let Some(r) = obj_ref(array)
        && let Some(HeapEntry::Array(a)) = vm.heap_mut().get_mut(r)
        && index < a.elements.len()
    {
        a.elements[index] = Value::Int(to_java_byte(value));
    }
}

fn to_java_byte(value: i32) -> i32 {
    (value & 0xff) as i8 as i32
}

// ---------------------------------------------------------------------------
// InputStream
// ---------------------------------------------------------------------------

fn input_stream_read_array(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = reference_arg(args, 1)?;
    let len = array_len(vm, &b) as i32;
    input_stream_read_range(vm, &this, &b, 0, len)
}

fn input_stream_read_array_range(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = reference_arg(args, 1)?;
    let off = int_arg(args, 2)?;
    let len = int_arg(args, 3)?;
    input_stream_read_range(vm, &this, &b, off, len)
}

/// CLDC `InputStream.read(byte[],int,int)` default: repeatedly call `read()`.
fn input_stream_read_range(
    vm: &mut Vm<'_>,
    this: &Value,
    b: &Value,
    off: i32,
    len: i32,
) -> NativeResult {
    let total = array_len(vm, b) as i32;
    if off < 0 || len < 0 || off + len > total {
        return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
    }
    if len == 0 {
        return Ok(Value::Int(0));
    }
    let mut count = 0;
    loop {
        let c = invoke_read(vm, this)?;
        if c < 0 {
            if count == 0 {
                return Ok(Value::Int(-1));
            }
            return Ok(Value::Int(count));
        }
        put_byte(vm, b, (off + count) as usize, c);
        count += 1;
        if count == len {
            return Ok(Value::Int(count));
        }
    }
}

fn input_stream_skip(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let mut n = super::long_arg(args, 1)?;
    if n <= 0 {
        return Ok(Value::Long(0));
    }
    let mut skipped = 0i64;
    while skipped < n {
        let c = invoke_read(vm, &this)?;
        if c < 0 {
            break;
        }
        skipped += 1;
        n -= 1;
    }
    Ok(Value::Long(skipped))
}

fn input_stream_available(_vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Ok(Value::Int(0))
}

fn input_stream_reset(vm: &mut Vm<'_>, _args: &[Value]) -> NativeResult {
    Err(throw_java(
        vm,
        IO_EXCEPTION,
        Some("mark/reset not supported".into()),
    ))
}

// ---------------------------------------------------------------------------
// OutputStream
// ---------------------------------------------------------------------------

fn output_stream_write_array(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = reference_arg(args, 1)?;
    let len = array_len(vm, &b) as i32;
    output_stream_write_range(vm, &this, &b, 0, len)
}

fn output_stream_write_array_range(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = reference_arg(args, 1)?;
    let off = int_arg(args, 2)?;
    let len = int_arg(args, 3)?;
    output_stream_write_range(vm, &this, &b, off, len)
}

fn output_stream_write_range(
    vm: &mut Vm<'_>,
    this: &Value,
    b: &Value,
    off: i32,
    len: i32,
) -> NativeResult {
    let total = array_len(vm, b) as i32;
    if off < 0 || len < 0 || off + len > total {
        return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
    }
    for i in 0..len {
        let byte = byte_at(vm, b, (off + i) as usize);
        invoke_write(vm, this, byte)?;
    }
    Ok(Value::Null)
}

// ---------------------------------------------------------------------------
// DataInputStream
// ---------------------------------------------------------------------------

fn data_input_stream_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let input = reference_arg(args, 1)?;
    set_field(vm, &this, "in", input);
    Ok(Value::Null)
}

fn data_input_stream_close(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let input = field(vm, &receiver(args)?, "in");
    let class = class_of(vm, &input);
    vm.invoke_virtual(
        &class,
        "close",
        "()V",
        input,
        vec![],
        InvokeKindKind::Virtual,
    )
}

fn data_input_stream_read(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let input = field(vm, &this, "in");
    let class = class_of(vm, &input);
    vm.invoke_virtual(
        &class,
        "read",
        "()I",
        input,
        Vec::new(),
        InvokeKindKind::Virtual,
    )
}

fn read_one_byte(vm: &mut Vm<'_>, this: &Value) -> Result<i32, crate::interpreter::InterpError> {
    let input = field(vm, this, "in");
    let c = invoke_read(vm, &input)?;
    if c < 0 {
        return Err(throw_java(vm, EOF_EXCEPTION, None));
    }
    Ok(c & 0xff)
}

fn read_n_bytes(
    vm: &mut Vm<'_>,
    this: &Value,
    n: usize,
) -> Result<Vec<u8>, crate::interpreter::InterpError> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(read_one_byte(vm, this)? as u8);
    }
    Ok(out)
}

fn data_input_stream_read_boolean(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(i32::from(read_one_byte(vm, &this)? != 0)))
}

fn data_input_stream_read_byte(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(to_java_byte(read_one_byte(vm, &this)?)))
}

fn data_input_stream_read_unsigned_byte(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(Value::Int(read_one_byte(vm, &this)?))
}

fn data_input_stream_read_short(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = read_n_bytes(vm, &this, 2)?;
    let v = ((b[0] as i16) << 8) | b[1] as i16;
    Ok(Value::Int(i32::from(v)))
}

fn data_input_stream_read_unsigned_short(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = read_n_bytes(vm, &this, 2)?;
    Ok(Value::Int(((b[0] as i32) << 8) | b[1] as i32))
}

fn data_input_stream_read_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = read_n_bytes(vm, &this, 2)?;
    Ok(Value::Int(((b[0] as i32) << 8) | b[1] as i32))
}

fn data_input_stream_read_int(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = read_n_bytes(vm, &this, 4)?;
    let v = ((b[0] as i32) << 24) | ((b[1] as i32) << 16) | ((b[2] as i32) << 8) | b[3] as i32;
    Ok(Value::Int(v))
}

fn data_input_stream_read_long(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = read_n_bytes(vm, &this, 8)?;
    let mut v: i64 = 0;
    for byte in b {
        v = (v << 8) | i64::from(byte);
    }
    Ok(Value::Long(v))
}

fn data_input_stream_read_float(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = read_n_bytes(vm, &this, 4)?;
    let bits = ((b[0] as u32) << 24) | ((b[1] as u32) << 16) | ((b[2] as u32) << 8) | b[3] as u32;
    Ok(Value::Float(f32::from_bits(bits)))
}

fn data_input_stream_read_double(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = read_n_bytes(vm, &this, 8)?;
    let mut bits: u64 = 0;
    for byte in b {
        bits = (bits << 8) | u64::from(byte);
    }
    Ok(Value::Double(f64::from_bits(bits)))
}

fn data_input_stream_read_fully(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = reference_arg(args, 1)?;
    let len = array_len(vm, &b) as i32;
    read_fully_into(vm, &this, &b, 0, len)
}

fn data_input_stream_read_fully_range(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = reference_arg(args, 1)?;
    let off = int_arg(args, 2)?;
    let len = int_arg(args, 3)?;
    read_fully_into(vm, &this, &b, off, len)
}

fn read_fully_into(vm: &mut Vm<'_>, this: &Value, b: &Value, off: i32, len: i32) -> NativeResult {
    let total = array_len(vm, b) as i32;
    if off < 0 || len < 0 || off + len > total {
        return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
    }
    for i in 0..len {
        let c = read_one_byte(vm, this)?;
        put_byte(vm, b, (off + i) as usize, c);
    }
    Ok(Value::Null)
}

fn data_input_stream_skip_bytes(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let n = int_arg(args, 1)?;
    if n <= 0 {
        return Ok(Value::Int(0));
    }
    let input = field(vm, &this, "in");
    let mut skipped = 0;
    // prefer inner `skip`, fall back to reads
    let class = class_of(vm, &input);
    if let Ok(result) = vm.invoke_virtual(
        &class,
        "skip",
        "(J)J",
        input.clone(),
        vec![Value::Long(i64::from(n))],
        InvokeKindKind::Virtual,
    ) {
        let s = result.as_long().unwrap_or(0);
        if s > 0 {
            return Ok(Value::Int(s as i32));
        }
    }
    while skipped < n {
        let c = invoke_read(vm, &input)?;
        if c < 0 {
            break;
        }
        skipped += 1;
    }
    Ok(Value::Int(skipped))
}

fn data_input_stream_read_line(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let mut line = String::new();
    let mut saw_any = false;
    let mut terminator = false;
    loop {
        let input = field(vm, &this, "in");
        let c = invoke_read(vm, &input)?;
        if c < 0 {
            break;
        }
        saw_any = true;
        match c {
            0x0a => {
                terminator = true;
                break;
            } // \n
            0x0d => {
                // \r\n consumes one more byte
                let input2 = field(vm, &this, "in");
                let next = invoke_read(vm, &input2)?;
                if next != 0x0a && next >= 0 {
                    // can't push back on a generic stream; CLDC readLine consumes the
                    // character after \r. This matches J2SE behavior on a buffered
                    // stream for \r\n but loses a lone byte after bare \r.
                }
                terminator = true;
                break;
            }
            _ => {
                if let Some(ch) = char::from_u32(c as u32) {
                    line.push(ch);
                }
            }
        }
    }
    if !saw_any && !terminator {
        return Ok(Value::Null);
    }
    alloc_string(vm, line)
}

fn data_input_stream_read_utf(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let len_bytes = read_n_bytes(vm, &this, 2)?;
    let utf_len = ((len_bytes[0] as usize) << 8) | len_bytes[1] as usize;
    let data = read_n_bytes(vm, &this, utf_len)?;
    let string = decode_modified_utf8(vm, &data)?;
    alloc_string(vm, string)
}

/// Java "modified UTF-8" (`readUTF`/`writeUTF`, JVMS §4.4.7 + DataInput docs).
fn decode_modified_utf8(
    vm: &mut Vm<'_>,
    data: &[u8],
) -> Result<String, crate::interpreter::InterpError> {
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i];
        if b0 & 0x80 == 0 {
            // 1-byte: 0xxxxxxx (0x00 not allowed in modified UTF-8; real streams never emit it)
            out.push(u16::from(b0));
            i += 1;
        } else if b0 & 0xE0 == 0xC0 {
            if i + 1 >= data.len() {
                return Err(throw_java(
                    vm,
                    UTF_DATA_FORMAT,
                    Some("truncated 2-byte sequence".into()),
                ));
            }
            let b1 = data[i + 1];
            if b1 & 0xC0 != 0x80 {
                return Err(throw_java(
                    vm,
                    UTF_DATA_FORMAT,
                    Some("malformed 2-byte sequence".into()),
                ));
            }
            let cp = (u16::from(b0 & 0x1F) << 6) | u16::from(b1 & 0x3F);
            if cp < 0x80 {
                return Err(throw_java(
                    vm,
                    UTF_DATA_FORMAT,
                    Some("overlong encoding".into()),
                ));
            }
            out.push(cp);
            i += 2;
        } else if b0 & 0xF0 == 0xE0 {
            if i + 2 >= data.len() {
                return Err(throw_java(
                    vm,
                    UTF_DATA_FORMAT,
                    Some("truncated 3-byte sequence".into()),
                ));
            }
            let b1 = data[i + 1];
            let b2 = data[i + 2];
            if b1 & 0xC0 != 0x80 || b2 & 0xC0 != 0x80 {
                return Err(throw_java(
                    vm,
                    UTF_DATA_FORMAT,
                    Some("malformed 3-byte sequence".into()),
                ));
            }
            let cp =
                (u16::from(b0 & 0x0F) << 12) | (u16::from(b1 & 0x3F) << 6) | u16::from(b2 & 0x3F);
            out.push(cp);
            i += 3;
        } else {
            return Err(throw_java(
                vm,
                UTF_DATA_FORMAT,
                Some("malformed leading byte".into()),
            ));
        }
    }
    Ok(String::from_utf16_lossy(&out))
}

/// Encode Java "modified UTF-8".
fn encode_modified_utf8(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for unit in s.encode_utf16() {
        if (0x0001..=0x007F).contains(&unit) {
            out.push(unit as u8);
        } else if unit > 0x07FF {
            out.push(0xE0 | ((unit >> 12) & 0x0F) as u8);
            out.push(0x80 | ((unit >> 6) & 0x3F) as u8);
            out.push(0x80 | (unit & 0x3F) as u8);
        } else {
            out.push(0xC0 | ((unit >> 6) & 0x1F) as u8);
            out.push(0x80 | (unit & 0x3F) as u8);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// DataOutputStream
// ---------------------------------------------------------------------------

fn data_output_stream_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let output = reference_arg(args, 1)?;
    set_field(vm, &this, "out", output);
    set_int_field(vm, &this, "written", 0);
    Ok(Value::Null)
}

fn dos_write_byte(
    vm: &mut Vm<'_>,
    this: &Value,
    byte: i32,
) -> Result<(), crate::interpreter::InterpError> {
    let output = field(vm, this, "out");
    invoke_write(vm, &output, byte)?;
    let written = match field(vm, this, "written") {
        Value::Int(w) => w,
        _ => 0,
    };
    set_int_field(vm, this, "written", written + 1);
    Ok(())
}

fn data_output_stream_write(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = int_arg(args, 1)?;
    dos_write_byte(vm, &this, b)?;
    Ok(Value::Null)
}

fn data_output_stream_write_boolean(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let v = if super::bool_arg(args, 1) { 1 } else { 0 };
    dos_write_byte(vm, &this, v)?;
    Ok(Value::Null)
}

fn data_output_stream_write_byte(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    dos_write_byte(vm, &this, int_arg(args, 1)?)?;
    Ok(Value::Null)
}

fn data_output_stream_write_short(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let v = int_arg(args, 1)?;
    dos_write_byte(vm, &this, (v >> 8) & 0xff)?;
    dos_write_byte(vm, &this, v & 0xff)?;
    Ok(Value::Null)
}

fn data_output_stream_write_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let v = int_arg(args, 1)?;
    dos_write_byte(vm, &this, (v >> 8) & 0xff)?;
    dos_write_byte(vm, &this, v & 0xff)?;
    Ok(Value::Null)
}

fn data_output_stream_write_int(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let v = int_arg(args, 1)?;
    dos_write_byte(vm, &this, (v >> 24) & 0xff)?;
    dos_write_byte(vm, &this, (v >> 16) & 0xff)?;
    dos_write_byte(vm, &this, (v >> 8) & 0xff)?;
    dos_write_byte(vm, &this, v & 0xff)?;
    Ok(Value::Null)
}

fn data_output_stream_write_long(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let v = super::long_arg(args, 1)?;
    for shift in [56, 48, 40, 32, 24, 16, 8, 0] {
        dos_write_byte(vm, &this, ((v >> shift) & 0xff) as i32)?;
    }
    Ok(Value::Null)
}

fn data_output_stream_write_float(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let v = super::float_arg(args, 1)?;
    let bits = v.to_bits();
    dos_write_byte(vm, &this, ((bits >> 24) & 0xff) as i32)?;
    dos_write_byte(vm, &this, ((bits >> 16) & 0xff) as i32)?;
    dos_write_byte(vm, &this, ((bits >> 8) & 0xff) as i32)?;
    dos_write_byte(vm, &this, (bits & 0xff) as i32)?;
    Ok(Value::Null)
}

fn data_output_stream_write_double(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let v = super::double_arg(args, 1)?;
    let bits = v.to_bits();
    for shift in [56, 48, 40, 32, 24, 16, 8, 0] {
        dos_write_byte(vm, &this, ((bits >> shift) & 0xff) as i32)?;
    }
    Ok(Value::Null)
}

fn data_output_stream_write_bytes(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let s = string_value(vm, &reference_arg(args, 1)?).unwrap_or_default();
    for b in s.chars() {
        let code = b as u32;
        dos_write_byte(vm, &this, (code & 0xff) as i32)?;
    }
    Ok(Value::Null)
}

fn data_output_stream_write_chars(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let s = string_value(vm, &reference_arg(args, 1)?).unwrap_or_default();
    for unit in s.encode_utf16() {
        dos_write_byte(vm, &this, (unit >> 8) as i32)?;
        dos_write_byte(vm, &this, (unit & 0xff) as i32)?;
    }
    Ok(Value::Null)
}

fn data_output_stream_write_utf(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let s = string_value(vm, &reference_arg(args, 1)?).unwrap_or_default();
    let encoded = encode_modified_utf8(&s);
    if encoded.len() > 0xFFFF {
        return Err(throw_java(
            vm,
            UTF_DATA_FORMAT,
            Some("encoded string too long".into()),
        ));
    }
    dos_write_byte(vm, &this, ((encoded.len() >> 8) & 0xff) as i32)?;
    dos_write_byte(vm, &this, (encoded.len() & 0xff) as i32)?;
    for byte in encoded {
        dos_write_byte(vm, &this, i32::from(byte))?;
    }
    Ok(Value::Null)
}

fn data_output_stream_flush(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let output = field(vm, &this, "out");
    let class = class_of(vm, &output);
    vm.invoke_virtual(
        &class,
        "flush",
        "()V",
        output,
        Vec::new(),
        InvokeKindKind::Virtual,
    )?;
    Ok(Value::Null)
}

fn data_output_stream_close(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let output = field(vm, &this, "out");
    let class = class_of(vm, &output);
    vm.invoke_virtual(
        &class,
        "close",
        "()V",
        output,
        Vec::new(),
        InvokeKindKind::Virtual,
    )?;
    Ok(Value::Null)
}

fn data_output_stream_size(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(field(vm, &this, "written"))
}

// ---------------------------------------------------------------------------
// ByteArrayInputStream
// ---------------------------------------------------------------------------

fn byte_array_input_stream_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let buf = reference_arg(args, 1)?;
    let count = array_len(vm, &buf) as i32;
    set_field(vm, &this, "buf", buf);
    set_int_field(vm, &this, "pos", 0);
    set_int_field(vm, &this, "count", count);
    set_int_field(vm, &this, "mark", 0);
    Ok(Value::Null)
}

fn byte_array_input_stream_init_range(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let buf = reference_arg(args, 1)?;
    let offset = int_arg(args, 2)?;
    let length = int_arg(args, 3)?;
    let total = array_len(vm, &buf) as i32;
    let offset = offset.clamp(0, total);
    let count = (offset + length).clamp(offset, total);
    set_field(vm, &this, "buf", buf);
    set_int_field(vm, &this, "pos", offset);
    set_int_field(vm, &this, "count", count);
    set_int_field(vm, &this, "mark", offset);
    Ok(Value::Null)
}

fn byte_array_input_stream_read(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let pos = match field(vm, &this, "pos") {
        Value::Int(p) => p,
        _ => 0,
    };
    let count = match field(vm, &this, "count") {
        Value::Int(c) => c,
        _ => 0,
    };
    if pos >= count {
        return Ok(Value::Int(-1));
    }
    let buf = field(vm, &this, "buf");
    let byte = byte_at(vm, &buf, pos as usize) & 0xff;
    set_int_field(vm, &this, "pos", pos + 1);
    Ok(Value::Int(byte))
}

fn byte_array_input_stream_read_range(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = reference_arg(args, 1)?;
    let off = int_arg(args, 2)?;
    let len = int_arg(args, 3)?;
    let total = array_len(vm, &b) as i32;
    if off < 0 || len < 0 || off + len > total {
        return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
    }
    if len == 0 {
        return Ok(Value::Int(0));
    }
    let pos = match field(vm, &this, "pos") {
        Value::Int(p) => p,
        _ => 0,
    };
    let count = match field(vm, &this, "count") {
        Value::Int(c) => c,
        _ => 0,
    };
    if pos >= count {
        return Ok(Value::Int(-1));
    }
    let available = count - pos;
    let n = len.min(available);
    let buf = field(vm, &this, "buf");
    for i in 0..n {
        let byte = byte_at(vm, &buf, (pos + i) as usize);
        put_byte(vm, &b, (off + i) as usize, byte);
    }
    set_int_field(vm, &this, "pos", pos + n);
    Ok(Value::Int(n))
}

fn byte_array_input_stream_skip(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let n = super::long_arg(args, 1)?;
    let pos = match field(vm, &this, "pos") {
        Value::Int(p) => p,
        _ => 0,
    };
    let count = match field(vm, &this, "count") {
        Value::Int(c) => c,
        _ => 0,
    };
    let available = i64::from((count - pos).max(0));
    let skipped = n.clamp(0, available);
    set_int_field(vm, &this, "pos", pos + skipped as i32);
    Ok(Value::Long(skipped))
}

fn byte_array_input_stream_available(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let pos = match field(vm, &this, "pos") {
        Value::Int(p) => p,
        _ => 0,
    };
    let count = match field(vm, &this, "count") {
        Value::Int(c) => c,
        _ => 0,
    };
    Ok(Value::Int((count - pos).max(0)))
}

fn byte_array_input_stream_mark(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let pos = match field(vm, &this, "pos") {
        Value::Int(p) => p,
        _ => 0,
    };
    set_int_field(vm, &this, "mark", pos);
    Ok(Value::Null)
}

fn byte_array_input_stream_reset(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let mark = match field(vm, &this, "mark") {
        Value::Int(m) => m,
        _ => 0,
    };
    set_int_field(vm, &this, "pos", mark);
    Ok(Value::Null)
}

// ---------------------------------------------------------------------------
// ByteArrayOutputStream
// ---------------------------------------------------------------------------

fn byte_array_output_stream_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    init_baos(vm, &this, Vec::new())?;
    Ok(Value::Null)
}

fn byte_array_output_stream_init_capacity(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let capacity = int_arg(args, 1)?.max(0);
    let buf = vec![Value::Int(0); capacity as usize];
    let r = vm.heap_mut().alloc_array(ArrayKind::Byte, None, buf)?;
    set_field(vm, &this, "buf", Value::Reference(r));
    set_int_field(vm, &this, "count", 0);
    Ok(Value::Null)
}

fn init_baos(vm: &mut Vm<'_>, this: &Value, buf: Vec<Value>) -> Result<(), InterpError> {
    let r = vm.heap_mut().alloc_array(ArrayKind::Byte, None, buf)?;
    set_field(vm, this, "buf", Value::Reference(r));
    set_int_field(vm, this, "count", 0);
    Ok(())
}

fn byte_array_output_stream_write(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = int_arg(args, 1)?;
    baos_push(vm, &this, to_java_byte(b));
    Ok(Value::Null)
}

fn byte_array_output_stream_write_range(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let b = reference_arg(args, 1)?;
    let off = int_arg(args, 2)?;
    let len = int_arg(args, 3)?;
    let total = array_len(vm, &b) as i32;
    if off < 0 || len < 0 || off + len > total {
        return Err(throw_java(vm, INDEX_OUT_OF_BOUNDS, None));
    }
    for i in 0..len {
        let byte = byte_at(vm, &b, (off + i) as usize);
        baos_push(vm, &this, byte);
    }
    Ok(Value::Null)
}

fn baos_push(vm: &mut Vm<'_>, this: &Value, byte: i32) {
    let count = match field(vm, this, "count") {
        Value::Int(c) => c.max(0) as usize,
        _ => 0,
    };
    let buf = field(vm, this, "buf");
    if let Some(r) = obj_ref(&buf)
        && let Some(HeapEntry::Array(a)) = vm.heap_mut().get_mut(r)
    {
        if count < a.elements.len() {
            a.elements[count] = Value::Int(byte);
        } else {
            a.elements.push(Value::Int(byte));
        }
    }
    set_int_field(vm, this, "count", count as i32 + 1);
}

fn byte_array_output_stream_reset(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    set_int_field(vm, &this, "count", 0);
    Ok(Value::Null)
}

fn byte_array_output_stream_size(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    Ok(field(vm, &this, "count"))
}

fn byte_array_output_stream_to_byte_array(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let count = match field(vm, &this, "count") {
        Value::Int(c) => c.max(0) as usize,
        _ => 0,
    };
    let buf = field(vm, &this, "buf");
    let elements = read_array(vm, &buf);
    let mut out: Vec<Value> = elements.into_iter().take(count).collect();
    out.resize(count, Value::Int(0));
    let r = vm.heap_mut().alloc_array(ArrayKind::Byte, None, out)?;
    Ok(Value::Reference(r))
}

fn byte_array_output_stream_to_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let count = match field(vm, &this, "count") {
        Value::Int(c) => c.max(0) as usize,
        _ => 0,
    };
    let buf = field(vm, &this, "buf");
    let elements = read_array(vm, &buf);
    // Convert raw bytes (Java byte signed) back to a string. CLDC uses the
    // platform default encoding; we use lossy UTF-8 which is exact for ASCII.
    let mut bytes = Vec::with_capacity(count);
    for element in elements.into_iter().take(count) {
        let v = element.as_int().unwrap_or(0);
        bytes.push((v & 0xff) as u8);
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    alloc_string(vm, text)
}

// ---------------------------------------------------------------------------
// PrintStream
// ---------------------------------------------------------------------------

fn print_stream_init(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let output = args.get(1).cloned().unwrap_or(Value::Null);
    set_field(vm, &this, "out", output);
    Ok(Value::Null)
}

fn print_stream_write(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let byte = int_arg(args, 1)?;
    let output = field(vm, &this, "out");
    if !matches!(output, Value::Null) {
        invoke_write(vm, &output, byte)?;
    } else {
        write_stdout_bytes(vm, &[(byte & 0xff) as u8]);
    }
    Ok(Value::Null)
}

fn print_stream_print_boolean(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let text = if super::bool_arg(args, 1) {
        "true"
    } else {
        "false"
    };
    print_stream_write_str(vm, &this, text)
}

fn print_stream_print_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let c = int_arg(args, 1)? as u16;
    let text = String::from_utf16_lossy(&[c]);
    print_stream_write_str(vm, &this, &text)
}

fn print_stream_print_int(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let text = int_arg(args, 1)?.to_string();
    print_stream_write_str(vm, &this, &text)
}

fn print_stream_print_long(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let text = super::long_arg(args, 1)?.to_string();
    print_stream_write_str(vm, &this, &text)
}

fn print_stream_print_float(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let text = super::java_float_string(super::float_arg(args, 1)?);
    print_stream_write_str(vm, &this, &text)
}

fn print_stream_print_double(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let text = super::java_double_string(super::double_arg(args, 1)?);
    print_stream_write_str(vm, &this, &text)
}

fn print_stream_print_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let text = match args.get(1) {
        Some(Value::Null) | None => "null".to_owned(),
        Some(v) => string_value(vm, v).unwrap_or_else(|_| "null".to_owned()),
    };
    print_stream_write_str(vm, &this, &text)
}

fn print_stream_print_object(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    let value = args.get(1).cloned().unwrap_or(Value::Null);
    let text = super::object_to_string(vm, &value).unwrap_or_else(|_| "null".to_owned());
    print_stream_write_str(vm, &this, &text)
}

fn print_stream_println_void(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let this = receiver(args)?;
    print_stream_write_str(vm, &this, "\n")
}

fn print_stream_println_boolean(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    print_stream_print_boolean(vm, args)?;
    print_stream_println_void(vm, args)
}

fn print_stream_println_char(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    print_stream_print_char(vm, args)?;
    print_stream_println_void(vm, args)
}

fn print_stream_println_int(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    print_stream_print_int(vm, args)?;
    print_stream_println_void(vm, args)
}

fn print_stream_println_long(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    print_stream_print_long(vm, args)?;
    print_stream_println_void(vm, args)
}

fn print_stream_println_float(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    print_stream_print_float(vm, args)?;
    print_stream_println_void(vm, args)
}

fn print_stream_println_double(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    print_stream_print_double(vm, args)?;
    print_stream_println_void(vm, args)
}

fn print_stream_println_string(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    print_stream_print_string(vm, args)?;
    print_stream_println_void(vm, args)
}

fn print_stream_println_object(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    print_stream_print_object(vm, args)?;
    print_stream_println_void(vm, args)
}

/// Write a string to the stream. CLDC `PrintStream` never throws IOException;
/// output to an inner stream swallows errors. `println` uses `\n`.
fn print_stream_write_str(vm: &mut Vm<'_>, this: &Value, text: &str) -> NativeResult {
    let output = field(vm, this, "out");
    if !matches!(output, Value::Null) {
        for byte in text.as_bytes() {
            let _ = invoke_write(vm, &output, i32::from(*byte));
        }
    } else {
        write_stdout_bytes(vm, text.as_bytes());
    }
    Ok(Value::Null)
}

fn write_stdout_bytes(vm: &Vm<'_>, bytes: &[u8]) {
    if let Some(log) = vm.native_state::<ferrume_core::InstanceLog>() {
        log.append(bytes);
        return;
    }
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(bytes);
    let _ = out.flush();
}
