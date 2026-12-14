//! Vòng lặp dispatch opcode CLDC. Một `step` một instruction trên top frame;
//! `execute` loop. Không đệ quy Rust. Không verifier; operand bounds checked →
//! [`InterpError`], không panic.
//!
//! Issue #6: `athrow` → [`StepError::Java`] lan truyền qua exception table;
//! lỗi VM tự sinh → [`StepError::Vm`] không catch được bằng exception table.

use super::descriptor::{parse_field_type, parse_method_descriptor};
use super::error::InterpError;
use super::frame::{Frame, MonitorKey};
use super::heap::{ArrayKind, HeapEntry, default_value};
use super::opcode as op;
use super::value::{ObjRef, Value};
use super::{InvokeKind, Step, Vm};
use crate::classfile::MemberRef;

/// Kết quả [`Vm::push_call`].
pub(super) enum PushOutcome {
    /// Đã đẩy frame bytecode.
    PushedFrame,
    /// Native chạy xong; trả giá trị (`None` = void) cho caller đẩy.
    Native(Option<Value>),
}

/// `message` field (convention `java.lang.Throwable`), nếu lấy được.
fn exception_message(heap: &super::heap::Heap, o: &super::heap::Object) -> Option<String> {
    match o.fields.get("message")? {
        Value::Reference(r) => match heap.get(*r) {
            Some(HeapEntry::String(s)) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Lỗi một bước dispatch (issue #6).
enum StepError {
    /// Lỗi VM tự sinh (không catch được bằng exception table Java, #6).
    Vm(InterpError),
    /// Exception Java tường minh (`athrow`); lan truyền qua exception table.
    Java(Value),
}

impl From<InterpError> for StepError {
    fn from(e: InterpError) -> Self {
        match e {
            InterpError::Java(exception) => StepError::Java(exception),
            e => StepError::Vm(e),
        }
    }
}

impl Vm<'_> {
    // ------------------------------------------------------------------
    // execute loop
    // ------------------------------------------------------------------

    /// Bound each outer dispatch, including Java reentered through native calls.
    /// Disabled by default. Checks run between instructions, never inside native code.
    pub fn set_execution_timeout(&mut self, timeout: std::time::Duration) {
        self.execution_timeout = Some(timeout);
    }

    /// Chạy đến frame arena rỗng. Trả giá trị `*return` của frame khởi tạo.
    pub(super) fn execute(&mut self) -> Result<Option<Value>, InterpError> {
        self.execute_until(0)
    }

    /// A native callback executes only its own Java frames, preserving its caller.
    /// Native callbacks may reenter Java without executing or consuming the caller.
    pub(super) fn execute_until(
        &mut self,
        base_depth: usize,
    ) -> Result<Option<Value>, InterpError> {
        let outer = self.execution_started.is_none();
        if outer && self.execution_timeout.is_some() {
            self.execution_started = Some(std::time::Instant::now());
        }
        let result = self.execute_inner(base_depth);
        if outer {
            self.execution_started = None;
        }
        match result {
            Ok(value) => Ok(value),
            Err(error) => {
                self.unwind_release(base_depth);
                Err(error)
            }
        }
    }

    fn propagate_exception(&self, exception: &Value, base_depth: usize) -> InterpError {
        if base_depth == 0 {
            self.uncaught_exception(exception)
        } else {
            InterpError::Java(exception.clone())
        }
    }

    /// Execute one cooperative turn. A native yield/block request leaves frames
    /// intact so scheduler can save them under current Java thread.
    pub(super) fn execute_slice(&mut self) -> Result<bool, InterpError> {
        self.turn_instructions_left = 1024;
        self.execute()?;
        Ok(self.frames.is_empty())
    }

    fn execute_inner(&mut self, base_depth: usize) -> Result<Option<Value>, InterpError> {
        let mut top_return = None;
        let limit = self.execution_started.zip(self.execution_timeout);
        let mut tick = 0u8;
        while self.frames.len() > base_depth {
            // Sample every 256 instructions to avoid a clock read on every step.
            if let Some((start, timeout)) = limit {
                if tick == 0 && start.elapsed() >= timeout {
                    return Err(InterpError::ExecutionTimeout);
                }
                tick = tick.wrapping_add(1);
            }
            let pending_monitor = self.frames.last().and_then(|frame| {
                if !frame.monitor_acquired {
                    frame.monitor.clone()
                } else {
                    None
                }
            });
            if let Some(key) = pending_monitor {
                if self.acquire(&key) {
                    if let Some(frame) = self.frames.last_mut() {
                        frame.monitor_acquired = true;
                    }
                } else {
                    self.scheduler_request = Some(super::scheduler::SchedulerRequest::Block {
                        monitor: key,
                        depth: 1,
                        acquire_on_wake: true,
                    });
                    break;
                }
            }
            // **Điểm an toàn GC** (issue #8): giữa instruction; mọi giá trị heap
            // đã nằm trong frame (operand stack/locals)/static/... Không GC trong step.
            self.safe_point();
            match self.step(base_depth) {
                Ok(Step::Continue) => {}
                Ok(Step::Return(v)) => {
                    if self.frames.len() == base_depth {
                        top_return = v;
                    }
                }
                // Issue #7: VM-created `ArithmeticException`, `ArrayIndexOutOfBoundsException`,
                // `ArrayStoreException`, `ClassCastException`, `NegativeArraySizeException`,
                // `NullPointerException`, `IllegalMonitorStateException`, and `athrow null`
                // are converted below and matched against the exception table. Unsupported
                // opcodes, malformed bytecode, stack underflow/overflow, resolution/type/loader
                // errors and `InterpError::Exit` remain VM `InterpError`s. `InterpError::Java`
                // is routed directly to `StepError::Java`; native classlib exceptions use it.
                // Issue #8: hết heap → `java/lang/OutOfMemoryError`. Điểm an toàn:
                // chạy GC một lần; vẫn thiếu → object OOM **dự trữ** qua exception table.
                Err(StepError::Vm(InterpError::OutOfMemory)) => {
                    self.collect_garbage();
                    let exception = self.oom_value();
                    if !self.unwind_to_handler(&exception, base_depth) {
                        return Err(self.propagate_exception(&exception, base_depth));
                    }
                }
                Err(StepError::Vm(e)) => {
                    if let Some((class, message)) = Self::vm_exception(&e) {
                        let exception = self.new_java_exception(class, message);
                        if !self.unwind_to_handler(&exception, base_depth) {
                            return Err(self.propagate_exception(&exception, base_depth));
                        }
                    } else {
                        return Err(e);
                    }
                }
                // Exception Java (`athrow`): lan truyền qua exception table
                // từng frame, match class hierarchy; không frame nào có handler
                // → UncaughtException (không sập tiến trình).
                Err(StepError::Java(exception)) => {
                    if !self.unwind_to_handler(&exception, base_depth) {
                        return Err(self.propagate_exception(&exception, base_depth));
                    }
                }
            }
            if self.scheduler_mode && base_depth == 0 {
                self.turn_instructions_left = self.turn_instructions_left.saturating_sub(1);
                if self.scheduler_request.is_some()
                    || self.turn_instructions_left == 0
                    || self.is_paused()
                {
                    break;
                }
            }
        }
        Ok(top_return)
    }

    /// VM-created errors that have a corresponding bundled CLDC exception class.
    /// `None` remains `InterpError`; native classlib `InterpError::Java` bypasses this.
    fn vm_exception(e: &InterpError) -> Option<(&'static str, Option<String>)> {
        match e {
            InterpError::NullReference { pc } => Some((
                "java/lang/NullPointerException",
                Some(format!("null reference at pc {pc}")),
            )),
            InterpError::Arithmetic { message } => {
                Some(("java/lang/ArithmeticException", Some(message.clone())))
            }
            InterpError::ArrayIndexOutOfBounds { index, length } => Some((
                "java/lang/ArrayIndexOutOfBoundsException",
                Some(format!("index {index} out of bounds for length {length}")),
            )),
            InterpError::NegativeArraySize { size } => Some((
                "java/lang/NegativeArraySizeException",
                Some(format!("negative array size {size}")),
            )),
            InterpError::ArrayStore { message } => {
                Some(("java/lang/ArrayStoreException", Some(message.clone())))
            }
            InterpError::ClassCast { message } => {
                Some(("java/lang/ClassCastException", Some(message.clone())))
            }
            InterpError::Monitor { message } => Some((
                "java/lang/IllegalMonitorStateException",
                Some(message.clone()),
            )),
            _ => None,
        }
    }

    /// Lan truyền exception Java (`athrow`, issue #6) qua frame arena.
    ///
    /// Frame hiện tại trước: match exception table (JVMS §4.7.3, order, pc
    /// `start_pc <= pc < end_pc`, catch_type 0 = any hoặc class và subclass đã
    /// load); handler → clear operand stack, push exception, set pc, giữ frame
    /// và monitor. Không khớp → pop frame (release monitor), thử caller. Trả
    /// `false` nếu hết frame không frame nào có handler.
    fn unwind_to_handler(&mut self, exception: &Value, base_depth: usize) -> bool {
        loop {
            if self.frames.len() <= base_depth {
                return false;
            }
            let Some(frame) = self.frames.last() else {
                return false;
            };
            let pc = frame.current_pc;
            let class_name = frame.class_name.clone();
            if let Some(handler_pc) = self.matching_handler(&class_name, pc, exception) {
                if let Some(frame) = self.frames.last_mut() {
                    frame.operand_stack.clear();
                    frame.operand_stack.push(exception.clone());
                    frame.pc = handler_pc;
                }
                return true;
            }
            let mut frame = self.frames.pop().expect("frames non-empty");
            if frame.monitor_acquired
                && let Some(key) = frame.monitor.take()
            {
                self.release_quiet(&key);
            }
            frame.monitor_acquired = false;
            self.last_frame = Some(frame);
        }
    }

    /// Tìm handler đầu tiên khớp (order exception_table; pc `start <= pc < end`;
    /// catch_type 0 = any; catch class + subtype qua class hierarchy class đã
    /// load được; class catch không load được → không khớp).
    fn matching_handler(
        &mut self,
        class_name: &str,
        pc: usize,
        exception: &Value,
    ) -> Option<usize> {
        let table = self.frames.last()?.exception_table.clone();
        for h in &table {
            if pc < usize::from(h.start_pc) || pc >= usize::from(h.end_pc) {
                continue;
            }
            if h.catch_type == 0 {
                return Some(usize::from(h.handler_pc));
            }
            let Ok(catch_name) = self.class_name_at(class_name, h.catch_type, pc) else {
                continue;
            };
            if self.exception_matches(exception, &catch_name) {
                return Some(usize::from(h.handler_pc));
            }
        }
        None
    }

    /// `exception` instanceof `catch_name` (class hierarchy của class đã load
    /// được; thử nạp catch class; không load được → không khớp).
    fn exception_matches(&mut self, exception: &Value, catch_name: &str) -> bool {
        let catch_name = super::normalize_class(catch_name);
        // thử nạp catch class để match hierarchy (#4); không load được → no match
        let _ = self.ensure_class(&catch_name);
        let Value::Reference(r) = exception else {
            return false;
        };
        match self.heap.get(*r) {
            Some(HeapEntry::Object(o)) => self.is_subclass_of(&o.class_name, &catch_name),
            Some(HeapEntry::String(_)) => self.is_subclass_of("java/lang/String", &catch_name),
            _ => false,
        }
    }

    /// [`InterpError::UncaughtException`] tên class + message (nếu lấy được).
    fn uncaught_exception(&self, exception: &Value) -> InterpError {
        let (class, message) = match exception {
            Value::Reference(r) => match self.heap.get(*r) {
                Some(HeapEntry::Object(o)) => {
                    (o.class_name.clone(), exception_message(&self.heap, o))
                }
                Some(HeapEntry::String(s)) => ("java/lang/String".to_owned(), Some(s.clone())),
                Some(HeapEntry::Array(_)) => ("java/lang/Object".to_owned(), None),
                None => ("<unknown>".to_owned(), None),
            },
            _ => ("<non-object>".to_owned(), None),
        };
        InterpError::UncaughtException { class, message }
    }

    fn unwind_release(&mut self, base_depth: usize) {
        while self.frames.len() > base_depth {
            let mut f = self.frames.pop().expect("frame above native boundary");
            if f.monitor_acquired
                && let Some(k) = f.monitor.take()
            {
                self.release_quiet(&k);
            }
            f.monitor_acquired = false;
        }
    }

    // ------------------------------------------------------------------
    // one instruction
    // ------------------------------------------------------------------

    fn step(&mut self, base_depth: usize) -> Result<Step, StepError> {
        let (class_name, op_pc, op) = {
            let f = self.frames.last().ok_or_else(|| InterpError::Malformed {
                message: "no frame".to_owned(),
            })?;
            if f.pc >= f.code.len() {
                // Natural end không `return` → return void (không verifier).
                return self.finish_frame(None, base_depth);
            }
            (f.class_name.clone(), f.pc, f.code[f.pc])
        };
        self.set_pc(op_pc + 1);
        let pc = op_pc;
        // pc của instruction đang thực thi (match exception table cho caller).
        if let Some(f) = self.frames.last_mut() {
            f.current_pc = op_pc;
        }

        match op {
            op::NOP => {}

            // ---- Constants ----
            op::ACONST_NULL => self.push(Value::Null)?,
            op::ICONST_M1..=op::ICONST_5 => {
                self.push(Value::Int(i32::from(op) - i32::from(op::ICONST_0)))?;
            }
            op::LCONST_0 => self.push(Value::Long(0))?,
            op::LCONST_1 => self.push(Value::Long(1))?,
            op::FCONST_0..=op::FCONST_2 => self.push(Value::Float(f32::from(op - op::FCONST_0)))?,
            op::DCONST_0 => self.push(Value::Double(0.0))?,
            op::DCONST_1 => self.push(Value::Double(1.0))?,
            op::BIPUSH => {
                let b = self.read_u8()?;
                self.push(Value::Int(i32::from(b as i8)))?;
            }
            op::SIPUSH => {
                let v = self.read_u16()?;
                self.push(Value::Int(i32::from(v as i16)))?;
            }
            op::LDC => {
                let idx = u16::from(self.read_u8()?);
                let v = self.load_constant(&class_name, idx, pc)?;
                self.push(v)?;
            }
            op::LDC_W | op::LDC2_W => {
                let idx = self.read_u16()?;
                let v = self.load_constant(&class_name, idx, pc)?;
                self.push(v)?;
            }

            // ---- Local loads ----
            op::ILOAD => {
                let i = self.read_u8()? as usize;
                let v = self.local_int(i, pc)?;
                self.push(Value::Int(v))?;
            }
            op::LLOAD => {
                let i = self.read_u8()? as usize;
                let v = self.local_long(i, pc)?;
                self.push(Value::Long(v))?;
            }
            op::FLOAD => {
                let i = self.read_u8()? as usize;
                let v = self.local_float(i, pc)?;
                self.push(Value::Float(v))?;
            }
            op::DLOAD => {
                let i = self.read_u8()? as usize;
                let v = self.local_double(i, pc)?;
                self.push(Value::Double(v))?;
            }
            op::ALOAD => {
                let i = self.read_u8()? as usize;
                let v = self.local_ref(i, pc)?;
                self.push(v)?;
            }
            // *_n variants (iload_0..3, lload_0..3, fload_0..3, dload_0..3, aload_0..3)
            0x1a..=0x1d => {
                let v = self.local_int((op - 0x1a) as usize, pc)?;
                self.push(Value::Int(v))?;
            }
            0x1e..=0x21 => {
                let v = self.local_long((op - 0x1e) as usize, pc)?;
                self.push(Value::Long(v))?;
            }
            0x22..=0x25 => {
                let v = self.local_float((op - 0x22) as usize, pc)?;
                self.push(Value::Float(v))?;
            }
            0x26..=0x29 => {
                let v = self.local_double((op - 0x26) as usize, pc)?;
                self.push(Value::Double(v))?;
            }
            0x2a..=0x2d => {
                let v = self.local_ref((op - 0x2a) as usize, pc)?;
                self.push(v)?;
            }

            // ---- Local stores ----
            op::ISTORE => {
                let i = self.read_u8()? as usize;
                let v = self.pop_int(pc)?;
                self.set_local_int(i, v);
            }
            op::LSTORE => {
                let i = self.read_u8()? as usize;
                let v = self.pop_long(pc)?;
                self.set_local_long(i, v);
            }
            op::FSTORE => {
                let i = self.read_u8()? as usize;
                let v = self.pop_float(pc)?;
                self.set_local_float(i, v);
            }
            op::DSTORE => {
                let i = self.read_u8()? as usize;
                let v = self.pop_double(pc)?;
                self.set_local_double(i, v);
            }
            op::ASTORE => {
                let i = self.read_u8()? as usize;
                let v = self.pop_ref(pc)?;
                self.set_local(i, Some(v));
            }
            // *_n variants
            0x3b..=0x3e => {
                let v = self.pop_int(pc)?;
                self.set_local_int((op - 0x3b) as usize, v);
            }
            0x3f..=0x42 => {
                let v = self.pop_long(pc)?;
                self.set_local_long((op - 0x3f) as usize, v);
            }
            0x43..=0x46 => {
                let v = self.pop_float(pc)?;
                self.set_local_float((op - 0x43) as usize, v);
            }
            0x47..=0x4a => {
                let v = self.pop_double(pc)?;
                self.set_local_double((op - 0x47) as usize, v);
            }
            0x4b..=0x4e => {
                let v = self.pop_ref(pc)?;
                self.set_local((op - 0x4b) as usize, Some(v));
            }
            op::IINC => {
                let idx = self.read_u8()? as usize;
                let delta = self.read_u8()? as i8 as i32;
                let cur = self.local_int(idx, pc)?;
                self.set_local_int(idx, cur.wrapping_add(delta));
            }

            // ---- Array loads ----
            op::IALOAD | op::BALOAD | op::CALOAD | op::SALOAD => {
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                let v = self.array_load(arr, idx, pc)?;
                match v {
                    Value::Int(i) => self.push(Value::Int(i))?,
                    other => return Err(type_err("int array element", &other).into()),
                }
            }
            op::LALOAD => {
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                let v = self.array_load(arr, idx, pc)?;
                self.push(expect(v, Value::Long(0), "long")?)?;
            }
            op::FALOAD => {
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                let v = self.array_load(arr, idx, pc)?;
                self.push(expect(v, Value::Float(0.0), "float")?)?;
            }
            op::DALOAD => {
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                let v = self.array_load(arr, idx, pc)?;
                self.push(expect(v, Value::Double(0.0), "double")?)?;
            }
            op::AALOAD => {
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                let v = self.array_load(arr, idx, pc)?;
                self.push(v)?;
            }

            // ---- Array stores ----
            op::IASTORE | op::BASTORE | op::CASTORE | op::SASTORE => {
                let v = self.pop_int(pc)?;
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                self.array_store(arr, idx, Value::Int(v))?;
            }
            op::LASTORE => {
                let v = self.pop_long(pc)?;
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                self.array_store(arr, idx, Value::Long(v))?;
            }
            op::FASTORE => {
                let v = self.pop_float(pc)?;
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                self.array_store(arr, idx, Value::Float(v))?;
            }
            op::DASTORE => {
                let v = self.pop_double(pc)?;
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                self.array_store(arr, idx, Value::Double(v))?;
            }
            op::AASTORE => {
                let v = self.pop_ref(pc)?;
                let idx = self.pop_int(pc)?;
                let arr = self.pop_array(pc)?;
                self.array_store(arr, idx, v)?;
            }

            // ---- Stack ----
            op::POP => {
                let _ = self.pop(pc)?;
            }
            op::POP2 => self.pop2(pc)?,
            op::DUP => {
                let a = self.peek(pc)?.clone();
                self.push(a)?;
            }
            op::DUP_X1 => self.dup_x1(pc)?,
            op::DUP_X2 => self.dup_x2(pc)?,
            op::DUP2 => self.dup2(pc)?,
            op::DUP2_X1 => self.dup2_x1(pc)?,
            op::DUP2_X2 => self.dup2_x2(pc)?,
            op::SWAP => self.swap(pc)?,

            // ---- Arithmetic int ----
            op::IADD => {
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a.wrapping_add(b)))?;
            }
            op::ISUB => {
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a.wrapping_sub(b)))?;
            }
            op::IMUL => {
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a.wrapping_mul(b)))?;
            }
            op::IDIV => {
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                if b == 0 {
                    return Err(arith("int division by zero").into());
                }
                self.push(Value::Int(a.wrapping_div(b)))?;
            }
            op::IREM => {
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                if b == 0 {
                    return Err(arith("int remainder by zero").into());
                }
                self.push(Value::Int(a.wrapping_rem(b)))?;
            }
            op::INEG => {
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a.wrapping_neg()))?;
            }
            op::ISHL => {
                let s = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a.wrapping_shl((s as u32) & 0x1f)))?;
            }
            op::ISHR => {
                let s = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a.wrapping_shr((s as u32) & 0x1f)))?;
            }
            op::IUSHR => {
                let s = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(((a as u32) >> ((s as u32) & 0x1f)) as i32))?;
            }
            op::IAND => {
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a & b))?;
            }
            op::IOR => {
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a | b))?;
            }
            op::IXOR => {
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                self.push(Value::Int(a ^ b))?;
            }

            // ---- Arithmetic long ----
            op::LADD => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a.wrapping_add(b)))?;
            }
            op::LSUB => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a.wrapping_sub(b)))?;
            }
            op::LMUL => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a.wrapping_mul(b)))?;
            }
            op::LDIV => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                if b == 0 {
                    return Err(arith("long division by zero").into());
                }
                self.push(Value::Long(a.wrapping_div(b)))?;
            }
            op::LREM => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                if b == 0 {
                    return Err(arith("long remainder by zero").into());
                }
                self.push(Value::Long(a.wrapping_rem(b)))?;
            }
            op::LNEG => {
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a.wrapping_neg()))?;
            }
            op::LSHL => {
                let s = self.pop_int(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a.wrapping_shl((s as u32) & 0x3f)))?;
            }
            op::LSHR => {
                let s = self.pop_int(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a.wrapping_shr((s as u32) & 0x3f)))?;
            }
            op::LUSHR => {
                let s = self.pop_int(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(((a as u64) >> ((s as u32) & 0x3f)) as i64))?;
            }
            op::LAND => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a & b))?;
            }
            op::LOR => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a | b))?;
            }
            op::LXOR => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Long(a ^ b))?;
            }

            // ---- Arithmetic float ----
            op::FADD => {
                let b = self.pop_float(pc)?;
                let a = self.pop_float(pc)?;
                self.push(Value::Float(a + b))?;
            }
            op::FSUB => {
                let b = self.pop_float(pc)?;
                let a = self.pop_float(pc)?;
                self.push(Value::Float(a - b))?;
            }
            op::FMUL => {
                let b = self.pop_float(pc)?;
                let a = self.pop_float(pc)?;
                self.push(Value::Float(a * b))?;
            }
            op::FDIV => {
                let b = self.pop_float(pc)?;
                let a = self.pop_float(pc)?;
                self.push(Value::Float(a / b))?;
            }
            op::FREM => {
                let b = self.pop_float(pc)?;
                let a = self.pop_float(pc)?;
                self.push(Value::Float(a % b))?;
            }
            op::FNEG => {
                let a = self.pop_float(pc)?;
                self.push(Value::Float(-a))?;
            }

            // ---- Arithmetic double ----
            op::DADD => {
                let b = self.pop_double(pc)?;
                let a = self.pop_double(pc)?;
                self.push(Value::Double(a + b))?;
            }
            op::DSUB => {
                let b = self.pop_double(pc)?;
                let a = self.pop_double(pc)?;
                self.push(Value::Double(a - b))?;
            }
            op::DMUL => {
                let b = self.pop_double(pc)?;
                let a = self.pop_double(pc)?;
                self.push(Value::Double(a * b))?;
            }
            op::DDIV => {
                let b = self.pop_double(pc)?;
                let a = self.pop_double(pc)?;
                self.push(Value::Double(a / b))?;
            }
            op::DREM => {
                let b = self.pop_double(pc)?;
                let a = self.pop_double(pc)?;
                self.push(Value::Double(a % b))?;
            }
            op::DNEG => {
                let a = self.pop_double(pc)?;
                self.push(Value::Double(-a))?;
            }

            // ---- Conversions ----
            op::I2L => {
                let a = self.pop_int(pc)?;
                self.push(Value::Long(i64::from(a)))?;
            }
            op::I2F => {
                let a = self.pop_int(pc)?;
                self.push(Value::Float(a as f32))?;
            }
            op::I2D => {
                let a = self.pop_int(pc)?;
                self.push(Value::Double(f64::from(a)))?;
            }
            op::L2I => {
                let a = self.pop_long(pc)?;
                self.push(Value::Int(a as i32))?;
            }
            op::L2F => {
                let a = self.pop_long(pc)?;
                self.push(Value::Float(a as f32))?;
            }
            op::L2D => {
                let a = self.pop_long(pc)?;
                self.push(Value::Double(a as f64))?;
            }
            op::F2I => {
                let a = self.pop_float(pc)?;
                self.push(Value::Int(float_to_int(f64::from(a))))?;
            }
            op::F2L => {
                let a = self.pop_float(pc)?;
                self.push(Value::Long(float_to_long(f64::from(a))))?;
            }
            op::F2D => {
                let a = self.pop_float(pc)?;
                self.push(Value::Double(f64::from(a)))?;
            }
            op::D2I => {
                let a = self.pop_double(pc)?;
                self.push(Value::Int(float_to_int(a)))?;
            }
            op::D2L => {
                let a = self.pop_double(pc)?;
                self.push(Value::Long(float_to_long(a)))?;
            }
            op::D2F => {
                let a = self.pop_double(pc)?;
                self.push(Value::Float(a as f32))?;
            }
            op::I2B => {
                let a = self.pop_int(pc)?;
                self.push(Value::Int(i32::from(a as i8)))?;
            }
            op::I2C => {
                let a = self.pop_int(pc)?;
                self.push(Value::Int(i32::from(a as u16)))?;
            }
            op::I2S => {
                let a = self.pop_int(pc)?;
                self.push(Value::Int(i32::from(a as i16)))?;
            }

            // ---- Comparisons ----
            op::LCMP => {
                let b = self.pop_long(pc)?;
                let a = self.pop_long(pc)?;
                self.push(Value::Int(cmp3(a.cmp(&b))))?;
            }
            op::FCMPL => {
                let b = self.pop_float(pc)?;
                let a = self.pop_float(pc)?;
                self.push(Value::Int(fcmp(a, b, true)))?;
            }
            op::FCMPG => {
                let b = self.pop_float(pc)?;
                let a = self.pop_float(pc)?;
                self.push(Value::Int(fcmp(a, b, false)))?;
            }
            op::DCMPL => {
                let b = self.pop_double(pc)?;
                let a = self.pop_double(pc)?;
                self.push(Value::Int(fcmp(a, b, true)))?;
            }
            op::DCMPG => {
                let b = self.pop_double(pc)?;
                let a = self.pop_double(pc)?;
                self.push(Value::Int(fcmp(a, b, false)))?;
            }

            // ---- Branches ----
            op::IFEQ => {
                let off = self.read_i16()?;
                let v = self.pop_int(pc)?;
                if v == 0 {
                    self.branch(pc, off)?;
                }
            }
            op::IFNE => {
                let off = self.read_i16()?;
                let v = self.pop_int(pc)?;
                if v != 0 {
                    self.branch(pc, off)?;
                }
            }
            op::IFLT => {
                let off = self.read_i16()?;
                let v = self.pop_int(pc)?;
                if v < 0 {
                    self.branch(pc, off)?;
                }
            }
            op::IFGE => {
                let off = self.read_i16()?;
                let v = self.pop_int(pc)?;
                if v >= 0 {
                    self.branch(pc, off)?;
                }
            }
            op::IFGT => {
                let off = self.read_i16()?;
                let v = self.pop_int(pc)?;
                if v > 0 {
                    self.branch(pc, off)?;
                }
            }
            op::IFLE => {
                let off = self.read_i16()?;
                let v = self.pop_int(pc)?;
                if v <= 0 {
                    self.branch(pc, off)?;
                }
            }
            op::IF_ICMPEQ => {
                let off = self.read_i16()?;
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                if a == b {
                    self.branch(pc, off)?;
                }
            }
            op::IF_ICMPNE => {
                let off = self.read_i16()?;
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                if a != b {
                    self.branch(pc, off)?;
                }
            }
            op::IF_ICMPLT => {
                let off = self.read_i16()?;
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                if a < b {
                    self.branch(pc, off)?;
                }
            }
            op::IF_ICMPGE => {
                let off = self.read_i16()?;
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                if a >= b {
                    self.branch(pc, off)?;
                }
            }
            op::IF_ICMPGT => {
                let off = self.read_i16()?;
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                if a > b {
                    self.branch(pc, off)?;
                }
            }
            op::IF_ICMPLE => {
                let off = self.read_i16()?;
                let b = self.pop_int(pc)?;
                let a = self.pop_int(pc)?;
                if a <= b {
                    self.branch(pc, off)?;
                }
            }
            op::IF_ACMPEQ => {
                let off = self.read_i16()?;
                let b = self.pop_ref(pc)?;
                let a = self.pop_ref(pc)?;
                if ref_eq(&a, &b) {
                    self.branch(pc, off)?;
                }
            }
            op::IF_ACMPNE => {
                let off = self.read_i16()?;
                let b = self.pop_ref(pc)?;
                let a = self.pop_ref(pc)?;
                if !ref_eq(&a, &b) {
                    self.branch(pc, off)?;
                }
            }
            op::GOTO => {
                let off = self.read_i16()?;
                self.branch(pc, off)?;
            }
            op::GOTO_W => {
                let off = self.read_i32()?;
                self.branch_w(pc, off)?;
            }
            op::TABLESWITCH => self.tableswitch(pc)?,
            op::LOOKUPSWITCH => self.lookupswitch(pc)?,
            op::IFNULL => {
                let off = self.read_i16()?;
                let v = self.pop_ref(pc)?;
                if matches!(v, Value::Null) {
                    self.branch(pc, off)?;
                }
            }
            op::IFNONNULL => {
                let off = self.read_i16()?;
                let v = self.pop_ref(pc)?;
                if !matches!(v, Value::Null) {
                    self.branch(pc, off)?;
                }
            }
            op::JSR | op::JSR_W | op::RET => return Err(unsupported(op, pc).into()),

            // ---- Returns ----
            op::IRETURN => {
                let v = self.pop_int(pc)?;
                return self.finish_frame(Some(Value::Int(v)), base_depth);
            }
            op::LRETURN => {
                let v = self.pop_long(pc)?;
                return self.finish_frame(Some(Value::Long(v)), base_depth);
            }
            op::FRETURN => {
                let v = self.pop_float(pc)?;
                return self.finish_frame(Some(Value::Float(v)), base_depth);
            }
            op::DRETURN => {
                let v = self.pop_double(pc)?;
                return self.finish_frame(Some(Value::Double(v)), base_depth);
            }
            op::ARETURN => {
                let v = self.pop_ref(pc)?;
                return self.finish_frame(Some(v), base_depth);
            }
            op::RETURN => return self.finish_frame(None, base_depth),

            // ---- Fields ----
            op::GETSTATIC => {
                let idx = self.read_u16()?;
                let m = self.member(&class_name, idx, pc)?;
                let v = self.get_static(&m)?;
                self.push(v)?;
            }
            op::PUTSTATIC => {
                let idx = self.read_u16()?;
                let m = self.member(&class_name, idx, pc)?;
                let v = self.pop(pc)?;
                self.put_static(&m, v)?;
            }
            op::GETFIELD => {
                let idx = self.read_u16()?;
                let m = self.member(&class_name, idx, pc)?;
                let v = self.get_field(&m, pc)?;
                self.push(v)?;
            }
            op::PUTFIELD => {
                let idx = self.read_u16()?;
                let m = self.member(&class_name, idx, pc)?;
                let v = self.pop(pc)?;
                self.put_field(&m, v, pc)?;
            }

            // ---- Invoke ----
            op::INVOKESTATIC => {
                let idx = self.read_u16()?;
                let m = self.member(&class_name, idx, pc)?;
                self.invoke_member(m, InvokeKind::Static, pc)?;
            }
            op::INVOKEVIRTUAL => {
                let idx = self.read_u16()?;
                let m = self.member(&class_name, idx, pc)?;
                self.invoke_member(m, InvokeKind::Virtual, pc)?;
            }
            op::INVOKESPECIAL => {
                let idx = self.read_u16()?;
                let m = self.member(&class_name, idx, pc)?;
                self.invoke_member(m, InvokeKind::Special, pc)?;
            }
            op::INVOKEINTERFACE => {
                let idx = self.read_u16()?;
                let m = self.member(&class_name, idx, pc)?;
                let _count = self.read_u8()?;
                let _zero = self.read_u8()?;
                self.invoke_member(m, InvokeKind::Interface, pc)?;
            }
            op::INVOKEDYNAMIC => return Err(unsupported(op, pc).into()),

            // ---- Object / array ----
            op::NEW => {
                let idx = self.read_u16()?;
                let name = self.class_name_at(&class_name, idx, pc)?;
                let v = self.new_object(&name)?;
                self.push(v)?;
            }
            op::NEWARRAY => {
                let tcode = self.read_u8()?;
                let len = self.pop_int(pc)?;
                let kind = newarray_kind(tcode, pc)?;
                let arr = self.alloc_array(kind, None, len)?;
                self.push(Value::Reference(arr))?;
            }
            op::ANEWARRAY => {
                let idx = self.read_u16()?;
                let component = self.class_name_at(&class_name, idx, pc)?;
                let len = self.pop_int(pc)?;
                let arr = self.alloc_array(ArrayKind::Reference, Some(component), len)?;
                self.push(Value::Reference(arr))?;
            }
            op::MULTIANEWARRAY => {
                let idx = self.read_u16()?;
                let dims = self.read_u8()? as usize;
                let component = self.class_name_at(&class_name, idx, pc)?;
                let mut sizes = Vec::with_capacity(dims);
                for _ in 0..dims {
                    sizes.push(self.pop_int(pc)?);
                }
                sizes.reverse();
                let r = self.alloc_multi_array(&sizes)?;
                let _ = component;
                self.push(Value::Reference(r))?;
            }
            op::ARRAYLENGTH => {
                let arr = self.pop_array(pc)?;
                let n = self.array_len(arr)?;
                self.push(Value::Int(n as i32))?;
            }
            op::CHECKCAST => {
                let idx = self.read_u16()?;
                let target = self.class_name_at(&class_name, idx, pc)?;
                let v = self.peek(pc)?.clone();
                if !matches!(v, Value::Null) && !self.is_instance_of(&v, &target) {
                    return Err(InterpError::ClassCast {
                        message: format!("cannot cast to {target}"),
                    }
                    .into());
                }
            }
            op::INSTANCEOF => {
                let idx = self.read_u16()?;
                let target = self.class_name_at(&class_name, idx, pc)?;
                let v = self.pop(pc)?;
                let yes = self.is_instance_of(&v, &target);
                self.push(Value::Int(i32::from(yes)))?;
            }
            // ---- `athrow` (issue #6): lan truyền exception Java ----
            op::ATHROW => {
                let exception = self.pop_ref(pc)?;
                // athrow với null → InterpError::NullReference, báo rõ, KHÔNG
                // sập tiến trình, KHÔNG match exception table.
                if matches!(exception, Value::Null) {
                    return Err(InterpError::NullReference { pc }.into());
                }
                return Err(StepError::Java(exception));
            }

            // ---- Monitor ----
            op::MONITORENTER => {
                let r = self.pop_ref(pc)?;
                let key = self.monitor_key(r.clone(), pc)?;
                if !self.acquire(&key) {
                    if let Some(frame) = self.frames.last_mut() {
                        frame.operand_stack.push(r.clone());
                        frame.pc = pc;
                    }
                    self.scheduler_request = Some(super::scheduler::SchedulerRequest::Block {
                        monitor: key,
                        depth: 0,
                        acquire_on_wake: false,
                    });
                }
            }
            op::MONITOREXIT => {
                let r = self.pop_ref(pc)?;
                let key = self.monitor_key(r, pc)?;
                self.release(&key)?;
            }

            // ---- wide ----
            op::WIDE => self.wide(pc)?,

            other => return Err(unsupported(other, pc).into()),
        }
        Ok(Step::Continue)
    }

    // ------------------------------------------------------------------
    // frame pop
    // ------------------------------------------------------------------

    fn finish_frame(&mut self, ret: Option<Value>, base_depth: usize) -> Result<Step, StepError> {
        let mut frame = self.frames.pop().ok_or_else(|| InterpError::Malformed {
            message: "return with no frame".to_owned(),
        })?;
        if frame.monitor_acquired
            && let Some(key) = frame.monitor.take()
        {
            self.release(&key)?;
        }
        frame.monitor_acquired = false;
        self.last_frame = Some(frame.clone());
        // Native callbacks return through execute_until, not the Java caller's stack.
        if self.frames.len() > base_depth
            && let Some(v) = &ret
            && let Some(caller) = self.frames.last_mut()
        {
            caller.operand_stack.push(v.clone());
        }
        Ok(Step::Return(ret))
    }

    // ------------------------------------------------------------------
    // method invocation
    // ------------------------------------------------------------------

    fn invoke_member(
        &mut self,
        member: MemberRef,
        kind: InvokeKind,
        pc: usize,
    ) -> Result<(), InterpError> {
        let named_class = member.class_name.to_string();
        let name = member.name.to_string();
        let descriptor = member.descriptor.to_string();
        self.ensure_class(&named_class)?;

        let md = parse_method_descriptor(&descriptor)?;
        let arg_count = md.params.len();

        let mut args = Vec::with_capacity(arg_count + 1);
        for _ in 0..arg_count {
            args.push(self.pop(pc)?);
        }
        args.reverse();

        if kind != InvokeKind::Static {
            let r = self.pop_ref(pc)?;
            if matches!(r, Value::Null) {
                return Err(InterpError::NullReference { pc });
            }
            args.insert(0, r);
        }

        match self.push_call(&named_class, &name, &descriptor, args, kind)? {
            // push_call đã đẩy frame; native không push frame.
            PushOutcome::PushedFrame => Ok(()),
            // native trả giá trị → đẩy cho caller (void → không đẩy).
            PushOutcome::Native(ret) => {
                if let Some(v) = ret
                    && let Some(caller) = self.frames.last_mut()
                {
                    caller.operand_stack.push(v);
                }
                Ok(())
            }
        }
    }

    /// Đẩy frame mới. `args`: `this` first cho non-static. Resolve defining
    /// class + dynamic dispatch; locals physical 2-slot; monitor synchronized.
    ///
    /// **Native method registry (issue #6):** method không có `Code` / `ACC_NATIVE`
    /// → tra registry theo `defining_class + name + descriptor` (fallback
    /// `named_class` khi chưa resolve được method); native khớp → chạy đồng bộ, trả [`PushOutcome::Native`],
    /// không push frame. Native **không được chặn VM**. Không khớp →
    /// [`InterpError::NoCode`].
    pub(super) fn push_call(
        &mut self,
        named_class: &str,
        name: &str,
        descriptor: &str,
        args: Vec<Value>,
        kind: InvokeKind,
    ) -> Result<PushOutcome, InterpError> {
        let receiver = if kind == InvokeKind::Static {
            None
        } else {
            args.first().cloned()
        };

        let search_class = match kind {
            InvokeKind::Virtual | InvokeKind::Interface => receiver
                .as_ref()
                .and_then(|r| self.class_of_value(r))
                .unwrap_or_else(|| named_class.to_owned()),
            _ => named_class.to_owned(),
        };

        let found = match kind {
            InvokeKind::Virtual | InvokeKind::Interface => self
                .find_method(&search_class, name, descriptor)
                .or_else(|| self.find_method(named_class, name, descriptor)),
            _ => self.find_method(named_class, name, descriptor),
        };

        // Native registry tra TRƯỚC: method `native`/không `Code` hoặc native
        // đăng ký trùng khóa. Không push frame native.
        let defining_class = found
            .as_ref()
            .map_or_else(|| named_class.to_owned(), |(c, _)| c.clone());
        if let Some(native) = self.natives.get(&defining_class, name, descriptor) {
            // native method không được chặn VM: đồng bộ, trả ngay.
            // Arguments have been popped from the Java caller. Preserve them
            // across safe points in a reentrant callback, including exceptions.
            self.native_roots.push(args.clone());
            let result = native(self, &args);
            self.native_roots.pop();
            let ret = result?;
            let returns_void = parse_method_descriptor(descriptor)
                .map(|md| matches!(md.returns, super::descriptor::ReturnType::Void))
                .unwrap_or(false);
            return Ok(PushOutcome::Native(if returns_void {
                None
            } else {
                Some(ret)
            }));
        }

        let (defining_class, method) = found.ok_or_else(|| InterpError::MethodNotFound {
            class: named_class.to_owned(),
            name: name.to_owned(),
            descriptor: descriptor.to_owned(),
        })?;

        let code_attr = method.code().ok_or_else(|| InterpError::NoCode {
            class: defining_class.clone(),
            name: name.to_owned(),
            descriptor: descriptor.to_owned(),
        })?;

        let mut locals: Vec<Option<Value>> = Vec::new();
        for v in &args {
            locals.push(Some(v.clone()));
            if v.is_category_two() {
                locals.push(None);
            }
        }
        let max_locals = usize::from(code_attr.max_locals);
        if locals.len() < max_locals {
            locals.resize(max_locals, None);
        }

        let mut frame = Frame::new(
            defining_class.clone(),
            name.to_owned(),
            descriptor.to_owned(),
            code_attr.code.clone(),
            locals,
            usize::from(code_attr.max_stack).max(1),
        )
        .with_exception_table(code_attr.exception_table.clone());

        if method.access_flags.is_synchronized() {
            let key = if method.access_flags.is_static() {
                MonitorKey::Class(defining_class.clone())
            } else if let Some(r) = receiver
                .as_ref()
                .and_then(|r| r.as_reference().ok().flatten())
            {
                MonitorKey::Object(r.0)
            } else {
                MonitorKey::Class(defining_class.clone())
            };
            let monitor_acquired = self.acquire(&key);
            if !monitor_acquired {
                self.scheduler_request = Some(super::scheduler::SchedulerRequest::Block {
                    monitor: key.clone(),
                    depth: 1,
                    acquire_on_wake: true,
                });
            }
            frame.monitor = Some(key);
            frame.monitor_acquired = monitor_acquired;
        }

        self.frames.push(frame);
        Ok(PushOutcome::PushedFrame)
    }

    // ------------------------------------------------------------------
    // fields
    // ------------------------------------------------------------------

    fn get_static(&mut self, m: &MemberRef) -> Result<Value, InterpError> {
        let class = m.class_name.to_string();
        let field = m.name.to_string();
        self.ensure_class(&class)?;
        let default = parse_field_type(m.descriptor.as_str())
            .map(|t| t.default_value())
            .unwrap_or(Value::Null);
        Ok(self
            .statics
            .get(&class)
            .and_then(|t| t.get(&field))
            .cloned()
            .unwrap_or(default))
    }

    fn put_static(&mut self, m: &MemberRef, v: Value) -> Result<(), InterpError> {
        let class = m.class_name.to_string();
        let field = m.name.to_string();
        self.ensure_class(&class)?;
        self.statics.entry(class).or_default().insert(field, v);
        Ok(())
    }

    fn get_field(&mut self, m: &MemberRef, pc: usize) -> Result<Value, InterpError> {
        let obj_ref = self.pop_ref(pc)?;
        let class = m.class_name.to_string();
        let field = m.name.to_string();
        let r = match obj_ref {
            Value::Reference(r) => r,
            Value::Null => return Err(InterpError::NullReference { pc }),
            _ => {
                return Err(InterpError::TypeMismatch {
                    message: "getfield on non-reference".to_owned(),
                });
            }
        };
        self.ensure_class(&class)?;
        let default = self
            .find_field_type(&class, &field)
            .map(|t| t.default_value())
            .unwrap_or(Value::Null);
        match self.heap.get(r) {
            Some(HeapEntry::Object(o)) => Ok(o.fields.get(&field).cloned().unwrap_or(default)),
            _ => Err(InterpError::TypeMismatch {
                message: "getfield on non-object".to_owned(),
            }),
        }
    }

    fn put_field(&mut self, m: &MemberRef, v: Value, pc: usize) -> Result<(), InterpError> {
        let obj_ref = self.pop_ref(pc)?;
        let class = m.class_name.to_string();
        let field = m.name.to_string();
        let r = match obj_ref {
            Value::Reference(r) => r,
            Value::Null => return Err(InterpError::NullReference { pc }),
            _ => {
                return Err(InterpError::TypeMismatch {
                    message: "putfield on non-reference".to_owned(),
                });
            }
        };
        self.ensure_class(&class)?;
        match self.heap.get_mut(r) {
            Some(HeapEntry::Object(o)) => {
                o.fields.insert(field, v);
                Ok(())
            }
            _ => Err(InterpError::TypeMismatch {
                message: "putfield on non-object".to_owned(),
            }),
        }
    }

    // ------------------------------------------------------------------
    // monitor
    // ------------------------------------------------------------------

    fn monitor_key(&self, v: Value, pc: usize) -> Result<MonitorKey, InterpError> {
        self.monitor_key_for_value(&v).map_err(|error| match error {
            InterpError::NullReference { .. } => InterpError::NullReference { pc },
            other => other,
        })
    }

    pub(super) fn can_acquire_for(&self, thread_id: super::ThreadId, key: &MonitorKey) -> bool {
        self.monitor_owners
            .get(key)
            .is_none_or(|owner| *owner == thread_id)
    }

    pub(super) fn acquire_for(
        &mut self,
        thread_id: super::ThreadId,
        key: &MonitorKey,
        depth: usize,
    ) {
        self.monitor_owners.insert(key.clone(), thread_id);
        *self.monitors.entry(key.clone()).or_insert(0) += depth;
    }

    fn acquire(&mut self, key: &MonitorKey) -> bool {
        if !self.can_acquire_for(self.current_thread_id, key) {
            return false;
        }
        self.acquire_for(self.current_thread_id, key, 1);
        true
    }

    fn release(&mut self, key: &MonitorKey) -> Result<(), InterpError> {
        if self.monitor_owners.get(key).copied() != Some(self.current_thread_id) {
            return Err(InterpError::Monitor {
                message: format!("monitor release without ownership {key:?}"),
            });
        }
        match self.monitors.get_mut(key) {
            Some(n) if *n > 0 => {
                *n -= 1;
                if *n == 0 {
                    self.monitors.remove(key);
                    self.monitor_owners.remove(key);
                }
                Ok(())
            }
            _ => Err(InterpError::Monitor {
                message: format!("monitorexit without enter {key:?}"),
            }),
        }
    }

    fn release_quiet(&mut self, key: &MonitorKey) {
        if self.monitor_owners.get(key).copied() != Some(self.current_thread_id) {
            return;
        }
        if let Some(n) = self.monitors.get_mut(key) {
            if *n > 0 {
                *n -= 1;
            }
            if *n == 0 {
                self.monitors.remove(key);
                self.monitor_owners.remove(key);
            }
        }
    }

    // ------------------------------------------------------------------
    // stack helpers
    // ------------------------------------------------------------------

    fn push(&mut self, v: Value) -> Result<(), InterpError> {
        let f = self
            .frames
            .last_mut()
            .ok_or_else(|| InterpError::Malformed {
                message: "push no frame".to_owned(),
            })?;
        f.operand_stack.push(v);
        Ok(())
    }

    fn pop(&mut self, pc: usize) -> Result<Value, InterpError> {
        self.frames
            .last_mut()
            .and_then(|f| f.operand_stack.pop())
            .ok_or(InterpError::StackUnderflow { pc })
    }

    fn peek(&self, pc: usize) -> Result<&Value, InterpError> {
        self.frames
            .last()
            .and_then(|f| f.operand_stack.last())
            .ok_or(InterpError::StackUnderflow { pc })
    }

    fn pop_int(&mut self, pc: usize) -> Result<i32, InterpError> {
        match self.pop(pc)? {
            Value::Int(v) => Ok(v),
            o => Err(type_err("int", &o)),
        }
    }
    fn pop_long(&mut self, pc: usize) -> Result<i64, InterpError> {
        match self.pop(pc)? {
            Value::Long(v) => Ok(v),
            o => Err(type_err("long", &o)),
        }
    }
    fn pop_float(&mut self, pc: usize) -> Result<f32, InterpError> {
        match self.pop(pc)? {
            Value::Float(v) => Ok(v),
            o => Err(type_err("float", &o)),
        }
    }
    fn pop_double(&mut self, pc: usize) -> Result<f64, InterpError> {
        match self.pop(pc)? {
            Value::Double(v) => Ok(v),
            o => Err(type_err("double", &o)),
        }
    }
    fn pop_ref(&mut self, pc: usize) -> Result<Value, InterpError> {
        let v = self.pop(pc)?;
        match v {
            Value::Null | Value::Reference(_) => Ok(v),
            o => Err(type_err("reference", &o)),
        }
    }
    fn pop_array(&mut self, pc: usize) -> Result<ObjRef, InterpError> {
        match self.pop(pc)? {
            Value::Reference(r) => Ok(r),
            Value::Null => Err(InterpError::NullReference { pc }),
            o => Err(type_err("array reference", &o)),
        }
    }

    fn pop2(&mut self, pc: usize) -> Result<(), InterpError> {
        let top = self.pop(pc)?;
        if !top.is_category_two() {
            let _ = self.pop(pc)?;
        }
        Ok(())
    }

    fn dup_x1(&mut self, pc: usize) -> Result<(), InterpError> {
        let v1 = self.pop(pc)?;
        let v2 = self.pop(pc)?;
        self.push(v1.clone())?;
        self.push(v2)?;
        self.push(v1)?;
        Ok(())
    }
    fn dup_x2(&mut self, pc: usize) -> Result<(), InterpError> {
        let v1 = self.pop(pc)?;
        let v2 = self.pop(pc)?;
        if v2.is_category_two() {
            self.push(v1.clone())?;
            self.push(v2)?;
            self.push(v1)?;
        } else {
            let v3 = self.pop(pc)?;
            self.push(v1.clone())?;
            self.push(v3)?;
            self.push(v2)?;
            self.push(v1)?;
        }
        Ok(())
    }
    fn dup2(&mut self, pc: usize) -> Result<(), InterpError> {
        let v1 = self.pop(pc)?;
        if v1.is_category_two() {
            self.push(v1.clone())?;
            self.push(v1)?;
        } else {
            let v2 = self.pop(pc)?;
            self.push(v2.clone())?;
            self.push(v1.clone())?;
            self.push(v2)?;
            self.push(v1)?;
        }
        Ok(())
    }
    fn dup2_x1(&mut self, pc: usize) -> Result<(), InterpError> {
        let v1 = self.pop(pc)?;
        if v1.is_category_two() {
            let v2 = self.pop(pc)?;
            self.push(v1.clone())?;
            self.push(v2)?;
            self.push(v1)?;
        } else {
            let v2 = self.pop(pc)?;
            let v3 = self.pop(pc)?;
            self.push(v2.clone())?;
            self.push(v1.clone())?;
            self.push(v3)?;
            self.push(v2)?;
            self.push(v1)?;
        }
        Ok(())
    }
    fn dup2_x2(&mut self, pc: usize) -> Result<(), InterpError> {
        let v1 = self.pop(pc)?;
        if v1.is_category_two() {
            let v2 = self.pop(pc)?;
            if v2.is_category_two() {
                self.push(v1.clone())?;
                self.push(v2)?;
                self.push(v1)?;
            } else {
                let v3 = self.pop(pc)?;
                self.push(v1.clone())?;
                self.push(v3)?;
                self.push(v2)?;
                self.push(v1)?;
            }
        } else {
            let v2 = self.pop(pc)?;
            let v3 = self.pop(pc)?;
            if v3.is_category_two() {
                self.push(v2.clone())?;
                self.push(v1.clone())?;
                self.push(v3)?;
                self.push(v2)?;
                self.push(v1)?;
            } else {
                let v4 = self.pop(pc)?;
                self.push(v2.clone())?;
                self.push(v1.clone())?;
                self.push(v4)?;
                self.push(v3)?;
                self.push(v2)?;
                self.push(v1)?;
            }
        }
        Ok(())
    }
    fn swap(&mut self, pc: usize) -> Result<(), InterpError> {
        let v1 = self.pop(pc)?;
        let v2 = self.pop(pc)?;
        self.push(v1)?;
        self.push(v2)?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // locals
    // ------------------------------------------------------------------

    fn local(&self, idx: usize) -> Option<Value> {
        self.frames
            .last()
            .and_then(|f| f.locals.get(idx).cloned().flatten())
    }
    fn local_int(&self, idx: usize, _pc: usize) -> Result<i32, InterpError> {
        match self.local(idx) {
            Some(Value::Int(v)) => Ok(v),
            o => Err(local_err("int", idx, o)),
        }
    }
    fn local_long(&self, idx: usize, _pc: usize) -> Result<i64, InterpError> {
        match self.local(idx) {
            Some(Value::Long(v)) => Ok(v),
            o => Err(local_err("long", idx, o)),
        }
    }
    fn local_float(&self, idx: usize, _pc: usize) -> Result<f32, InterpError> {
        match self.local(idx) {
            Some(Value::Float(v)) => Ok(v),
            o => Err(local_err("float", idx, o)),
        }
    }
    fn local_double(&self, idx: usize, _pc: usize) -> Result<f64, InterpError> {
        match self.local(idx) {
            Some(Value::Double(v)) => Ok(v),
            o => Err(local_err("double", idx, o)),
        }
    }
    fn local_ref(&self, idx: usize, _pc: usize) -> Result<Value, InterpError> {
        match self.local(idx) {
            Some(v @ (Value::Null | Value::Reference(_))) => Ok(v),
            o => Err(local_err("reference", idx, o)),
        }
    }

    fn set_local(&mut self, idx: usize, v: Option<Value>) {
        if let Some(f) = self.frames.last_mut() {
            if idx >= f.locals.len() {
                f.locals.resize(idx + 1, None);
            }
            f.locals[idx] = v;
        }
    }
    fn set_local_int(&mut self, idx: usize, v: i32) {
        self.set_local(idx, Some(Value::Int(v)));
    }
    fn set_local_long(&mut self, idx: usize, v: i64) {
        self.set_local(idx, Some(Value::Long(v)));
        self.set_local(idx + 1, None);
    }
    fn set_local_float(&mut self, idx: usize, v: f32) {
        self.set_local(idx, Some(Value::Float(v)));
    }
    fn set_local_double(&mut self, idx: usize, v: f64) {
        self.set_local(idx, Some(Value::Double(v)));
        self.set_local(idx + 1, None);
    }

    // ------------------------------------------------------------------
    // arrays
    // ------------------------------------------------------------------

    fn alloc_array(
        &mut self,
        kind: ArrayKind,
        component: Option<String>,
        len: i32,
    ) -> Result<ObjRef, InterpError> {
        if len < 0 {
            return Err(InterpError::NegativeArraySize { size: len });
        }
        let n = len as usize;
        // Kiểm tra trần trước khi dựng `n` phần tử (tránh cấp phát khổng lồ / sập).
        self.heap.check_array_len(n)?;
        let elems = vec![default_value(&kind); n];
        Ok(self.heap.alloc_array(kind, component, elems)?)
    }

    fn alloc_multi_array(&mut self, sizes: &[i32]) -> Result<ObjRef, InterpError> {
        self.alloc_multi_inner(sizes)
    }

    fn alloc_multi_inner(&mut self, sizes: &[i32]) -> Result<ObjRef, InterpError> {
        let len = sizes.first().copied().unwrap_or(0);
        if len < 0 {
            return Err(InterpError::NegativeArraySize { size: len });
        }
        let n = len as usize;
        // Kiểm tra trần trước khi `with_capacity(n)` (tránh sập khi n khổng lồ).
        self.heap.check_array_len(n)?;
        let sub_start = 1.min(sizes.len());
        let sub = &sizes[sub_start..];
        let mut elems = Vec::with_capacity(n);
        if sub.is_empty() {
            for _ in 0..n {
                elems.push(Value::Null);
            }
        } else {
            for _ in 0..n {
                let child = self.alloc_multi_inner(sub)?;
                elems.push(Value::Reference(child));
            }
        }
        Ok(self.heap.alloc_array(ArrayKind::Reference, None, elems)?)
    }

    fn array_len(&self, r: ObjRef) -> Result<usize, InterpError> {
        match self.heap.get(r) {
            Some(HeapEntry::Array(a)) => Ok(a.elements.len()),
            _ => Err(InterpError::TypeMismatch {
                message: "arraylength on non-array".to_owned(),
            }),
        }
    }

    fn array_load(&self, r: ObjRef, idx: i32, _pc: usize) -> Result<Value, InterpError> {
        let arr = match self.heap.get(r) {
            Some(HeapEntry::Array(a)) => a,
            _ => {
                return Err(InterpError::TypeMismatch {
                    message: "array load on non-array".to_owned(),
                });
            }
        };
        if idx < 0 || idx as usize >= arr.elements.len() {
            return Err(InterpError::ArrayIndexOutOfBounds {
                index: idx,
                length: arr.elements.len(),
            });
        }
        Ok(arr.elements[idx as usize].clone())
    }

    fn array_store(&mut self, r: ObjRef, idx: i32, v: Value) -> Result<(), InterpError> {
        let arr = match self.heap.get_mut(r) {
            Some(HeapEntry::Array(a)) => a,
            _ => {
                return Err(InterpError::TypeMismatch {
                    message: "array store on non-array".to_owned(),
                });
            }
        };
        if idx < 0 || idx as usize >= arr.elements.len() {
            return Err(InterpError::ArrayIndexOutOfBounds {
                index: idx,
                length: arr.elements.len(),
            });
        }
        arr.elements[idx as usize] = v;
        Ok(())
    }

    // ------------------------------------------------------------------
    // constant pool
    // ------------------------------------------------------------------

    fn load_constant(
        &mut self,
        class_name: &str,
        idx: u16,
        pc: usize,
    ) -> Result<Value, InterpError> {
        let _ = pc;
        let entry = {
            let cf = self.class_file(class_name)?;
            cf.constant_pool.entry(idx)?.clone()
        };
        Ok(match entry {
            crate::classfile::CpEntry::Integer(v) => Value::Int(v),
            crate::classfile::CpEntry::Float(v) => Value::Float(v),
            crate::classfile::CpEntry::Long(v) => Value::Long(v),
            crate::classfile::CpEntry::Double(v) => Value::Double(v),
            crate::classfile::CpEntry::String { string_index } => {
                let s = {
                    let cf = self.class_file(class_name)?;
                    cf.constant_pool.utf8(string_index)?.to_string()
                };
                Value::Reference(self.heap.alloc_string(s)?)
            }
            other => {
                return Err(InterpError::TypeMismatch {
                    message: format!("unsupported constant {}", other.kind_name()),
                });
            }
        })
    }

    fn member(&self, class_name: &str, idx: u16, _pc: usize) -> Result<MemberRef, InterpError> {
        let cf = self.class_file(class_name)?;
        Ok(cf.constant_pool.member_ref(idx)?)
    }

    fn class_name_at(
        &mut self,
        class_name: &str,
        idx: u16,
        _pc: usize,
    ) -> Result<String, InterpError> {
        let name = {
            let cf = self.class_file(class_name)?;
            cf.constant_pool.class_name(idx)?.to_string()
        };
        Ok(name)
    }

    // ------------------------------------------------------------------
    // branch
    // ------------------------------------------------------------------

    fn branch(&mut self, op_pc: usize, off: i16) -> Result<(), InterpError> {
        self.branch_w(op_pc, i32::from(off))
    }

    fn branch_w(&mut self, op_pc: usize, off: i32) -> Result<(), InterpError> {
        let target = op_pc as i64 + i64::from(off);
        let len = self.frames.last().map(|f| f.code.len()).unwrap_or(0);
        if target < 0 || target as usize > len {
            return Err(InterpError::Malformed {
                message: format!("branch target {target} out of range"),
            });
        }
        self.set_pc(target as usize);
        Ok(())
    }

    fn tableswitch(&mut self, pc: usize) -> Result<(), InterpError> {
        let op_pc = pc;
        let mut pos = (self.cur_pc() + 3) & !3;
        let default = self.read_i32_at(pos)?;
        pos += 4;
        let low = self.read_i32_at(pos)?;
        pos += 4;
        let high = self.read_i32_at(pos)?;
        pos += 4;
        let key = self.pop_int(pc)?;
        let offset = if key < low || key > high {
            default
        } else {
            self.read_i32_at(pos + (key - low) as usize * 4)?
        };
        self.branch_w(op_pc, offset)
    }

    fn lookupswitch(&mut self, pc: usize) -> Result<(), InterpError> {
        let op_pc = pc;
        let mut pos = (self.cur_pc() + 3) & !3;
        let default = self.read_i32_at(pos)?;
        pos += 4;
        let npairs = self.read_i32_at(pos)?;
        pos += 4;
        let key = self.pop_int(pc)?;
        let mut offset = default;
        let mut i = 0;
        while i < npairs {
            let m = self.read_i32_at(pos)?;
            let o = self.read_i32_at(pos + 4)?;
            pos += 8;
            if m == key {
                offset = o;
                break;
            }
            i += 1;
        }
        self.branch_w(op_pc, offset)
    }

    fn wide(&mut self, pc: usize) -> Result<(), InterpError> {
        let sub = self.read_u8()?;
        match sub {
            op::ILOAD => {
                let i = self.read_u16()? as usize;
                let v = self.local_int(i, pc)?;
                self.push(Value::Int(v))?;
            }
            op::LLOAD => {
                let i = self.read_u16()? as usize;
                let v = self.local_long(i, pc)?;
                self.push(Value::Long(v))?;
            }
            op::FLOAD => {
                let i = self.read_u16()? as usize;
                let v = self.local_float(i, pc)?;
                self.push(Value::Float(v))?;
            }
            op::DLOAD => {
                let i = self.read_u16()? as usize;
                let v = self.local_double(i, pc)?;
                self.push(Value::Double(v))?;
            }
            op::ALOAD => {
                let i = self.read_u16()? as usize;
                let v = self.local_ref(i, pc)?;
                self.push(v)?;
            }
            op::ISTORE => {
                let i = self.read_u16()? as usize;
                let v = self.pop_int(pc)?;
                self.set_local_int(i, v);
            }
            op::LSTORE => {
                let i = self.read_u16()? as usize;
                let v = self.pop_long(pc)?;
                self.set_local_long(i, v);
            }
            op::FSTORE => {
                let i = self.read_u16()? as usize;
                let v = self.pop_float(pc)?;
                self.set_local_float(i, v);
            }
            op::DSTORE => {
                let i = self.read_u16()? as usize;
                let v = self.pop_double(pc)?;
                self.set_local_double(i, v);
            }
            op::ASTORE => {
                let i = self.read_u16()? as usize;
                let v = self.pop_ref(pc)?;
                self.set_local(i, Some(v));
            }
            op::IINC => {
                let i = self.read_u16()? as usize;
                let d = self.read_u16()? as i16 as i32;
                let cur = self.local_int(i, pc)?;
                self.set_local_int(i, cur.wrapping_add(d));
            }
            other => return Err(unsupported(other, pc)),
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // raw byte reading
    // ------------------------------------------------------------------

    fn cur_pc(&self) -> usize {
        self.frames.last().map(|f| f.pc).unwrap_or(0)
    }
    fn set_pc(&mut self, pc: usize) {
        if let Some(f) = self.frames.last_mut() {
            f.pc = pc;
        }
    }

    fn read_u8(&mut self) -> Result<u8, InterpError> {
        let f = self
            .frames
            .last_mut()
            .ok_or_else(|| InterpError::Malformed {
                message: "read no frame".to_owned(),
            })?;
        let b = *f.code.get(f.pc).ok_or_else(|| InterpError::Malformed {
            message: "truncated operand".to_owned(),
        })?;
        f.pc += 1;
        Ok(b)
    }
    fn read_u16(&mut self) -> Result<u16, InterpError> {
        let hi = self.read_u8()?;
        let lo = self.read_u8()?;
        Ok((u16::from(hi) << 8) | u16::from(lo))
    }
    fn read_i16(&mut self) -> Result<i16, InterpError> {
        Ok(self.read_u16()? as i16)
    }
    fn read_i32(&mut self) -> Result<i32, InterpError> {
        let a = self.read_u8()?;
        let b = self.read_u8()?;
        let c = self.read_u8()?;
        let d = self.read_u8()?;
        Ok(i32::from_be_bytes([a, b, c, d]))
    }
    fn read_i32_at(&self, pos: usize) -> Result<i32, InterpError> {
        let code = self.frames.last().map(|f| &f.code[..]).unwrap_or(&[]);
        let b = code
            .get(pos..pos + 4)
            .ok_or_else(|| InterpError::Malformed {
                message: "truncated switch".to_owned(),
            })?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
}

// ---- free helpers ----

fn unsupported(opcode: u8, pc: usize) -> InterpError {
    InterpError::UnsupportedOpcode { opcode, pc }
}
fn arith(message: &str) -> InterpError {
    InterpError::Arithmetic {
        message: message.to_owned(),
    }
}
fn type_err(expected: &str, got: &Value) -> InterpError {
    InterpError::TypeMismatch {
        message: format!("expected {expected}, got {got}"),
    }
}
fn local_err(expected: &str, idx: usize, got: Option<Value>) -> InterpError {
    InterpError::TypeMismatch {
        message: format!("local {idx}: expected {expected}, got {got:?}"),
    }
}
fn expect(v: Value, _template: Value, kind: &str) -> Result<Value, InterpError> {
    match (kind, &v) {
        ("long", Value::Long(_)) | ("float", Value::Float(_)) | ("double", Value::Double(_)) => {
            Ok(v)
        }
        _ => Err(type_err(kind, &v)),
    }
}
fn ref_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Reference(x), Value::Reference(y)) => x == y,
        _ => false,
    }
}
fn cmp3(o: std::cmp::Ordering) -> i32 {
    match o {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}
fn fcmp<F: PartialOrd>(a: F, b: F, nan_less: bool) -> i32 {
    if a.partial_cmp(&b).is_none() {
        return if nan_less { -1 } else { 1 };
    }
    if a < b {
        -1
    } else if a > b {
        1
    } else {
        0
    }
}
fn float_to_int(v: f64) -> i32 {
    if v.is_nan() {
        0
    } else if v >= f64::from(i32::MAX) {
        i32::MAX
    } else if v <= f64::from(i32::MIN) {
        i32::MIN
    } else {
        v as i32
    }
}
fn float_to_long(v: f64) -> i64 {
    if v.is_nan() {
        0
    } else if v >= i64::MAX as f64 {
        i64::MAX
    } else if v <= i64::MIN as f64 {
        i64::MIN
    } else {
        v as i64
    }
}
fn newarray_kind(tcode: u8, pc: usize) -> Result<ArrayKind, InterpError> {
    Ok(match tcode {
        op::T_BOOLEAN => ArrayKind::Boolean,
        op::T_CHAR => ArrayKind::Char,
        op::T_FLOAT => ArrayKind::Float,
        op::T_DOUBLE => ArrayKind::Double,
        op::T_BYTE => ArrayKind::Byte,
        op::T_SHORT => ArrayKind::Short,
        op::T_INT => ArrayKind::Int,
        op::T_LONG => ArrayKind::Long,
        other => {
            return Err(InterpError::Malformed {
                message: format!("bad newarray type {other} at pc {pc}"),
            });
        }
    })
}

#[cfg(test)]
mod callback_tests {
    use super::*;
    use crate::classloader::ClassLoader;
    use crate::classloader::classgen::{
        ACC_PUBLIC, ACC_STATIC, ClassCode, ClassMethod, emit_class_with_methods,
    };

    #[test]
    fn reentrant_java_return_and_exception_stop_at_native_caller() {
        let mut loader = ClassLoader::with_bundled_system_lib();
        loader.insert_system_class(
            "Callback",
            emit_class_with_methods(
                "Callback",
                Some("java/lang/Object"),
                ACC_PUBLIC,
                &[],
                &[
                    ClassMethod {
                        name: "value".into(),
                        descriptor: "()I".into(),
                        access_flags: ACC_PUBLIC | ACC_STATIC,
                        code: Some(ClassCode {
                            max_stack: 1,
                            max_locals: 0,
                            code: vec![0x08, 0xac],
                            exception_table: vec![],
                        }),
                    },
                    ClassMethod {
                        name: "fail".into(),
                        descriptor: "()V".into(),
                        access_flags: ACC_PUBLIC | ACC_STATIC,
                        code: Some(ClassCode {
                            max_stack: 1,
                            max_locals: 0,
                            code: vec![0x01, 0xbf],
                            exception_table: vec![],
                        }),
                    },
                ],
            ),
        );
        let mut vm = Vm::new(&mut loader);
        vm.frames.push(Frame::new(
            "Callback".into(),
            "caller".into(),
            "()V".into(),
            vec![0xb1],
            vec![],
            2,
        ));
        assert_eq!(
            vm.invoke_static("Callback", "value", "()I", vec![])
                .unwrap(),
            Value::Int(5)
        );
        assert_eq!(vm.frames.len(), 1);
        assert_eq!(vm.frames[0].pc, 0);
        assert!(vm.frames[0].operand_stack.is_empty());
        assert!(matches!(
            vm.invoke_static("Callback", "fail", "()V", vec![]),
            Err(InterpError::Java(_))
        ));
        assert_eq!(vm.frames.len(), 1);
        assert_eq!(vm.frames[0].pc, 0);
    }
}
