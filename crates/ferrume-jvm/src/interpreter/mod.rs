//! Interpreter CLDC (issue #5): **frame arena** + vòng lặp **dispatch opcode**.
//!
//! Chạy bytecode JVMS/CLDC trên class đã nạp issue #4. Không JIT, không tối ưu
//! dispatch, không verifier đầy đủ.
//!
//! Issue #6: **exception table** (`Code.exception_table`, JVMS §4.7.3) + unwind
//! từng frame + `athrow`; exception Java match class hierarchy class đã load;
//! không frame nào có handler → [`InterpError::UncaughtException`]; **native
//! method registry** (class + method + signature, [`native`]); native method
//! không được chặn VM; method không có `Code` + không native →
//! [`InterpError::NoCode`].
//!
//! **Giới hạn #6 (trước classlib #7):** lỗi VM tự sinh (chia 0, null, index,
//! cast sai, ...) GIỮ NGUYÊN [`InterpError`], **KHÔNG** chuyển thành exception
//! Java catch được. `athrow` với null → [`InterpError::NullReference`].
//! `java.lang.Object.<init>` shim no-op issue #5 đã bỏ issue #7;
//! `Object.<init>` thật nằm trong classlib
//! (`crate::classlib::lang::object` / class `java/lang/Object`).
//!
//! Heap object/array tối thiểu (issue #8 GC tách riêng). Monitor cơ bản
//! reentrant (threading issue #9 tách riêng).
//!
//! # Frame arena
//! `frames: Vec<Frame>`. `invoke*` đẩy frame; `*return`/`return` bỏ frame;
//! dispatch loop trên top; không đệ quy Rust.
//!

pub mod descriptor;
pub mod error;
pub mod frame;
pub mod heap;
pub mod native;
pub mod opcode;
pub mod scheduler;
pub mod value;

mod dispatch;

pub use error::InterpError;
pub use frame::{Frame, MonitorKey};
pub use heap::{Array, ArrayKind, Heap, HeapEntry, Object};
pub use native::{NativeFn, NativeKey, NativeRegistry};
pub use scheduler::VirtualClock;
pub use value::{ObjRef, Value};

use std::collections::BTreeMap;

use crate::classfile::attribute::AttributeKind;
use crate::classfile::{ClassFile, CpEntry, MethodInfo};
use crate::classloader::{ClassLoader, ClinitValue};
use descriptor::{Type, parse_field_type};

/// Kết quả `run_code`.
#[derive(Clone, Debug)]
pub struct Execution {
    /// Giá trị `*return` (None = void / rơi cuối không return).
    pub return_value: Option<Value>,
    /// Snapshot frame cuối (stack + locals + pc để test/kiểm tra).
    pub frame: Frame,
}

/// Máy ảo tối thiểu giữ frame arena + heap + static + class cache.
pub struct Vm<'a> {
    loader: &'a mut ClassLoader,
    /// Cache class đã nạp (clone snapshot từ loader).
    classes: BTreeMap<String, ClassFile>,
    /// Static field per class (keyed tên field).
    statics: BTreeMap<String, BTreeMap<String, Value>>,
    /// Heap object/array/string.
    heap: Heap,
    /// **Frame arena**.
    frames: Vec<Frame>,
    /// Native method registry theo class + method + signature (issue #6).
    natives: NativeRegistry,
    /// Bộ đếm monitor reentrant (khóa → số đang giữ). Đơn luồng.
    monitors: BTreeMap<MonitorKey, usize>,
    /// Snapshot frame cuối bị bỏ (để inspect).
    last_frame: Option<Frame>,
    /// Single synthetic main thread until green-thread scheduler (#9).
    current_thread: Value,
    /// `System.gc` request; GC only runs at next safe point (#8).
    gc_requested: bool,
    /// References held by host-side runtime managers.
    external_roots: Vec<ObjRef>,
    /// Game time. Each VM instance owns one independent clock (#9).
    clock: VirtualClock,
}

/// Kết quả một bước dispatch.
enum Step {
    /// Tiếp tục.
    Continue,
    /// Frame hiện tại trả về (+ giá trị) và đã bỏ.
    Return(Option<Value>),
}

/// Kiểu invoke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvokeKind {
    Virtual,
    Special,
    Static,
    Interface,
}

