use Value::Int;
use ferrume_jvm::classloader::ClassLoader;
use ferrume_jvm::interpreter::{ArrayKind, HeapEntry, InvokeKindKind, Value, Vm};
use ferrume_midp::rms;
const RS: &str = "javax/microedition/rms/RecordStore";

#[test]
fn live_cursor_tracks_writes_and_moves_backwards() {
    let mut loader = ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    rms::register(&mut vm, None).unwrap();
    let name = Value::Reference(vm.heap_mut().alloc_string("scores".into()).unwrap());
    let store = vm
        .invoke_static(
            RS,
            "openRecordStore",
            "(Ljava/lang/String;Z)Ljavax/microedition/rms/RecordStore;",
            vec![name, Int(1)],
        )
        .unwrap();
    let cursor=vm.invoke_virtual(RS,"enumerateRecords","(Ljavax/microedition/rms/RecordFilter;Ljavax/microedition/rms/RecordComparator;Z)Ljavax/microedition/rms/RecordEnumeration;",store.clone(),vec![Value::Null,Value::Null,Int(1)],InvokeKindKind::Virtual).unwrap();
    for _ in 0..2 {
        vm.invoke_virtual(
            RS,
            "addRecord",
            "([BII)I",
            store.clone(),
            vec![Value::Null, Int(0), Int(0)],
            InvokeKindKind::Virtual,
        )
        .unwrap();
    }
    for (method, result) in [
        ("numRecords", 2),
        ("previousRecordId", 2),
        ("previousRecordId", 1),
        ("nextRecordId", 2),
    ] {
        assert_eq!(
            vm.invoke_virtual(
                "javax/microedition/rms/RecordEnumeration",
                method,
                "()I",
                cursor.clone(),
                vec![],
                InvokeKindKind::Virtual
            )
            .unwrap(),
            Int(result)
        );
    }
}

#[test]
fn restart_isolated_stores_and_reject_closed_handles() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/stores-{}", std::process::id()));
    for (folder, existing) in [("one", false), ("two", false), ("one", true)] {
        let mut loader = ClassLoader::with_bundled_system_lib();
        let mut vm = Vm::new(&mut loader);
        rms::register(&mut vm, Some(&root.join(folder))).unwrap();
        let name = Value::Reference(vm.heap_mut().alloc_string("../save".into()).unwrap());
        let list = vm
            .invoke_static(RS, "listRecordStores", "()[Ljava/lang/String;", vec![])
            .unwrap();
        assert_eq!(list != Value::Null, existing);
        let store = vm
            .invoke_static(
                RS,
                "openRecordStore",
                "(Ljava/lang/String;Z)Ljavax/microedition/rms/RecordStore;",
                vec![name.clone(), Int((!existing) as i32)],
            )
            .unwrap();
        let data = Value::Reference(
            vm.heap_mut()
                .alloc_array(ArrayKind::Byte, None, vec![Int(2), Int(-1)])
                .unwrap(),
        );
        let mut call = |method: &str, desc: &str, args| {
            vm.invoke_virtual(
                RS,
                method,
                desc,
                store.clone(),
                args,
                InvokeKindKind::Virtual,
            )
        };
        if !existing {
            for id in 1..=2 {
                assert_eq!(
                    call("addRecord", "([BII)I", vec![data.clone(), Int(0), Int(2)]).unwrap(),
                    Int(id)
                );
            }
            call("deleteRecord", "(I)V", vec![Int(1)]).unwrap();
            call("setRecord", "(I[BII)V", vec![Int(2), data, Int(1), Int(1)]).unwrap();
            continue; // Simulate VM termination without closing the store.
        }
        assert_eq!(call("getNextRecordID", "()I", vec![]).unwrap(), Int(3));
        assert_eq!(call("getVersion", "()I", vec![]).unwrap(), Int(4));
        let missing = call("getRecord", "(I)[B", vec![Int(1)]).unwrap_err();
        let result = call("getRecord", "(I)[B", vec![Int(2)]).unwrap();
        call("closeRecordStore", "()V", vec![]).unwrap();
        assert!(call("getNumRecords", "()I", vec![]).is_err());
        let ferrume_jvm::interpreter::InterpError::Java(exception) = missing else {
            panic!("expected Java exception")
        };
        assert!(vm.is_instance_of(&exception, "javax/microedition/rms/RecordStoreException"));
        let Some(HeapEntry::Array(array)) = vm.heap().get(result.as_reference().unwrap().unwrap())
        else {
            panic!()
        };
        assert_eq!(array.elements, [Int(-1)]);
        vm.invoke_static(RS, "deleteRecordStore", "(Ljava/lang/String;)V", vec![name])
            .unwrap();
    }
    std::fs::remove_dir_all(root).unwrap();
}
