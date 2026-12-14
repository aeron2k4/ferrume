//! CLDC 1.1 classlib `java.lang`/`java.util`/`java.io` (issue #7): signatures
//! + behavior. Clean-room; exercises natives through the interpreter.

use ferrume_jvm::classloader::{ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::{InvokeKindKind, Value, Vm};

fn with_vm<R>(f: impl FnOnce(&mut Vm<'_>) -> R) -> R {
    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    let mut vm = Vm::new(&mut loader);
    f(&mut vm)
}

fn new_instance(vm: &mut Vm<'_>, class: &str, init_desc: &str, args: Vec<Value>) -> Value {
    let obj = vm.new_object(class).unwrap();
    vm.invoke_virtual(
        class,
        "<init>",
        init_desc,
        obj.clone(),
        args,
        InvokeKindKind::Special,
    )
    .unwrap();
    obj
}

fn call(
    vm: &mut Vm<'_>,
    class: &str,
    name: &str,
    desc: &str,
    recv: &Value,
    args: Vec<Value>,
) -> Value {
    vm.invoke_virtual(
        class,
        name,
        desc,
        recv.clone(),
        args,
        InvokeKindKind::Virtual,
    )
    .unwrap()
}

fn jstr(vm: &mut Vm<'_>, s: &str) -> Value {
    Value::Reference(vm.heap_mut().alloc_string(s.to_owned()).unwrap())
}

fn int_of(v: Value) -> i32 {
    v.as_int().unwrap()
}

#[test]
fn console_and_stack_trace_are_routed_to_the_vm_log() {
    with_vm(|vm| {
        let log = ferrume_core::InstanceLog::new("test");
        vm.set_native_state(log.clone());
        let class = "java/io/PrintStream";
        let stream = new_instance(vm, class, "(Ljava/io/OutputStream;)V", vec![Value::Null]);
        call(vm, class, "write", "(I)V", &stream, vec![Value::Int(65)]);
        call(vm, class, "println", "(I)V", &stream, vec![Value::Int(7)]);
        let class = "java/lang/Throwable";
        let error = new_instance(vm, class, "()V", vec![]);
        call(vm, class, "printStackTrace", "()V", &error, vec![]);
        assert_eq!(log.snapshot(), "A7\njava.lang.Throwable\n");
    });
}

// ---------------------------------------------------------------------------
// signatures
// ---------------------------------------------------------------------------

fn class_bytes(name: &str) -> Vec<u8> {
    ferrume_jvm::classlib::system_class(name).expect("classlib class emitted")
}

fn assert_method(name: &str, mname: &str, desc: &str) {
    let bytes = class_bytes(name);
    let cf = ferrume_jvm::classfile::ClassFile::parse(&bytes).unwrap();
    let pool = &cf.constant_pool;
    let found = cf.methods.iter().any(|m| {
        m.name(pool).map(|n| n.as_str() == mname).unwrap_or(false)
            && m.descriptor(pool)
                .map(|d| d.as_str() == desc)
                .unwrap_or(false)
    });
    assert!(found, "{name} missing {mname}{desc}");
}

#[test]
fn java_lang_signatures_cldc11() {
    assert_method("java/lang/Object", "<init>", "()V");
    assert_method("java/lang/Object", "toString", "()Ljava/lang/String;");
    assert_method("java/lang/Object", "equals", "(Ljava/lang/Object;)Z");
    assert_method("java/lang/Object", "hashCode", "()I");
    assert_method("java/lang/Object", "getClass", "()Ljava/lang/Class;");
    assert_method("java/lang/String", "charAt", "(I)C");
    assert_method("java/lang/String", "substring", "(II)Ljava/lang/String;");
    assert_method(
        "java/lang/StringBuffer",
        "append",
        "(Ljava/lang/String;)Ljava/lang/StringBuffer;",
    );
    assert_method("java/lang/Math", "abs", "(I)I");
    assert_method("java/lang/System", "currentTimeMillis", "()J");
    assert_method("java/lang/Thread", "sleep", "(J)V");
    assert_method("java/lang/Throwable", "getMessage", "()Ljava/lang/String;");
}

#[test]
fn java_util_signatures_cldc11() {
    // Vector
    for d in ["()V", "(I)V", "(II)V"] {
        assert_method("java/util/Vector", "<init>", d);
    }
    assert_method("java/util/Vector", "addElement", "(Ljava/lang/Object;)V");
    assert_method("java/util/Vector", "capacity", "()I");
    assert_method("java/util/Vector", "copyInto", "([Ljava/lang/Object;)V");
    assert_method("java/util/Vector", "elementAt", "(I)Ljava/lang/Object;");
    assert_method("java/util/Vector", "elements", "()Ljava/util/Enumeration;");
    assert_method("java/util/Vector", "firstElement", "()Ljava/lang/Object;");
    assert_method("java/util/Vector", "lastElement", "()Ljava/lang/Object;");
    assert_method("java/util/Vector", "indexOf", "(Ljava/lang/Object;)I");
    assert_method("java/util/Vector", "indexOf", "(Ljava/lang/Object;I)I");
    assert_method(
        "java/util/Vector",
        "insertElementAt",
        "(Ljava/lang/Object;I)V",
    );
    assert_method("java/util/Vector", "isEmpty", "()Z");
    assert_method("java/util/Vector", "removeElementAt", "(I)V");
    assert_method("java/util/Vector", "removeElement", "(Ljava/lang/Object;)Z");
    assert_method("java/util/Vector", "removeAllElements", "()V");
    assert_method("java/util/Vector", "setElementAt", "(Ljava/lang/Object;I)V");
    assert_method("java/util/Vector", "size", "()I");
    assert_method("java/util/Vector", "trimToSize", "()V");
    // Stack
    assert_method(
        "java/util/Stack",
        "push",
        "(Ljava/lang/Object;)Ljava/lang/Object;",
    );
    assert_method("java/util/Stack", "pop", "()Ljava/lang/Object;");
    assert_method("java/util/Stack", "peek", "()Ljava/lang/Object;");
    assert_method("java/util/Stack", "empty", "()Z");
    assert_method("java/util/Stack", "search", "(Ljava/lang/Object;)I");
    // Hashtable
    assert_method("java/util/Hashtable", "<init>", "()V");
    assert_method("java/util/Hashtable", "<init>", "(I)V");
    assert_method("java/util/Hashtable", "clear", "()V");
    assert_method("java/util/Hashtable", "contains", "(Ljava/lang/Object;)Z");
    assert_method(
        "java/util/Hashtable",
        "containsKey",
        "(Ljava/lang/Object;)Z",
    );
    assert_method(
        "java/util/Hashtable",
        "elements",
        "()Ljava/util/Enumeration;",
    );
    assert_method(
        "java/util/Hashtable",
        "get",
        "(Ljava/lang/Object;)Ljava/lang/Object;",
    );
    assert_method("java/util/Hashtable", "isEmpty", "()Z");
    assert_method("java/util/Hashtable", "keys", "()Ljava/util/Enumeration;");
    assert_method(
        "java/util/Hashtable",
        "put",
        "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
    );
    assert_method(
        "java/util/Hashtable",
        "remove",
        "(Ljava/lang/Object;)Ljava/lang/Object;",
    );
    assert_method("java/util/Hashtable", "size", "()I");
    // Random
    assert_method("java/util/Random", "<init>", "()V");
    assert_method("java/util/Random", "<init>", "(J)V");
    assert_method("java/util/Random", "nextInt", "()I");
    assert_method("java/util/Random", "nextInt", "(I)I");
    assert_method("java/util/Random", "nextLong", "()J");
    assert_method("java/util/Random", "nextFloat", "()F");
    assert_method("java/util/Random", "nextDouble", "()D");
    assert_method("java/util/Random", "nextBoolean", "()Z");
    assert_method("java/util/Random", "setSeed", "(J)V");
    // Date
    assert_method("java/util/Date", "<init>", "()V");
    assert_method("java/util/Date", "<init>", "(J)V");
    assert_method("java/util/Date", "getTime", "()J");
    assert_method("java/util/Date", "setTime", "(J)V");
    // Timer (MIDP 2.0)
    assert_method("java/util/Timer", "cancel", "()V");
    assert_method("java/util/Timer", "schedule", "(Ljava/util/TimerTask;J)V");
    assert_method("java/util/Timer", "schedule", "(Ljava/util/TimerTask;JJ)V");
    assert_method(
        "java/util/Timer",
        "schedule",
        "(Ljava/util/TimerTask;Ljava/util/Date;)V",
    );
    assert_method(
        "java/util/Timer",
        "schedule",
        "(Ljava/util/TimerTask;Ljava/util/Date;J)V",
    );
    assert_method(
        "java/util/Timer",
        "scheduleAtFixedRate",
        "(Ljava/util/TimerTask;JJ)V",
    );
    assert_method(
        "java/util/Timer",
        "scheduleAtFixedRate",
        "(Ljava/util/TimerTask;Ljava/util/Date;J)V",
    );
    assert_method("java/util/TimerTask", "cancel", "()Z");
    assert_method("java/util/TimerTask", "scheduledExecutionTime", "()J");
    // Enumeration
    assert_method("java/util/Enumeration", "hasMoreElements", "()Z");
    assert_method(
        "java/util/Enumeration",
        "nextElement",
        "()Ljava/lang/Object;",
    );
}

#[test]
fn java_io_signatures_cldc11() {
    // InputStream
    assert_method("java/io/InputStream", "read", "()I");
    assert_method("java/io/InputStream", "read", "([B)I");
    assert_method("java/io/InputStream", "read", "([BII)I");
    assert_method("java/io/InputStream", "skip", "(J)J");
    assert_method("java/io/InputStream", "available", "()I");
    assert_method("java/io/InputStream", "close", "()V");
    assert_method("java/io/InputStream", "mark", "(I)V");
    assert_method("java/io/InputStream", "reset", "()V");
    assert_method("java/io/InputStream", "markSupported", "()Z");
    // OutputStream
    assert_method("java/io/OutputStream", "write", "(I)V");
    assert_method("java/io/OutputStream", "write", "([B)V");
    assert_method("java/io/OutputStream", "write", "([BII)V");
    assert_method("java/io/OutputStream", "flush", "()V");
    assert_method("java/io/OutputStream", "close", "()V");
    // DataInputStream
    assert_method(
        "java/io/DataInputStream",
        "<init>",
        "(Ljava/io/InputStream;)V",
    );
    assert_method("java/io/DataInputStream", "readBoolean", "()Z");
    assert_method("java/io/DataInputStream", "readByte", "()B");
    assert_method("java/io/DataInputStream", "readChar", "()C");
    assert_method("java/io/DataInputStream", "readShort", "()S");
    assert_method("java/io/DataInputStream", "readInt", "()I");
    assert_method("java/io/DataInputStream", "readLong", "()J");
    assert_method("java/io/DataInputStream", "readFloat", "()F");
    assert_method("java/io/DataInputStream", "readDouble", "()D");
    assert_method("java/io/DataInputStream", "readUnsignedByte", "()I");
    assert_method("java/io/DataInputStream", "readUnsignedShort", "()I");
    assert_method("java/io/DataInputStream", "readUTF", "()Ljava/lang/String;");
    assert_method("java/io/DataInputStream", "readFully", "([B)V");
    assert_method("java/io/DataInputStream", "readFully", "([BII)V");
    assert_method("java/io/DataInputStream", "skipBytes", "(I)I");
    // DataOutputStream
    assert_method(
        "java/io/DataOutputStream",
        "<init>",
        "(Ljava/io/OutputStream;)V",
    );
    assert_method("java/io/DataOutputStream", "writeBoolean", "(Z)V");
    assert_method("java/io/DataOutputStream", "writeByte", "(I)V");
    assert_method("java/io/DataOutputStream", "writeShort", "(I)V");
    assert_method("java/io/DataOutputStream", "writeChar", "(I)V");
    assert_method("java/io/DataOutputStream", "writeInt", "(I)V");
    assert_method("java/io/DataOutputStream", "writeLong", "(J)V");
    assert_method("java/io/DataOutputStream", "writeFloat", "(F)V");
    assert_method("java/io/DataOutputStream", "writeDouble", "(D)V");
    assert_method(
        "java/io/DataOutputStream",
        "writeBytes",
        "(Ljava/lang/String;)V",
    );
    assert_method(
        "java/io/DataOutputStream",
        "writeChars",
        "(Ljava/lang/String;)V",
    );
    assert_method(
        "java/io/DataOutputStream",
        "writeUTF",
        "(Ljava/lang/String;)V",
    );
    assert_method("java/io/DataOutputStream", "size", "()I");
}

// ---------------------------------------------------------------------------
// java.util behavior
// ---------------------------------------------------------------------------

#[test]
fn vector_behavior() {
    with_vm(|vm| {
        let v = new_instance(vm, "java/util/Vector", "()V", vec![]);
        assert_eq!(
            int_of(call(vm, "java/util/Vector", "size", "()I", &v, vec![])),
            0
        );
        assert_eq!(
            int_of(call(vm, "java/util/Vector", "isEmpty", "()Z", &v, vec![])),
            1
        );
        let a = jstr(vm, "a");
        let b = jstr(vm, "b");
        let c = jstr(vm, "c");
        call(
            vm,
            "java/util/Vector",
            "addElement",
            "(Ljava/lang/Object;)V",
            &v,
            vec![a.clone()],
        );
        call(
            vm,
            "java/util/Vector",
            "addElement",
            "(Ljava/lang/Object;)V",
            &v,
            vec![b.clone()],
        );
        call(
            vm,
            "java/util/Vector",
            "addElement",
            "(Ljava/lang/Object;)V",
            &v,
            vec![c.clone()],
        );
        assert_eq!(
            int_of(call(vm, "java/util/Vector", "size", "()I", &v, vec![])),
            3
        );
        assert_eq!(
            call(
                vm,
                "java/util/Vector",
                "elementAt",
                "(I)Ljava/lang/Object;",
                &v,
                vec![Value::Int(1)]
            ),
            b
        );
        assert_eq!(
            call(
                vm,
                "java/util/Vector",
                "firstElement",
                "()Ljava/lang/Object;",
                &v,
                vec![]
            ),
            a
        );
        assert_eq!(
            call(
                vm,
                "java/util/Vector",
                "lastElement",
                "()Ljava/lang/Object;",
                &v,
                vec![]
            ),
            c
        );
        // indexOf uses java equals (string equality)
        let a2 = jstr(vm, "a");
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Vector",
                "indexOf",
                "(Ljava/lang/Object;)I",
                &v,
                vec![a2]
            )),
            0
        );
        // insertElementAt
        let z = jstr(vm, "z");
        call(
            vm,
            "java/util/Vector",
            "insertElementAt",
            "(Ljava/lang/Object;I)V",
            &v,
            vec![z.clone(), Value::Int(0)],
        );
        assert_eq!(
            int_of(call(vm, "java/util/Vector", "size", "()I", &v, vec![])),
            4
        );
        assert_eq!(
            call(
                vm,
                "java/util/Vector",
                "elementAt",
                "(I)Ljava/lang/Object;",
                &v,
                vec![Value::Int(0)]
            ),
            z
        );
        // removeElement
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Vector",
                "removeElement",
                "(Ljava/lang/Object;)Z",
                &v,
                vec![z]
            )),
            1
        );
        assert_eq!(
            int_of(call(vm, "java/util/Vector", "size", "()I", &v, vec![])),
            3
        );
        // setElementAt
        let q = jstr(vm, "q");
        call(
            vm,
            "java/util/Vector",
            "setElementAt",
            "(Ljava/lang/Object;I)V",
            &v,
            vec![q.clone(), Value::Int(0)],
        );
        assert_eq!(
            call(
                vm,
                "java/util/Vector",
                "elementAt",
                "(I)Ljava/lang/Object;",
                &v,
                vec![Value::Int(0)]
            ),
            q
        );
        // elements() -> Enumeration
        let en = call(
            vm,
            "java/util/Vector",
            "elements",
            "()Ljava/util/Enumeration;",
            &v,
            vec![],
        );
        let mut count = 0;
        while int_of(call(
            vm,
            "java/util/Enumeration",
            "hasMoreElements",
            "()Z",
            &en,
            vec![],
        )) != 0
        {
            let _ = call(
                vm,
                "java/util/Enumeration",
                "nextElement",
                "()Ljava/lang/Object;",
                &en,
                vec![],
            );
            count += 1;
        }
        assert_eq!(count, 3);
        // removeAllElements
        call(
            vm,
            "java/util/Vector",
            "removeAllElements",
            "()V",
            &v,
            vec![],
        );
        assert_eq!(
            int_of(call(vm, "java/util/Vector", "isEmpty", "()Z", &v, vec![])),
            1
        );
    });
}

