use ferrume_jvm::classloader::{ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::{InterpError, InvokeKindKind, ThreadStatus, Value, Vm};

const GREEN_WORKER_HEX: &str = include_str!("green_worker.hex.txt");
const GREEN_MONITOR_HEX: &str = include_str!("green_monitor.hex.txt");

fn hex_decode(hex: &str) -> Vec<u8> {
    let bytes: Vec<u8> = hex
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    assert!(bytes.len().is_multiple_of(2));
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16).unwrap();
            let low = (pair[1] as char).to_digit(16).unwrap();
            ((high << 4) | low) as u8
        })
        .collect()
}

fn worker_loader() -> ClassLoader {
    let mut lib = SystemClassLib::bundled();
    let bytes = hex_decode(GREEN_WORKER_HEX);
    lib.insert("GreenWorker", bytes);
    ClassLoader::new(lib)
}

fn monitor_loader() -> ClassLoader {
    let mut lib = SystemClassLib::bundled();
    lib.insert("GreenMonitorWorker", hex_decode(GREEN_MONITOR_HEX));
    ClassLoader::new(lib)
}

fn start(vm: &mut Vm<'_>, thread: Value, role: Option<i32>) {
    if vm.statics()["GreenMonitorWorker"]["LOCK"] == Value::Null {
        vm.invoke_static("GreenMonitorWorker", "init", "()V", vec![])
            .unwrap();
    }
    let descriptor = if role.is_some() { "(I)V" } else { "()V" };
    let args = role.map_or_else(Vec::new, |role| vec![Value::Int(role)]);
    vm.invoke_virtual(
        "GreenMonitorWorker",
        "<init>",
        descriptor,
        thread.clone(),
        args,
        ferrume_jvm::interpreter::InvokeKindKind::Special,
    )
    .unwrap();
    vm.invoke_virtual(
        "java/lang/Thread",
        "start",
        "()V",
        thread,
        vec![],
        ferrume_jvm::interpreter::InvokeKindKind::Virtual,
    )
    .unwrap();
}

#[test]
fn thread_start_runs_as_green_thread_and_terminates() {
    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    let mut vm = Vm::new(&mut loader);
    let thread = vm.new_object("java/lang/Thread").unwrap();
    vm.invoke_virtual(
        "java/lang/Thread",
        "<init>",
        "()V",
        thread.clone(),
        vec![],
        ferrume_jvm::interpreter::InvokeKindKind::Special,
    )
    .unwrap();
    vm.invoke_virtual(
        "java/lang/Thread",
        "start",
        "()V",
        thread.clone(),
        vec![],
        ferrume_jvm::interpreter::InvokeKindKind::Virtual,
    )
    .unwrap();
    assert_eq!(vm.thread_status(&thread), Some(ThreadStatus::Runnable));
    assert_eq!(vm.run_scheduler().unwrap(), 1);
    assert_eq!(vm.thread_status(&thread), Some(ThreadStatus::Terminated));
}

#[test]
fn two_java_threads_take_turns_at_yield_safe_point() {
    let mut loader = worker_loader();
    let mut vm = Vm::new(&mut loader);
    let first = vm.new_object("GreenWorker").unwrap();
    let second = vm.new_object("GreenWorker").unwrap();
    for thread in [&first, &second] {
        vm.invoke_virtual(
            "java/lang/Thread",
            "<init>",
            "()V",
            thread.clone(),
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Special,
        )
        .unwrap();
        vm.invoke_virtual(
            "java/lang/Thread",
            "start",
            "()V",
            thread.clone(),
            vec![],
            ferrume_jvm::interpreter::InvokeKindKind::Virtual,
        )
        .unwrap();
    }
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenWorker"]["trace"], Value::Int(1122));
}

#[test]
fn thread_sleep_uses_instance_clock_and_pause_freezes_it() {
    let mut loader = ClassLoader::new(SystemClassLib::bundled());
    let mut vm = Vm::new(&mut loader);
    assert_eq!(vm.virtual_time_millis(), 0);
    vm.invoke_static("java/lang/Thread", "sleep", "(J)V", vec![Value::Long(25)])
        .unwrap();
    assert_eq!(vm.virtual_time_millis(), 25);
    vm.pause();
    vm.invoke_static("java/lang/Thread", "sleep", "(J)V", vec![Value::Long(100)])
        .unwrap();
    assert_eq!(vm.virtual_time_millis(), 25);
    vm.resume();
    vm.advance_virtual_time(75);
    assert_eq!(vm.virtual_time_millis(), 100);
}

#[test]
fn synchronized_monitor_serializes_two_green_threads() {
    let mut loader = monitor_loader();
    let mut vm = Vm::new(&mut loader);
    let first = vm.new_object("GreenMonitorWorker").unwrap();
    let second = vm.new_object("GreenMonitorWorker").unwrap();
    start(&mut vm, first.clone(), None);
    start(&mut vm, second.clone(), None);
    vm.run_scheduler().unwrap();
    assert_eq!(
        vm.statics()["GreenMonitorWorker"]["trace"],
        Value::Int(1212)
    );
    assert_eq!(vm.thread_status(&first), Some(ThreadStatus::Terminated));
    assert_eq!(vm.thread_status(&second), Some(ThreadStatus::Terminated));
    assert!(vm.monitors().is_empty());
}

