//! Issue #9: real Java sleep/wait deadlines, cooperative slices, and manager pause.

use ferrume_jvm::classloader::{ClassLoader, SystemClassLib};
use ferrume_jvm::interpreter::{HeapEntry, InvokeKindKind, ThreadStatus, Value, Vm};

fn loader() -> ClassLoader {
    let hex: Vec<_> = include_str!("green_clock.hex.txt")
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    assert!(hex.len().is_multiple_of(2));
    let bytes = hex
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16).unwrap();
            let low = (pair[1] as char).to_digit(16).unwrap();
            ((high << 4) | low) as u8
        })
        .collect();
    let mut lib = SystemClassLib::bundled();
    lib.insert("GreenClockWorker", bytes);
    ClassLoader::new(lib)
}

fn start(vm: &mut Vm<'_>, role: i32, delay: i64) -> Value {
    let thread = vm.new_object("GreenClockWorker").unwrap();
    if vm.statics()["GreenClockWorker"]["LOCK"] == Value::Null {
        vm.invoke_static("GreenClockWorker", "init", "()V", vec![])
            .unwrap();
    }
    vm.invoke_virtual(
        "GreenClockWorker",
        "<init>",
        "(IJ)V",
        thread.clone(),
        vec![Value::Int(role), Value::Long(delay)],
        InvokeKindKind::Special,
    )
    .unwrap();
    vm.invoke_virtual(
        "java/lang/Thread",
        "start",
        "()V",
        thread.clone(),
        vec![],
        InvokeKindKind::Virtual,
    )
    .unwrap();
    thread
}

fn field(vm: &Vm<'_>, object: &Value, name: &str) -> Value {
    let Value::Reference(reference) = object else {
        panic!("expected object")
    };
    let Some(HeapEntry::Object(object)) = vm.heap().get(*reference) else {
        panic!("object was collected")
    };
    object.fields[name].clone()
}

fn now(vm: &mut Vm<'_>) -> Value {
    vm.invoke_static("java/lang/System", "currentTimeMillis", "()J", vec![])
        .unwrap()
}

#[test]
fn java_sleep_wakes_in_deadline_order_without_advancing_time() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let slow = start(&mut vm, 0, 25);
    let fast = start(&mut vm, 0, 10);
    assert_eq!(vm.run_scheduler().unwrap(), 2);
    assert_eq!(now(&mut vm), Value::Long(0));
    assert_eq!(vm.statics()["GreenClockWorker"]["trace"], Value::Int(11));
    assert_eq!(
        vm.thread_status(&slow),
        Some(ThreadStatus::Sleeping { until_ms: 25 })
    );
    assert_eq!(
        vm.thread_status(&fast),
        Some(ThreadStatus::Sleeping { until_ms: 10 })
    );
    assert_eq!(vm.next_wake_deadline(), Some(10));
    vm.advance_virtual_time(10);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &fast, "after"), Value::Long(10));
    assert_eq!(vm.thread_status(&fast), Some(ThreadStatus::Terminated));
    assert_eq!(vm.statics()["GreenClockWorker"]["trace"], Value::Int(112));
    vm.advance_virtual_time(14);
    assert_eq!(vm.run_scheduler().unwrap(), 0);
    vm.advance_virtual_time(1);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &slow, "after"), Value::Long(25));
    assert_eq!(vm.statics()["GreenClockWorker"]["trace"], Value::Int(1122));
    assert_eq!(vm.next_wake_deadline(), None);
}

#[test]
fn manager_pause_freezes_sleep_deadline_game_time_and_execution() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let sleeper = start(&mut vm, 0, 25);
    vm.run_scheduler().unwrap();
    vm.advance_virtual_time(10);
    vm.pause();
    assert_eq!(vm.advance_virtual_time(100_000), 0);
    assert_eq!(vm.run_scheduler_slice(20).unwrap(), 0);
    assert_eq!(now(&mut vm), Value::Long(10));
    assert_eq!(
        vm.thread_status(&sleeper),
        Some(ThreadStatus::Sleeping { until_ms: 25 })
    );
    vm.resume();
    vm.advance_virtual_time(14);
    assert_eq!(vm.run_scheduler().unwrap(), 0);
    vm.advance_virtual_time(1);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &sleeper, "after"), Value::Long(25));
    assert_eq!(vm.thread_status(&sleeper), Some(ThreadStatus::Terminated));
}

#[test]
fn pause_before_first_turn_keeps_worker_unexecuted() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let worker = start(&mut vm, 0, 0);
    vm.pause();
    assert_eq!(vm.run_scheduler().unwrap(), 0);
    assert_eq!(vm.statics()["GreenClockWorker"]["trace"], Value::Int(0));
    assert_eq!(vm.thread_status(&worker), Some(ThreadStatus::Runnable));
    vm.resume();
    vm.run_scheduler().unwrap();
    assert_eq!(vm.thread_status(&worker), Some(ThreadStatus::Terminated));
    assert_eq!(now(&mut vm), Value::Long(0));
}