#[test]
fn stack_behavior() {
    with_vm(|vm| {
        let s = new_instance(vm, "java/util/Stack", "()V", vec![]);
        assert_eq!(
            int_of(call(vm, "java/util/Stack", "empty", "()Z", &s, vec![])),
            1
        );
        let a = jstr(vm, "a");
        let b = jstr(vm, "b");
        call(
            vm,
            "java/util/Stack",
            "push",
            "(Ljava/lang/Object;)Ljava/lang/Object;",
            &s,
            vec![a.clone()],
        );
        call(
            vm,
            "java/util/Stack",
            "push",
            "(Ljava/lang/Object;)Ljava/lang/Object;",
            &s,
            vec![b.clone()],
        );
        assert_eq!(
            call(
                vm,
                "java/util/Stack",
                "peek",
                "()Ljava/lang/Object;",
                &s,
                vec![]
            ),
            b
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Stack",
                "search",
                "(Ljava/lang/Object;)I",
                &s,
                vec![a.clone()]
            )),
            2
        );
        assert_eq!(
            call(
                vm,
                "java/util/Stack",
                "pop",
                "()Ljava/lang/Object;",
                &s,
                vec![]
            ),
            b
        );
        assert_eq!(
            call(
                vm,
                "java/util/Stack",
                "pop",
                "()Ljava/lang/Object;",
                &s,
                vec![]
            ),
            a
        );
        assert_eq!(
            int_of(call(vm, "java/util/Stack", "empty", "()Z", &s, vec![])),
            1
        );
    });
}