#[test]
fn wait_notify_releases_and_reacquires_monitor() {
    let mut loader = monitor_loader();
    let mut vm = Vm::new(&mut loader);
    let waiter = vm.new_object("GreenMonitorWorker").unwrap();
    let notifier = vm.new_object("GreenMonitorWorker").unwrap();
    start(&mut vm, waiter.clone(), Some(1));
    start(&mut vm, notifier.clone(), Some(2));
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenMonitorWorker"]["stage"], Value::Int(3));
    assert_eq!(vm.statics()["GreenMonitorWorker"]["errors"], Value::Int(0));
    assert_eq!(vm.thread_status(&waiter), Some(ThreadStatus::Terminated));
    assert_eq!(vm.thread_status(&notifier), Some(ThreadStatus::Terminated));
    assert!(vm.monitors().is_empty());
}

#[test]
fn synchronized_methods_serialize_instance_and_class_monitors() {
    for roles in [[3, 3], [4, 4], [10, 3]] {
        let mut loader = monitor_loader();
        let mut vm = Vm::new(&mut loader);
        for role in roles {
            let thread = vm.new_object("GreenMonitorWorker").unwrap();
            start(&mut vm, thread, Some(role));
        }
        vm.run_scheduler().unwrap();
        assert_eq!(
            vm.statics()["GreenMonitorWorker"]["trace"],
            Value::Int(1212)
        );
        assert!(vm.monitors().is_empty());
    }
}

#[test]
fn notify_wakes_one_and_notify_all_wakes_remaining_waiters() {
    let mut loader = monitor_loader();
    let mut vm = Vm::new(&mut loader);
    let first = vm.new_object("GreenMonitorWorker").unwrap();
    let second = vm.new_object("GreenMonitorWorker").unwrap();
    start(&mut vm, first.clone(), Some(5));
    start(&mut vm, second.clone(), Some(5));
    let notifier = vm.new_object("GreenMonitorWorker").unwrap();
    start(&mut vm, notifier, Some(6));
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenMonitorWorker"]["stage"], Value::Int(2));
    assert_eq!(vm.statics()["GreenMonitorWorker"]["woke"], Value::Int(1));
    assert!(matches!(
        vm.thread_status(&second),
        Some(ThreadStatus::Waiting { .. })
    ));
    vm.collect_garbage();
    let notifier = vm.new_object("GreenMonitorWorker").unwrap();
    start(&mut vm, notifier, Some(7));
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenMonitorWorker"]["woke"], Value::Int(2));
    assert_eq!(vm.thread_status(&second), Some(ThreadStatus::Terminated));
    assert!(vm.monitors().is_empty());
}

#[test]
fn wait_and_notify_require_current_thread_to_own_monitor() {
    let mut loader = monitor_loader();
    let mut vm = Vm::new(&mut loader);
    let holder = vm.new_object("GreenMonitorWorker").unwrap();
    let intruder = vm.new_object("GreenMonitorWorker").unwrap();
    start(&mut vm, holder, None);
    start(&mut vm, intruder, Some(8));
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenMonitorWorker"]["errors"], Value::Int(3));
    assert!(vm.monitors().is_empty());
}

#[test]
fn uncaught_exception_terminates_worker_and_releases_monitor() {
    let mut loader = monitor_loader();
    let mut vm = Vm::new(&mut loader);
    let failed = vm.new_object("GreenMonitorWorker").unwrap();
    let other = vm.new_object("GreenMonitorWorker").unwrap();
    start(&mut vm, failed.clone(), Some(9));
    start(&mut vm, other.clone(), Some(3));
    assert!(matches!(
        vm.run_scheduler(),
        Err(InterpError::UncaughtException { .. })
    ));
    assert_eq!(vm.thread_status(&failed), Some(ThreadStatus::Terminated));
    assert!(vm.frames().is_empty());
    assert!(vm.monitors().is_empty());
    vm.run_scheduler().unwrap();
    assert_eq!(vm.thread_status(&other), Some(ThreadStatus::Terminated));
    assert_eq!(vm.statics()["GreenMonitorWorker"]["trace"], Value::Int(12));
}

#[test]
fn runnable_target_survives_yield_and_host_keeps_current_thread() {
    let mut loader = worker_loader();
    let mut vm = Vm::new(&mut loader);
    let main = vm
        .invoke_static(
            "java/lang/Thread",
            "currentThread",
            "()Ljava/lang/Thread;",
            vec![],
        )
        .unwrap();
    for _ in 0..2 {
        let target = vm.new_object("GreenWorker").unwrap();
        let thread = vm.new_object("java/lang/Thread").unwrap();
        vm.invoke_virtual(
            "java/lang/Thread",
            "<init>",
            "(Ljava/lang/Runnable;)V",
            thread.clone(),
            vec![target],
            InvokeKindKind::Special,
        )
        .unwrap();
        vm.invoke_virtual(
            "java/lang/Thread",
            "start",
            "()V",
            thread,
            vec![],
            InvokeKindKind::Virtual,
        )
        .unwrap();
    }
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenWorker"]["trace"], Value::Int(1122));
    let current = vm
        .invoke_static(
            "java/lang/Thread",
            "currentThread",
            "()Ljava/lang/Thread;",
            vec![],
        )
        .unwrap();
    assert_eq!(current, main);
    assert_eq!(
        vm.invoke_static("java/lang/Thread", "activeCount", "()I", vec![])
            .unwrap(),
        Value::Int(1)
    );
}