#[test]
fn timed_wait_rounds_nanos_up_and_reacquires_monitor() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let waiter = start(&mut vm, 1, 5);
    let Value::Reference(reference) = &waiter else {
        unreachable!()
    };
    let Some(HeapEntry::Object(object)) = vm.heap_mut().get_mut(*reference) else {
        unreachable!()
    };
    object.fields.insert("nanos".into(), Value::Int(1));
    vm.run_scheduler().unwrap();
    assert_eq!(vm.next_wake_deadline(), Some(6));
    assert!(vm.monitors().is_empty());
    vm.advance_virtual_time(5);
    assert_eq!(vm.run_scheduler().unwrap(), 0);
    vm.advance_virtual_time(1);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &waiter, "after"), Value::Long(6));
    assert_eq!(vm.thread_status(&waiter), Some(ThreadStatus::Terminated));
    assert!(vm.monitors().is_empty());
}

#[test]
fn indefinite_wait_needs_notification_even_after_virtual_time_advances() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let waiter = start(&mut vm, 1, 0);
    vm.run_scheduler().unwrap();
    vm.advance_virtual_time(100_000);
    assert_eq!(vm.run_scheduler().unwrap(), 0);
    assert_eq!(vm.next_wake_deadline(), None);
    start(&mut vm, 2, 0);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &waiter, "after"), Value::Long(100_000));
    assert_eq!(vm.thread_status(&waiter), Some(ThreadStatus::Terminated));
    assert!(vm.monitors().is_empty());
}

#[test]
fn sleep_keeps_monitor_owned_until_sleeper_finishes() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let sleeper = start(&mut vm, 3, 25);
    let contender = start(&mut vm, 2, 0);
    vm.run_scheduler().unwrap();
    assert!(matches!(
        vm.thread_status(&contender),
        Some(ThreadStatus::Blocked { .. })
    ));
    assert!(!vm.monitors().is_empty());
    assert_eq!(vm.statics()["GreenClockWorker"]["stage"], Value::Int(0));
    vm.advance_virtual_time(25);
    vm.run_scheduler().unwrap();
    assert_eq!(vm.thread_status(&sleeper), Some(ThreadStatus::Terminated));
    assert_eq!(vm.thread_status(&contender), Some(ThreadStatus::Terminated));
    assert_eq!(vm.statics()["GreenClockWorker"]["stage"], Value::Int(3));
    assert!(vm.monitors().is_empty());
}

#[test]
fn bounded_slices_switch_busy_java_threads_at_instruction_boundaries() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let first = start(&mut vm, 4, 0);
    let second = start(&mut vm, 4, 0);
    assert_eq!(vm.run_scheduler_slice(0).unwrap(), 0);
    assert_eq!(vm.run_scheduler_slice(1).unwrap(), 1);
    assert!(field(&vm, &first, "progress").as_int().unwrap() > 0);
    assert_eq!(field(&vm, &second, "progress"), Value::Int(0));
    assert_eq!(vm.run_scheduler_slice(1).unwrap(), 1);
    assert!(field(&vm, &second, "progress").as_int().unwrap() > 0);
    vm.pause();
    let progress = field(&vm, &first, "progress");
    assert_eq!(vm.run_scheduler_slice(10).unwrap(), 0);
    assert_eq!(field(&vm, &first, "progress"), progress);
    vm.resume();
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &first, "progress"), Value::Int(10_000));
    assert_eq!(field(&vm, &second, "progress"), Value::Int(10_000));
    assert_eq!(now(&mut vm), Value::Long(0));
}

fn native_pause(
    vm: &mut Vm<'_>,
    _: &[Value],
) -> Result<Value, ferrume_jvm::interpreter::InterpError> {
    vm.pause();
    Ok(Value::Null)
}

#[test]
fn pause_request_saves_frames_before_next_java_instruction() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    vm.register_native("GreenClockWorker", "pauseInstance", "()V", native_pause);
    let worker = start(&mut vm, 5, 0);
    assert_eq!(vm.run_scheduler().unwrap(), 1);
    assert!(vm.is_paused());
    assert_eq!(vm.statics()["GreenClockWorker"]["stage"], Value::Int(1));
    assert_eq!(vm.run_scheduler().unwrap(), 0);
    vm.resume();
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenClockWorker"]["stage"], Value::Int(2));
    assert_eq!(vm.thread_status(&worker), Some(ThreadStatus::Terminated));
}

#[test]
fn java_can_start_runnable_child_without_recursive_dispatch() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    start(&mut vm, 6, 15);
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenClockWorker"]["stage"], Value::Int(3));
    assert_eq!(vm.statics()["GreenClockWorker"]["trace"], Value::Int(1));
    assert_eq!(vm.next_wake_deadline(), Some(15));
    vm.advance_virtual_time(15);
    vm.run_scheduler().unwrap();
    assert_eq!(vm.statics()["GreenClockWorker"]["trace"], Value::Int(12));
}