#[test]
fn hashtable_behavior() {
    with_vm(|vm| {
        let h = new_instance(vm, "java/util/Hashtable", "()V", vec![]);
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Hashtable",
                "isEmpty",
                "()Z",
                &h,
                vec![]
            )),
            1
        );
        let k1 = jstr(vm, "key");
        let v1 = jstr(vm, "value");
        assert_eq!(
            call(
                vm,
                "java/util/Hashtable",
                "put",
                "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
                &h,
                vec![k1.clone(), v1.clone()]
            ),
            Value::Null
        );
        assert_eq!(
            int_of(call(vm, "java/util/Hashtable", "size", "()I", &h, vec![])),
            1
        );
        // get with equal key
        let k1b = jstr(vm, "key");
        assert_eq!(
            call(
                vm,
                "java/util/Hashtable",
                "get",
                "(Ljava/lang/Object;)Ljava/lang/Object;",
                &h,
                vec![k1b.clone()]
            ),
            v1
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Hashtable",
                "containsKey",
                "(Ljava/lang/Object;)Z",
                &h,
                vec![k1b.clone()]
            )),
            1
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Hashtable",
                "contains",
                "(Ljava/lang/Object;)Z",
                &h,
                vec![v1.clone()]
            )),
            1
        );
        // keys/elements
        let keys = call(
            vm,
            "java/util/Hashtable",
            "keys",
            "()Ljava/util/Enumeration;",
            &h,
            vec![],
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Enumeration",
                "hasMoreElements",
                "()Z",
                &keys,
                vec![]
            )),
            1
        );
        // replace returns old
        let v2 = jstr(vm, "v2");
        assert_eq!(
            call(
                vm,
                "java/util/Hashtable",
                "put",
                "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
                &h,
                vec![k1.clone(), v2]
            ),
            v1
        );
        assert_eq!(
            int_of(call(vm, "java/util/Hashtable", "size", "()I", &h, vec![])),
            1
        );
        // remove
        assert!(
            call(
                vm,
                "java/util/Hashtable",
                "remove",
                "(Ljava/lang/Object;)Ljava/lang/Object;",
                &h,
                vec![k1]
            )
            .is_match_ref()
        );
        assert_eq!(
            int_of(call(vm, "java/util/Hashtable", "size", "()I", &h, vec![])),
            0
        );
        // clear
        call(vm, "java/util/Hashtable", "clear", "()V", &h, vec![]);
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Hashtable",
                "isEmpty",
                "()Z",
                &h,
                vec![]
            )),
            1
        );
    });
}

