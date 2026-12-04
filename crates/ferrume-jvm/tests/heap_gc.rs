//! Acceptance (issue #8): per-instance arena heap + configurable cap; bump
//! allocation; handles (no raw pointers); single-generation mark-sweep GC;
//! GC only at safe points; out-of-heap throws `java/lang/OutOfMemoryError`
//! instead of crashing the process. Replaces the minimal heap of #5 (no two
//! heap systems). No concurrent GC, no multi-tier GC, no GC performance work.

use std::collections::BTreeMap;
use std::process::Command;

use ferrume_jvm::classloader::{AppJar, ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::heap::{Heap, HeapEntry, OutOfMemory};
use ferrume_jvm::interpreter::native;
use ferrume_jvm::interpreter::{InvokeKindKind, Value, Vm};

// ---------------------------------------------------------------------------
// Heap-level: mark-sweep reclaim + reachability + bump/slot reuse + OOM
// ---------------------------------------------------------------------------

#[test]
fn mark_sweep_reclaims_unreferenced() {
    let mut h = Heap::with_capacity(64);
    let a = h.alloc_object("A".to_owned(), BTreeMap::new()).unwrap();
    let b = h.alloc_object("B".to_owned(), BTreeMap::new()).unwrap();
    assert_eq!(h.live(), 2);
    // root only `a`; `b` is unreachable.
    h.mark_sweep(&[a]);
    assert_eq!(h.live(), 1);
    assert!(h.get(a).is_some());
    assert!(h.get(b).is_none());
    assert_eq!(h.gc_count(), 1);
    assert!(h.swept_total() >= 1);
}

#[test]
fn mark_sweep_follows_references() {
    let mut h = Heap::with_capacity(64);
    let b = h.alloc_object("B".to_owned(), BTreeMap::new()).unwrap();
    let mut fields = BTreeMap::new();
    fields.insert("next".to_owned(), Value::Reference(b));
    let a = h.alloc_object("A".to_owned(), fields).unwrap();
    let c = h.alloc_object("C".to_owned(), BTreeMap::new()).unwrap();
    // root `a`; `b` reachable through field; `c` unreachable.
    h.mark_sweep(&[a]);
    assert_eq!(h.live(), 2);
    assert!(h.get(a).is_some());
    assert!(h.get(b).is_some());
    assert!(h.get(c).is_none());
}

#[test]
fn mark_sweep_through_array_elements() {
    let mut h = Heap::with_capacity(64);
    let x = h.alloc_object("X".to_owned(), BTreeMap::new()).unwrap();
    let arr = h
        .alloc_array(
            ferrume_jvm::interpreter::heap::ArrayKind::Reference,
            None,
            vec![Value::Reference(x)],
        )
        .unwrap();
    let _orphan = h.alloc_object("Y".to_owned(), BTreeMap::new()).unwrap();
    h.mark_sweep(&[arr]);
    assert!(h.get(arr).is_some());
    assert!(h.get(x).is_some());
    assert_eq!(h.live(), 2);
}

#[test]
fn swept_slots_are_reused_bump() {
    let mut h = Heap::with_capacity(64);
    let a = h.alloc_object("A".to_owned(), BTreeMap::new()).unwrap();
    h.mark_sweep(&[]); // sweep everything
    assert_eq!(h.live(), 0);
    let b = h.alloc_object("B".to_owned(), BTreeMap::new()).unwrap();
    // handle slot reused after sweep; no raw pointers; arena not cleared.
    assert_eq!(a, b);
    assert!(matches!(h.get(b), Some(HeapEntry::Object(_))));
}

#[test]
fn exceeding_capacity_returns_out_of_memory() {
    let mut h = Heap::with_capacity(1);
    let _a = h.alloc_object("A".to_owned(), BTreeMap::new()).unwrap();
    assert_eq!(h.live(), 1);
    assert_eq!(
        h.alloc_object("B".to_owned(), BTreeMap::new()),
        Err(OutOfMemory)
    );
    assert_eq!(h.alloc_string("x".to_owned()), Err(OutOfMemory));
    assert_eq!(
        h.alloc_array(
            ferrume_jvm::interpreter::heap::ArrayKind::Reference,
            None,
            vec![Value::Null]
        ),
        Err(OutOfMemory)
    );
    // did not crash; still 1 live; reserved OOM object always valid.
    assert_eq!(h.live(), 1);
    match h.oom_value() {
        Value::Reference(r) => assert!(matches!(h.get(r), Some(HeapEntry::Object(_)))),
        _ => panic!("reserved OOM not a reference"),
    }
}

#[test]
fn configurable_capacity_per_instance() {
    let mut small = Heap::with_capacity(1);
    let big = Heap::with_capacity(10_000);
    assert_eq!(small.capacity(), 1);
    assert_eq!(big.capacity(), 10_000);
    // two independent arenas; nothing shared.
    let _ = small.alloc_object("A".to_owned(), BTreeMap::new()).unwrap();
    assert_eq!(small.live(), 1);
    assert_eq!(big.live(), 0);
    small.set_capacity(5);
    assert_eq!(small.capacity(), 5);
    // array length pre-check against cap.
    assert!(small.check_array_len(100).is_err());
    assert!(big.check_array_len(100).is_ok());
}

#[test]
fn system_gc_runs_only_at_safe_point() {
    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    let mut vm = Vm::new(&mut loader);
    native::register_minimal_natives(&mut vm);
    let orphan = vm
        .heap_mut()
        .alloc_object("Orphan".to_owned(), BTreeMap::new())
        .unwrap();
    let gc_before = vm.heap().gc_count();

    vm.invoke_static("java/lang/System", "gc", "()V", vec![])
        .unwrap();
    assert_eq!(vm.heap().gc_count(), gc_before);
    assert!(vm.heap().get(orphan).is_some());

    vm.safe_point();
    assert_eq!(vm.heap().gc_count(), gc_before + 1);
    assert!(vm.heap().get(orphan).is_none());
}

#[test]
fn reserved_oom_object_always_valid() {
    let h = Heap::with_capacity(1);
    let v = h.oom_value();
    match v {
        Value::Reference(r) => {
            let Some(HeapEntry::Object(o)) = h.get(r) else {
                panic!("reserved OOM missing");
            };
            assert_eq!(o.class_name, "java/lang/OutOfMemoryError");
        }
        _ => panic!("not a reference"),
    }
}

// ---------------------------------------------------------------------------
// MIDlet acceptance: allocate many objects; GC reclaims; OOM caught/uncaught
// ---------------------------------------------------------------------------

const MIDLET_STUB: &str = r#"
package javax.microedition.midlet;
public abstract class MIDlet {
    protected MIDlet() {}
    public abstract void startApp();
    protected abstract void pauseApp();
    public abstract void destroyApp(boolean unconditional);
}
"#;

const HEAP_MIDLET: &str = r#"
package sample;
import javax.microedition.midlet.MIDlet;

public class HeapMidlet extends MIDlet {
    public HeapMidlet() { super(); }
    public void startApp() {}
    protected void pauseApp() {}
    public void destroyApp(boolean unconditional) {}

    // Allocate `n` short-lived objects; none remain referenced. GC at safe
    // points must reclaim them so this fits in a tiny heap.
    public static int allocMany(int n) {
        int sink = 0;
        for (int i = 0; i < n; i++) {
            Object o = new Object();
            if (o == null) { sink++; }   // never; keeps `o` live this iteration
        }
        return n + sink;
    }

    // Retain references -> exceed heap -> OutOfMemoryError; catchable.
    public static int oomCaught() {
        try {
            Object[] big = new Object[1000000];
            big[0] = new Object();
            return -1;
        } catch (OutOfMemoryError e) {
            return 42;
        }
    }

    // Retain references -> exceed heap -> uncaught OutOfMemoryError (not crash).
    public static int oomUncaught() {
        Object[] keep = new Object[1000000];
        keep[0] = new Object();
        return -1;
    }
}
"#;

const CAP: usize = 512;

#[test]
fn midlet_alloc_many_gc_reclaims_and_oom_process_survives() {
    let Some(jar) = compile_heap_midlet() else {
        eprintln!("javac unavailable; skipping MIDlet heap/GC acceptance test");
        return;
    };

    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    loader.set_application_jar_source(jar);
    let mut vm = Vm::new(&mut loader);
    native::register_minimal_natives(&mut vm);

    let obj = vm.new_object("sample/HeapMidlet").unwrap();
    vm.invoke_virtual(
        "sample/HeapMidlet",
        "<init>",
        "()V",
        obj.clone(),
        vec![],
        InvokeKindKind::Special,
    )
    .unwrap();

    // per-instance arena, configurable cap.
    vm.set_heap_capacity(CAP);
    assert_eq!(vm.heap_capacity(), CAP);

    // --- GC reclaims unreferenced objects under a tiny heap ---
    let n = 20_000i32;
    let got = vm
        .invoke_static(
            "sample/HeapMidlet",
            "allocMany",
            "(I)I",
            vec![Value::Int(n)],
        )
        .unwrap();
    assert_eq!(got.as_int().unwrap(), n);
    // GC actually ran and reclaimed; live stays bounded by cap, not n.
    assert!(vm.heap().gc_count() > 0, "mark-sweep should have run");
    assert!(
        vm.heap().live() < CAP,
        "live {} >= cap {CAP}",
        vm.heap().live()
    );
    assert!(vm.heap().swept_total() > 0);

    // process still alive after lots of GC; can still run more code.
    vm.collect_garbage();
    assert!(vm.heap().live() < CAP);

    // --- exceeding cap throws java/lang/OutOfMemoryError, caught in Java ---
    let caught = vm
        .invoke_static("sample/HeapMidlet", "oomCaught", "()I", vec![])
        .unwrap();
    assert_eq!(caught.as_int().unwrap(), 42);

    // --- exceeding cap uncaught -> InterpError::UncaughtException, no crash ---
    let err = vm
        .invoke_static("sample/HeapMidlet", "oomUncaught", "()I", vec![])
        .unwrap_err();
    match err {
        ferrume_jvm::interpreter::InterpError::UncaughtException { class, .. } => {
            assert_eq!(class, "java/lang/OutOfMemoryError");
        }
        other => panic!("expected UncaughtException OOM, got {other:?}"),
    }

    // FerruME process (this test) is still alive; VM usable again.
    assert!(vm.heap().live() <= vm.heap_capacity());
}

fn compile_heap_midlet() -> Option<AppJar> {
    let version = Command::new("javac").arg("-version").output().ok()?;
    if !version.status.success() {
        return None;
    }
    let tmp = std::env::temp_dir().join(format!("ferrume-heap-gc-{}", std::process::id()));
    let src = tmp.join("src");
    let out = tmp.join("classes");
    std::fs::create_dir_all(src.join("javax/microedition/midlet")).ok()?;
    std::fs::create_dir_all(src.join("sample")).ok()?;
    std::fs::create_dir_all(&out).ok()?;
    std::fs::write(
        src.join("javax/microedition/midlet/MIDlet.java"),
        MIDLET_STUB,
    )
    .ok()?;
    std::fs::write(src.join("sample/HeapMidlet.java"), HEAP_MIDLET).ok()?;

    let status = Command::new("javac")
        .arg("-source")
        .arg("8")
        .arg("-target")
        .arg("8")
        .arg("-nowarn")
        .arg("-d")
        .arg(&out)
        .arg(src.join("javax/microedition/midlet/MIDlet.java"))
        .arg(src.join("sample/HeapMidlet.java"))
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    let _ = std::fs::remove_dir_all(out.join("javax"));
    AppJar::from_dir(&out).ok()
}