#[test]
fn native_java_callback_preserves_caller_frames_across_yield() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let worker = start(&mut vm, 7, 0);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &worker, "progress"), Value::Int(42));
    assert_eq!(vm.statics()["GreenClockWorker"]["errors"], Value::Int(0));
    assert_eq!(vm.thread_status(&worker), Some(ThreadStatus::Terminated));
}

#[test]
fn java_caller_catches_exception_propagated_through_native_callback() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let worker = start(&mut vm, 9, 0);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &worker, "progress"), Value::Int(42));
    assert_eq!(vm.statics()["GreenClockWorker"]["errors"], Value::Int(0));
    assert_eq!(vm.thread_status(&worker), Some(ThreadStatus::Terminated));
}

fn native_collect(
    vm: &mut Vm<'_>,
    args: &[Value],
) -> Result<Value, ferrume_jvm::interpreter::InterpError> {
    let Value::Reference(reference) = args[0] else {
        panic!("expected native argument")
    };
    vm.collect_garbage();
    assert!(
        vm.heap().get(reference).is_some(),
        "native argument was collected"
    );
    Ok(Value::Int(42))
}

#[test]
fn gc_keeps_objects_referenced_only_by_active_native_arguments() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    vm.register_native(
        "GreenClockWorker",
        "collectNative",
        "(Ljava/lang/Object;)I",
        native_collect,
    );
    let worker = start(&mut vm, 10, 0);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &worker, "progress"), Value::Int(42));
    assert_eq!(vm.thread_status(&worker), Some(ThreadStatus::Terminated));
}

#[test]
fn gc_keeps_objects_referenced_only_by_suspended_java_locals() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let worker = start(&mut vm, 8, 0);
    vm.run_scheduler_slice(1).unwrap();
    start(&mut vm, 4, 0);
    vm.collect_garbage();
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &worker, "progress"), Value::Int(42));
}

#[test]
fn instances_keep_independent_sleep_deadlines_and_pause_state() {
    let mut first_loader = loader();
    let mut second_loader = loader();
    let mut first = Vm::new(&mut first_loader);
    let mut second = Vm::new(&mut second_loader);
    let first_worker = start(&mut first, 0, 10);
    let second_worker = start(&mut second, 0, 10);
    first.run_scheduler().unwrap();
    second.run_scheduler().unwrap();
    first.pause();
    first.advance_virtual_time(10);
    second.advance_virtual_time(10);
    second.run_scheduler().unwrap();
    assert_eq!(now(&mut first), Value::Long(0));
    assert_eq!(now(&mut second), Value::Long(10));
    assert_eq!(
        first.thread_status(&first_worker),
        Some(ThreadStatus::Sleeping { until_ms: 10 })
    );
    assert_eq!(
        second.thread_status(&second_worker),
        Some(ThreadStatus::Terminated)
    );
}

#[test]
fn saturated_clock_and_deadline_never_wrap() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    vm.advance_virtual_time(u64::MAX - 5);
    let worker = start(&mut vm, 0, 10);
    vm.run_scheduler().unwrap();
    assert_eq!(vm.next_wake_deadline(), Some(u64::MAX));
    assert_eq!(vm.advance_virtual_time(100), 5);
    assert_eq!(now(&mut vm), Value::Long(i64::MAX));
    vm.run_scheduler().unwrap();
    assert_eq!(vm.thread_status(&worker), Some(ThreadStatus::Terminated));
}

#[test]
fn expired_wait_stays_blocked_until_monitor_owner_releases() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    let waiter = start(&mut vm, 1, 5);
    let owner = start(&mut vm, 3, 10);
    vm.run_scheduler().unwrap();
    vm.advance_virtual_time(5);
    assert_eq!(vm.run_scheduler().unwrap(), 0);
    assert!(matches!(
        vm.thread_status(&waiter),
        Some(ThreadStatus::Blocked { .. })
    ));
    assert_eq!(field(&vm, &waiter, "after"), Value::Long(0));
    vm.advance_virtual_time(5);
    vm.run_scheduler().unwrap();
    assert_eq!(field(&vm, &waiter, "after"), Value::Long(10));
    assert_eq!(vm.thread_status(&owner), Some(ThreadStatus::Terminated));
    assert_eq!(vm.thread_status(&waiter), Some(ThreadStatus::Terminated));
    assert!(vm.monitors().is_empty());
}

#[test]
fn java_date_reads_the_same_paused_instance_clock() {
    let mut loader = loader();
    let mut vm = Vm::new(&mut loader);
    vm.advance_virtual_time(37);
    vm.pause();
    vm.advance_virtual_time(1_000);
    let date = vm.new_object("java/util/Date").unwrap();
    vm.invoke_virtual(
        "java/util/Date",
        "<init>",
        "()V",
        date.clone(),
        vec![],
        InvokeKindKind::Special,
    )
    .unwrap();
    let time = vm
        .invoke_virtual(
            "java/util/Date",
            "getTime",
            "()J",
            date,
            vec![],
            InvokeKindKind::Virtual,
        )
        .unwrap();
    assert_eq!(time, Value::Long(37));
    assert_eq!(now(&mut vm), Value::Long(37));
}