trait IsMatchRef {
    fn is_match_ref(&self) -> bool;
}
impl IsMatchRef for Value {
    fn is_match_ref(&self) -> bool {
        !matches!(self, Value::Null)
    }
}

#[test]
fn random_behavior_seeded() {
    with_vm(|vm| {
        let r1 = new_instance(vm, "java/util/Random", "(J)V", vec![Value::Long(42)]);
        let r2 = new_instance(vm, "java/util/Random", "(J)V", vec![Value::Long(42)]);
        // identical seeds -> identical sequence
        for _ in 0..5 {
            let a = call(vm, "java/util/Random", "nextInt", "()I", &r1, vec![]);
            let b = call(vm, "java/util/Random", "nextInt", "()I", &r2, vec![]);
            assert_eq!(a, b);
        }
        // classic java.util.Random seed=42 first nextInt() == -1170105035
        let r = new_instance(vm, "java/util/Random", "(J)V", vec![Value::Long(42)]);
        assert_eq!(
            int_of(call(vm, "java/util/Random", "nextInt", "()I", &r, vec![])),
            -1_170_105_035
        );
        // nextInt(bound) in range
        let rb = new_instance(vm, "java/util/Random", "(J)V", vec![Value::Long(7)]);
        for _ in 0..20 {
            let v = int_of(call(
                vm,
                "java/util/Random",
                "nextInt",
                "(I)I",
                &rb,
                vec![Value::Int(100)],
            ));
            assert!((0..100).contains(&v), "bound violated: {v}");
        }
    });
}