impl<'a> Vm<'a> {
    /// Tạo VM mượn [`ClassLoader`].
    pub fn new(loader: &'a mut ClassLoader) -> Self {
        let mut vm = Self {
            loader,
            classes: BTreeMap::new(),
            statics: BTreeMap::new(),
            heap: Heap::new(),
            frames: Vec::new(),
            natives: NativeRegistry::new(),
            monitors: BTreeMap::new(),
            last_frame: None,
            current_thread: Value::Null,
            gc_requested: false,
            external_roots: Vec::new(),
            clock: VirtualClock::new(),
        };
        crate::classlib::register_natives(&mut vm);
        vm
    }

    /// Synthetic current thread (#9 scheduler is not implemented).
    #[must_use]
    pub fn current_thread(&self) -> &Value {
        &self.current_thread
    }

    /// Set synthetic current thread.
    pub fn set_current_thread(&mut self, thread: Value) {
        self.current_thread = thread;
    }

    /// Current virtual game time in milliseconds.
    #[must_use]
    pub fn virtual_time_millis(&self) -> u64 {
        self.clock.now_millis()
    }

    /// Whether this VM's game clock is paused.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.clock.is_paused()
    }

    /// Pause this VM's game clock.
    pub fn pause(&mut self) {
        self.clock.pause();
    }

    /// Resume this VM's game clock.
    pub fn resume(&mut self) {
        self.clock.resume();
    }

    /// Advance virtual game time. Paused VMs consume no elapsed time.
    pub fn advance_virtual_time(&mut self, millis: u64) -> u64 {
        self.clock.advance(millis)
    }

    /// Heap.
    #[must_use]
    pub fn heap(&self) -> &Heap {
        &self.heap
    }

    /// Heap mutable (native method cấp phát; issue #6/#8).
    pub fn heap_mut(&mut self) -> &mut Heap {
        &mut self.heap
    }

    /// Frame arena hiện tại.
    #[must_use]
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    // ------------------------------------------------------------------
    // GC (issue #8): mark-sweep, **chỉ chạy ở điểm an toàn**.
    // ------------------------------------------------------------------

    /// Object `java/lang/OutOfMemoryError` dự trữ.
    #[must_use]
    pub fn oom_value(&self) -> Value {
        self.heap.oom_value()
    }

    /// Điểm an toàn (giữa hai instruction, không có giá trị heap "đang bay"):
    /// nếu heap đầy hoặc có yêu cầu GC (`System.gc`) → chạy GC mark-sweep.
    /// Chỉ gọi ở đây, không trong instruction.
    pub fn safe_point(&mut self) {
        if self.gc_requested || self.heap.live() >= self.heap.capacity() {
            self.gc_requested = false;
            self.collect_garbage();
        }
    }

    /// `System.gc` (issue #8): chỉ đánh dấu; GC chạy ở điểm an toàn kế tiếp.
    pub fn request_gc(&mut self) {
        self.gc_requested = true;
    }

    /// Chạy GC mark-sweep thế hệ đơn. **Chỉ ở điểm an toàn.** Thu root hiện tại.
    pub fn collect_garbage(&mut self) {
        let roots = self.gc_roots();
        self.heap.mark_sweep(&roots);
    }

    /// Keep a host-owned object alive across VM calls and safe points.
    pub fn retain_external_root(&mut self, value: &Value) {
        if let Value::Reference(reference) = value {
            self.external_roots.push(*reference);
        }
    }

    /// Release one matching host-owned root. Returns whether one was removed.
    pub fn release_external_root(&mut self, value: &Value) -> bool {
        let Value::Reference(reference) = value else {
            return false;
        };
        let Some(index) = self
            .external_roots
            .iter()
            .position(|root| root == reference)
        else {
            return false;
        };
        self.external_roots.remove(index);
        true
    }

    /// Trần heap (slot live). Mỗi instance một arena riêng.
    #[must_use]
    pub fn heap_capacity(&self) -> usize {
        self.heap.capacity()
    }

    /// Đặt trần heap.
    pub fn set_heap_capacity(&mut self, capacity: usize) {
        self.heap.set_capacity(capacity);
    }

    /// Roots GC: frame locals + operand stack + static + thread + monitor + reserved.
    fn gc_roots(&self) -> Vec<ObjRef> {
        let mut roots = Vec::new();
        let push = |v: &Value, out: &mut Vec<ObjRef>| {
            if let Value::Reference(r) = v {
                out.push(*r);
            }
        };
        for frame in &self.frames {
            for v in &frame.operand_stack {
                push(v, &mut roots);
            }
            for v in frame.locals.iter().flatten() {
                push(v, &mut roots);
            }
            if let Some(MonitorKey::Object(idx)) = &frame.monitor
                && *idx != usize::MAX
            {
                roots.push(ObjRef(*idx));
            }
        }
        if let Some(frame) = &self.last_frame {
            for v in &frame.operand_stack {
                push(v, &mut roots);
            }
            for v in frame.locals.iter().flatten() {
                push(v, &mut roots);
            }
            if let Some(MonitorKey::Object(idx)) = &frame.monitor
                && *idx != usize::MAX
            {
                roots.push(ObjRef(*idx));
            }
        }
        for table in self.statics.values() {
            for v in table.values() {
                push(v, &mut roots);
            }
        }
        push(&self.current_thread, &mut roots);
        for key in self.monitors.keys() {
            if let MonitorKey::Object(idx) = key
                && *idx != usize::MAX
            {
                roots.push(ObjRef(*idx));
            }
        }
        roots.extend(self.external_roots.iter().copied());
        roots
    }

    /// Snapshot frame cuối đã bỏ.
    #[must_use]
    pub fn last_frame(&self) -> Option<&Frame> {
        self.last_frame.as_ref()
    }

    /// Static field snapshot per class.
    #[must_use]
    pub fn statics(&self) -> &BTreeMap<String, BTreeMap<String, Value>> {
        &self.statics
    }

    /// Monitor table (khóa → số reentrant).
    #[must_use]
    pub fn monitors(&self) -> &BTreeMap<MonitorKey, usize> {
        &self.monitors
    }

    /// Native method registry (issue #6).
    #[must_use]
    pub fn native_registry(&self) -> &NativeRegistry {
        &self.natives
    }

    /// Native method registry mutable để đăng ký native.
    pub fn native_registry_mut(&mut self) -> &mut NativeRegistry {
        &mut self.natives
    }

    /// Class loader mutable (đăng ký class native tối thiểu...).
    pub fn loader_mut(&mut self) -> &mut ClassLoader {
        self.loader
    }

    /// Đăng ký native method theo class + method + signature.
    pub fn register_native(&mut self, class: &str, name: &str, descriptor: &str, native: NativeFn) {
        self.natives.register(class, name, descriptor, native);
    }

    // ------------------------------------------------------------------
    // Public API
    // ------------------------------------------------------------------

    /// Gọi `static` method. `args` đẩy lên locals `0..n`; trả giá trị trả về.
    pub fn invoke_static(
        &mut self,
        class_name: &str,
        method_name: &str,
        descriptor: &str,
        args: Vec<Value>,
    ) -> Result<Value, InterpError> {
        let class_name = normalize_class(class_name);
        self.ensure_class(&class_name)?;
        let outcome = self.push_call(
            &class_name,
            method_name,
            descriptor,
            args,
            InvokeKind::Static,
        )?;
        match outcome {
            // native registry issue #6: không push frame, trả ngay.
            dispatch::PushOutcome::Native(ret) => Ok(ret.unwrap_or(Value::Null)),
            dispatch::PushOutcome::PushedFrame => {
                let ret = self.execute()?;
                Ok(ret.unwrap_or(Value::Null))
            }
        }
    }

    /// Gọi `invokevirtual`/`invokespecial`. `receiver` + `args`. Dispatch động
    /// theo class runtime của `receiver` cho `virtual`.
    pub fn invoke_virtual(
        &mut self,
        class_name: &str,
        method_name: &str,
        descriptor: &str,
        receiver: Value,
        args: Vec<Value>,
        kind: InvokeKindKind,
    ) -> Result<Value, InterpError> {
        let class_name = normalize_class(class_name);
        self.ensure_class(&class_name)?;
        let mut all = Vec::with_capacity(args.len() + 1);
        all.push(receiver);
        all.extend(args);
        let invoke_kind = match kind {
            InvokeKindKind::Virtual => InvokeKind::Virtual,
            InvokeKindKind::Special => InvokeKind::Special,
        };
        let outcome = self.push_call(&class_name, method_name, descriptor, all, invoke_kind)?;
        match outcome {
            // native registry issue #6: không push frame, trả ngay.
            dispatch::PushOutcome::Native(ret) => Ok(ret.unwrap_or(Value::Null)),
            dispatch::PushOutcome::PushedFrame => {
                let ret = self.execute()?;
                Ok(ret.unwrap_or(Value::Null))
            }
        }
    }

    /// Chạy bytecode viết tay trên 1 frame (không cần method trong class).
    ///
    /// `class_name` cần class đã nạp (cho CP); class tối thiểu qua
    /// [`crate::classloader::classgen::emit_minimal_class`] đủ. `locals` physical
    /// 2-slot. Natural end (pc >= code.len) = return void. Trả snapshot stack +
    /// locals. Không verifier.
    pub fn run_code(
        &mut self,
        class_name: &str,
        code: Vec<u8>,
        mut locals: Vec<Option<Value>>,
        max_stack: usize,
    ) -> Result<Execution, InterpError> {
        let class_name = normalize_class(class_name);
        self.ensure_class(&class_name)?;
        let max_locals = locals.len().max(1);
        locals.resize(max_locals, None);
        let frame = Frame::new(
            class_name,
            String::new(),
            String::new(),
            code,
            locals,
            max_stack.max(1),
        );
        self.frames.clear();
        self.frames.push(frame);
        let return_value = self.execute()?;
        let frame = self.last_frame.clone().unwrap_or_else(|| {
            Frame::new(
                String::new(),
                String::new(),
                String::new(),
                Vec::new(),
                Vec::new(),
                0,
            )
        });
        Ok(Execution {
            return_value,
            frame,
        })
    }

    /// Allocate a VM-created Java exception with `java.lang.Throwable.message`.
    /// No `<init>` call is needed; generated exception classes use this field.
    ///
    /// Infallible: không GC trong (không phải điểm an toàn); nếu không đủ heap
    /// trả object `java/lang/OutOfMemoryError` **dự trữ** (issue #8).
    pub fn new_java_exception(&mut self, class_name: &str, message: Option<String>) -> Value {
        let r = match self
            .heap
            .alloc_object(class_name.to_owned(), BTreeMap::new())
        {
            Ok(r) => r,
            Err(_) => return self.heap.oom_value(),
        };
        let message = match message {
            Some(message) => self
                .heap
                .alloc_string(message)
                .map(Value::Reference)
                .unwrap_or(Value::Null),
            None => Value::Null,
        };
        if let Some(HeapEntry::Object(o)) = self.heap.get_mut(r) {
            o.fields.insert("message".to_owned(), message);
        }
        Value::Reference(r)
    }

    /// `new` object (không tự gọi `<init>`). Cấp phát instance field default.
    /// Vượt trần heap → [`InterpError::OutOfMemory`] (không sập).
    pub fn new_object(&mut self, class_name: &str) -> Result<Value, InterpError> {
        let class_name = normalize_class(class_name);
        self.ensure_class(&class_name)?;
        let fields = self.default_instance_fields(&class_name);
        let r = self.heap.alloc_object(class_name, fields)?;
        Ok(Value::Reference(r))
    }

    // ------------------------------------------------------------------
    // Class loading / resolution
    // ------------------------------------------------------------------

    /// Nạp class + cache + seed static (ConstantValue + `<clinit>` minimal từ loader).
    fn ensure_class(&mut self, name: &str) -> Result<(), InterpError> {
        let name = normalize_class(name);
        if self.classes.contains_key(&name) {
            return Ok(());
        }
        let loaded = self.loader.load(&name)?;
        let class_name = loaded.name().to_owned();
        let class_file = loaded.class_file().clone();

        // Seed static field: default + ConstantValue + statics từ `<clinit>` minimal loader.
        let mut table: BTreeMap<String, Value> = BTreeMap::new();
        for field in &class_file.fields {
            if !field.access_flags.is_static() {
                continue;
            }
            let fname = field.name(&class_file.constant_pool)?.to_string();
            let fdesc = field.descriptor(&class_file.constant_pool)?.to_string();
            let ty = parse_field_type(&fdesc).unwrap_or(Type::Int);
            table.insert(fname.clone(), ty.default_value());
            // ConstantValue attribute.
            for attr in &field.attributes {
                if let AttributeKind::ConstantValue {
                    constantvalue_index,
                } = &attr.kind
                {
                    let v = self.constant_to_value(&class_file, *constantvalue_index)?;
                    table.insert(fname.clone(), v);
                }
            }
        }
        // `<clinit>` minimal (issue #4) đã chạy trong loader; merge statics.
        for (k, v) in loaded.statics() {
            let val = self.clinit_to_value(v)?;
            table.insert(k.clone(), val);
        }

        // Nạp superclass + interface vào VM để `find_method`/`find_field` tìm được.
        let super_name = class_file
            .super_class_name()
            .ok()
            .flatten()
            .map(|s| s.to_string());
        let interfaces = class_file
            .interface_names()
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();

        self.classes.insert(class_name.clone(), class_file);
        self.statics
            .entry(class_name.clone())
            .or_default()
            .extend(table);

        if let Some(super_name) = super_name
            && super_name != class_name
        {
            self.ensure_class(&super_name)?;
        }
        for interface in interfaces {
            if interface != class_name {
                self.ensure_class(&interface)?;
            }
        }

        // java/lang/System.out / err: instances java/io/PrintStream (CLDC).
        if class_name == native::SYSTEM_CLASS {
            self.ensure_class(native::PRINT_STREAM_CLASS)?;
            for field in ["out", "err"] {
                let stream = self
                    .heap
                    .alloc_object(native::PRINT_STREAM_CLASS.to_owned(), BTreeMap::new())?;
                self.statics
                    .entry(class_name.clone())
                    .or_default()
                    .insert(field.to_owned(), Value::Reference(stream));
            }
        }
        Ok(())
    }

    fn constant_to_value(
        &mut self,
        class_file: &ClassFile,
        idx: u16,
    ) -> Result<Value, InterpError> {
        let entry = class_file.constant_pool.entry(idx)?.clone();
        Ok(match entry {
            CpEntry::Integer(v) => Value::Int(v),
            CpEntry::Float(v) => Value::Float(v),
            CpEntry::Long(v) => Value::Long(v),
            CpEntry::Double(v) => Value::Double(v),
            CpEntry::String { string_index } => {
                let s = class_file.constant_pool.utf8(string_index)?.to_string();
                let r = self.heap.alloc_string(s)?;
                Value::Reference(r)
            }
            other => {
                return Err(InterpError::TypeMismatch {
                    message: format!("unsupported ConstantValue {}", other.kind_name()),
                });
            }
        })
    }

    fn clinit_to_value(&mut self, v: &ClinitValue) -> Result<Value, InterpError> {
        Ok(match v {
            ClinitValue::Int(i) => Value::Int(*i),
            ClinitValue::Long(l) => Value::Long(*l),
            ClinitValue::Float(f) => Value::Float(*f),
            ClinitValue::Double(d) => Value::Double(*d),
            ClinitValue::Null => Value::Null,
            ClinitValue::Reference(s) => {
                // minimal clinit đẩy Reference cho string/class; không có Class object → string.
                let r = self.heap.alloc_string(s.clone())?;
                Value::Reference(r)
            }
        })
    }

    /// Tên class đã nạp.
    fn class_file(&self, name: &str) -> Result<&ClassFile, InterpError> {
        self.classes
            .get(name)
            .ok_or_else(|| InterpError::ClassNotFound {
                name: name.to_owned(),
            })
    }

    /// Super class internal name.
    fn super_name(&self, class_name: &str) -> Result<Option<String>, InterpError> {
        let cf = self.class_file(class_name)?;
        Ok(cf.super_class_name()?.map(|s| s.to_string()))
    }

    /// Interfaces internal name.
    fn interface_names(&self, class_name: &str) -> Result<Vec<String>, InterpError> {
        let cf = self.class_file(class_name)?;
        Ok(cf
            .interface_names()?
            .into_iter()
            .map(|s| s.to_string())
            .collect())
    }

    /// `sub` là subtype `target` (class + interface + java/lang/Object)?
    #[must_use]
    pub fn is_subclass_of(&self, sub: &str, target: &str) -> bool {
        if sub == target || target == "java/lang/Object" {
            return true;
        }
        // array covariant java/lang/Object xử lý ở instanceof.
        let mut cur = Some(sub.to_owned());
        let mut guard = 0;
        while let Some(c) = cur {
            if c == target {
                return true;
            }
            // interface
            if let Ok(ifaces) = self.interface_names(&c) {
                for i in ifaces {
                    if i == target || self.is_subclass_of(&i, target) {
                        return true;
                    }
                }
            }
            cur = self.super_name(&c).ok().flatten();
            guard += 1;
            if guard > 256 {
                break;
            }
        }
        false
    }

    /// `instanceof`/`checkcast`. `target` internal class name hoặc `[...` array.
    #[must_use]
    pub fn is_instance_of(&self, value: &Value, target: &str) -> bool {
        let r = match value {
            Value::Null => return false,
            Value::Reference(r) => *r,
            _ => return false, // primitive không instanceof
        };
        match self.heap.get(r) {
            Some(HeapEntry::String(_)) => {
                target == "java/lang/String" || target == "java/lang/Object"
            }
            Some(HeapEntry::Object(o)) => self.is_subclass_of(&o.class_name, target),
            Some(HeapEntry::Array(_)) => {
                target == "java/lang/Object"
                    || target.starts_with('[')
                    || target == "java/lang/Cloneable"
                    || target == "java/io/Serializable"
            }
            None => false,
        }
    }

    /// Tìm method trong class + super + interface. Trả (defining class, method clone).
    fn find_method(
        &self,
        class_name: &str,
        name: &str,
        descriptor: &str,
    ) -> Option<(String, MethodInfo)> {
        let mut cur = Some(class_name.to_owned());
        let mut guard = 0;
        while let Some(c) = cur {
            if let Ok(cf) = self.class_file(&c) {
                for m in &cf.methods {
                    let mn = m.name(&cf.constant_pool).ok()?;
                    let md = m.descriptor(&cf.constant_pool).ok()?;
                    if mn.as_str() == name && md.as_str() == descriptor {
                        return Some((c.clone(), m.clone()));
                    }
                }
                // interface methods
                if let Ok(ifaces) = self.interface_names(&c) {
                    for i in ifaces {
                        if let Some(found) = self.find_method(&i, name, descriptor) {
                            return Some(found);
                        }
                    }
                }
                cur = cf.super_class_name().ok().flatten().map(|s| s.to_string());
            } else {
                cur = None;
            }
            guard += 1;
            if guard > 256 {
                break;
            }
        }
        None
    }

    /// Field lookup trong class + super (keyed tên).
    fn find_field_type(&self, class_name: &str, name: &str) -> Option<Type> {
        let mut cur = Some(class_name.to_owned());
        let mut guard = 0;
        while let Some(c) = cur {
            if let Ok(cf) = self.class_file(&c) {
                for f in &cf.fields {
                    if let Ok(fn_) = f.name(&cf.constant_pool)
                        && fn_.as_str() == name
                    {
                        let desc = f.descriptor(&cf.constant_pool).ok()?;
                        return parse_field_type(desc.as_str()).ok();
                    }
                }
                cur = cf.super_class_name().ok().flatten().map(|s| s.to_string());
            } else {
                cur = None;
            }
            guard += 1;
            if guard > 256 {
                break;
            }
        }
        None
    }

    /// Instance field default map cho `new`.
    fn default_instance_fields(&self, class_name: &str) -> BTreeMap<String, Value> {
        let mut out = BTreeMap::new();
        let mut cur = Some(class_name.to_owned());
        let mut guard = 0;
        while let Some(c) = cur {
            if let Ok(cf) = self.class_file(&c) {
                for f in &cf.fields {
                    if f.access_flags.is_static() {
                        continue;
                    }
                    if let Ok(fn_) = f.name(&cf.constant_pool) {
                        let ty = f
                            .descriptor(&cf.constant_pool)
                            .ok()
                            .and_then(|d| parse_field_type(d.as_str()).ok())
                            .unwrap_or(Type::Int);
                        out.entry(fn_.to_string())
                            .or_insert_with(|| ty.default_value());
                    }
                }
                cur = cf.super_class_name().ok().flatten().map(|s| s.to_string());
            } else {
                cur = None;
            }
            guard += 1;
            if guard > 256 {
                break;
            }
        }
        out
    }

    /// Class runtime của reference.
    fn class_of_value(&self, v: &Value) -> Option<String> {
        let r = v.as_reference().ok()??;
        match self.heap.get(r) {
            Some(HeapEntry::Object(o)) => Some(o.class_name.clone()),
            Some(HeapEntry::String(_)) => Some("java/lang/String".to_owned()),
            Some(HeapEntry::Array(_)) => Some("java/lang/Object".to_owned()),
            None => None,
        }
    }
}

/// Kiểu dispatch cho [`Vm::invoke_virtual`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvokeKindKind {
    /// `invokevirtual`.
    Virtual,
    /// `invokespecial`.
    Special,
}

/// Chuẩn hóa tên class (`.`→`/`, trim).
fn normalize_class(name: &str) -> String {
    name.trim().replace('.', "/")
}