#[test]
fn date_behavior() {
    with_vm(|vm| {
        let d = new_instance(vm, "java/util/Date", "(J)V", vec![Value::Long(1_000_000)]);
        assert_eq!(
            call(vm, "java/util/Date", "getTime", "()J", &d, vec![]),
            Value::Long(1_000_000)
        );
        call(
            vm,
            "java/util/Date",
            "setTime",
            "(J)V",
            &d,
            vec![Value::Long(2_000_000)],
        );
        assert_eq!(
            call(vm, "java/util/Date", "getTime", "()J", &d, vec![]),
            Value::Long(2_000_000)
        );
        // equals
        let d2 = new_instance(vm, "java/util/Date", "(J)V", vec![Value::Long(2_000_000)]);
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Date",
                "equals",
                "(Ljava/lang/Object;)Z",
                &d,
                vec![d2.clone()]
            )),
            1
        );
        assert_eq!(
            int_of(call(vm, "java/util/Date", "hashCode", "()I", &d, vec![])),
            int_of(call(vm, "java/util/Date", "hashCode", "()I", &d2, vec![]))
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/util/Date",
                "equals",
                "(Ljava/lang/Object;)Z",
                &d,
                vec![Value::Null]
            )),
            0
        );
    });
}

#[test]
fn timer_records_cancellation_no_scheduler() {
    with_vm(|vm| {
        let t = new_instance(vm, "java/util/Timer", "()V", vec![]);
        // a minimal concrete TimerTask subclass object
        let task = vm.new_object("java/util/TimerTask").unwrap();
        // schedule validates + does not require scheduler
        call(
            vm,
            "java/util/Timer",
            "schedule",
            "(Ljava/util/TimerTask;J)V",
            &t,
            vec![task.clone(), Value::Long(10)],
        );
        call(vm, "java/util/Timer", "cancel", "()V", &t, vec![]);
        call(vm, "java/util/TimerTask", "cancel", "()Z", &task, vec![]);
    });
}

// ---------------------------------------------------------------------------
// java.io behavior
// ---------------------------------------------------------------------------

fn byte_array(vm: &mut Vm<'_>, bytes: &[i32]) -> Value {
    let elems: Vec<Value> = bytes.iter().map(|b| Value::Int(*b)).collect();
    let r = vm
        .heap_mut()
        .alloc_array(ferrume_jvm::interpreter::heap::ArrayKind::Byte, None, elems)
        .unwrap();
    Value::Reference(r)
}

#[test]
fn data_stream_roundtrip_big_endian() {
    with_vm(|vm| {
        // ByteArrayOutputStream + DataOutputStream
        let baos = new_instance(vm, "java/io/ByteArrayOutputStream", "()V", vec![]);
        let dos = new_instance(
            vm,
            "java/io/DataOutputStream",
            "(Ljava/io/OutputStream;)V",
            vec![baos.clone()],
        );
        call(
            vm,
            "java/io/DataOutputStream",
            "writeInt",
            "(I)V",
            &dos,
            vec![Value::Int(0x01020304)],
        );
        call(
            vm,
            "java/io/DataOutputStream",
            "writeBoolean",
            "(Z)V",
            &dos,
            vec![Value::Int(1)],
        );
        call(
            vm,
            "java/io/DataOutputStream",
            "writeByte",
            "(I)V",
            &dos,
            vec![Value::Int(0x7f)],
        );
        call(
            vm,
            "java/io/DataOutputStream",
            "writeShort",
            "(I)V",
            &dos,
            vec![Value::Int(0x0102)],
        );
        call(
            vm,
            "java/io/DataOutputStream",
            "writeChar",
            "(I)V",
            &dos,
            vec![Value::Int(0x4142)],
        );
        call(
            vm,
            "java/io/DataOutputStream",
            "writeLong",
            "(J)V",
            &dos,
            vec![Value::Long(0x0102030405060708)],
        );
        let s = jstr(vm, "hello");
        call(
            vm,
            "java/io/DataOutputStream",
            "writeUTF",
            "(Ljava/lang/String;)V",
            &dos,
            vec![s],
        );
        // size matches bytes written
        let written = int_of(call(
            vm,
            "java/io/DataOutputStream",
            "size",
            "()I",
            &dos,
            vec![],
        ));
        let data = call(
            vm,
            "java/io/ByteArrayOutputStream",
            "toByteArray",
            "()[B",
            &baos,
            vec![],
        );
        // big-endian int 01 02 03 04
        match &data {
            Value::Reference(r) => match vm.heap().get(*r) {
                Some(ferrume_jvm::interpreter::heap::HeapEntry::Array(a)) => {
                    let bytes: Vec<i32> = a
                        .elements
                        .iter()
                        .take(4)
                        .map(|v| v.as_int().unwrap())
                        .collect();
                    assert_eq!(bytes, vec![1, 2, 3, 4]);
                    assert_eq!(a.elements.len(), written as usize);
                }
                _ => panic!("not array"),
            },
            _ => panic!("not ref"),
        }
        // read back
        let bais = new_instance(vm, "java/io/ByteArrayInputStream", "([B)V", vec![data]);
        let dis = new_instance(
            vm,
            "java/io/DataInputStream",
            "(Ljava/io/InputStream;)V",
            vec![bais],
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/DataInputStream",
                "readInt",
                "()I",
                &dis,
                vec![]
            )),
            0x01020304
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/DataInputStream",
                "readBoolean",
                "()Z",
                &dis,
                vec![]
            )),
            1
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/DataInputStream",
                "readByte",
                "()B",
                &dis,
                vec![]
            )),
            0x7f
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/DataInputStream",
                "readShort",
                "()S",
                &dis,
                vec![]
            )),
            0x0102
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/DataInputStream",
                "readChar",
                "()C",
                &dis,
                vec![]
            )),
            0x4142
        );
        assert_eq!(
            call(
                vm,
                "java/io/DataInputStream",
                "readLong",
                "()J",
                &dis,
                vec![]
            ),
            Value::Long(0x0102030405060708)
        );
        let s = call(
            vm,
            "java/io/DataInputStream",
            "readUTF",
            "()Ljava/lang/String;",
            &dis,
            vec![],
        );
        assert_eq!(string_of(vm, &s), "hello");
    });
}

fn string_of(vm: &Vm<'_>, v: &Value) -> String {
    match v {
        Value::Reference(r) => match vm.heap().get(*r) {
            Some(ferrume_jvm::interpreter::heap::HeapEntry::String(s)) => s.clone(),
            _ => panic!("not string"),
        },
        _ => panic!("not ref"),
    }
}

#[test]
fn byte_array_streams() {
    with_vm(|vm| {
        let buf = byte_array(vm, &[10, 20, 30, 40, 50]);
        let in_stream = new_instance(vm, "java/io/ByteArrayInputStream", "([B)V", vec![buf]);
        assert_eq!(
            int_of(call(
                vm,
                "java/io/ByteArrayInputStream",
                "available",
                "()I",
                &in_stream,
                vec![]
            )),
            5
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/ByteArrayInputStream",
                "read",
                "()I",
                &in_stream,
                vec![]
            )),
            10
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/ByteArrayInputStream",
                "read",
                "()I",
                &in_stream,
                vec![]
            )),
            20
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/ByteArrayInputStream",
                "available",
                "()I",
                &in_stream,
                vec![]
            )),
            3
        );
    });
}

#[test]
fn output_stream_write_through_and_dataoutput_written() {
    with_vm(|vm| {
        let baos = new_instance(vm, "java/io/ByteArrayOutputStream", "()V", vec![]);
        // OutputStream.write(byte[]) on ByteArrayOutputStream dispatches write(int)
        let arr = byte_array(vm, &[1, 2, 3]);
        call(
            vm,
            "java/io/ByteArrayOutputStream",
            "write",
            "([B)V",
            &baos,
            vec![arr],
        );
        assert_eq!(
            int_of(call(
                vm,
                "java/io/ByteArrayOutputStream",
                "size",
                "()I",
                &baos,
                vec![]
            )),
            3
        );
    });
}
