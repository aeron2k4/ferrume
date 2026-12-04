//! Heap arena + GC mark-sweep (issue #8).
//!
//! Mỗi [`Vm`](super::Vm) sở hữu **một** [`Heap`] riêng. Không hai hệ heap
//! song song. **Không `unsafe`.**
//!
//! # Handle
//! Tham chiếu object bằng [`ObjRef`] (index slot), **không con trỏ thô**.
//! Slot trong arena có thể được tái sử dụng sau khi GC sweep; [`ObjRef`]
//! chỉ hợp lệ khi object còn live và không bị GC giữa các lần dùng. GC chỉ
//! chạy ở *điểm an toàn* (xem [`super::Vm`] `safe_point`) nên `ObjRef` không
//! trỏ vào slot vừa bị sweep trong khi đang dùng.
//!
//! # Bump allocation
//! Cấp phát bump vào ô trống kế tiếp [`Heap::slots`]; khi hết slot trống đẩy
//! slot mới vào cuối (append). Sau sweep, slot bị sweep đẩy vào `free` để
//! **tái sử dụng**. Không `malloc`/`free` per object; không `unsafe`.
//!
//! # Trần heap (`capacity`)
//! Số slot **đang live** tối đa ([`Heap::live`] <= [`Heap::capacity`]).
//! Mỗi instance một arena riêng với trần riêng ([`Heap::with_capacity`],
//! [`Heap::set_capacity`]). `newarray`/`anewarray` kiểm tra `len` trước khi
//! cấp phát. Vượt trần → [`OutOfMemory`], **không sập tiến trình**; người
//! gọi (interpreter) ném `java/lang/OutOfMemoryError` qua exception table.
//!
//! # Mark-sweep thế hệ đơn
//! Một heap một đời (single-generation). [`Heap::mark_sweep`] chỉ chạy ở điểm
//! an toàn; `roots` do [`super::Vm`] thu thập (frame locals + operand stack +
//! static + current thread + monitor + reserved). Mark đệ quy qua field/element
//! reference; sweep xoá slot không mark. **Không GC đồng thời, không nhiều
//! tầng thế hệ, không tối ưu hiệu năng GC.**
//!
//! Object instance field keyed theo **tên field**. Array element 1 slot/value.

use std::collections::BTreeMap;

use super::value::{ObjRef, Value};

/// Class `java.lang.OutOfMemoryError` (đã có trong classlib #7).
pub const OOM_CLASS: &str = "java/lang/OutOfMemoryError";

/// Trần mặc định (số slot live) cho một [`Heap`].
pub const DEFAULT_CAPACITY: usize = 1_000_000;

/// Hết heap. Không sập; interpreter đổi sang `java/lang/OutOfMemoryError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfMemory;

/// Object instance: tên class + instance field.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// Tên class internal `a/b/C`.
    pub class_name: String,
    /// Instance field (keyed tên) — giá trị hiện tại.
    pub fields: BTreeMap<String, Value>,
}

/// Loại phần tử mảng (JVMS `newarray` type + `anewarray` reference).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrayKind {
    /// `boolean`.
    Boolean,
    /// `byte`.
    Byte,
    /// `char`.
    Char,
    /// `short`.
    Short,
    /// `int`.
    Int,
    /// `long`.
    Long,
    /// `float`.
    Float,
    /// `double`.
    Double,
    /// Reference/array; `component` = tên class hoặc descriptor mảng con.
    Reference,
}

/// Object mảng.
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    /// Loại phần tử.
    pub kind: ArrayKind,
    /// Tên class component nếu `Reference` (vd `java/lang/Object`, `I`, `[I`).
    pub component: Option<String>,
    /// Phần tử; default theo kind khi cấp phát.
    pub elements: Vec<Value>,
}

/// Một ô heap.
#[derive(Clone, Debug, PartialEq)]
pub enum HeapEntry {
    /// Object instance.
    Object(Object),
    /// Mảng.
    Array(Array),
    /// `java/lang/String` constant/value.
    String(String),
}

/// Ô trong arena.
#[derive(Clone, Debug, PartialEq)]
enum Slot {
    /// Đã sweep / chưa dùng; tái sử dụng.
    Free,
    /// Đang live.
    Used(HeapEntry),
}

/// Heap arena + mark-sweep. Một [`Heap`] mỗi instance.
#[derive(Clone, Debug)]
pub struct Heap {
    /// Bump arena; `Free` ô tái sử dụng.
    slots: Vec<Slot>,
    /// Slot `Free` khả dụng (LIFO).
    free: Vec<usize>,
    /// Số slot `Used` (không tính `reserved_oom`).
    live: usize,
    /// Trần số slot live.
    capacity: usize,
    /// Object `java/lang/OutOfMemoryError` dự trữ (luôn live, luôn root).
    reserved_oom: Box<HeapEntry>,
    /// Số lần GC đã chạy (stat/inspection).
    gc_count: usize,
    /// Số slot đã sweep tổng (stat/inspection).
    swept_total: usize,
}

impl Default for Heap {
    fn default() -> Self {
        Self::new()
    }
}

impl Heap {
    /// Heap rỗng, trần [`DEFAULT_CAPACITY`], có object OOM dự trữ.
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_CAPACITY)
    }

    /// Heap rỗng với trần `capacity` slot live (tối thiểu 1).
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let reserved_oom = Box::new(HeapEntry::Object(Object {
            class_name: OOM_CLASS.to_owned(),
            fields: BTreeMap::new(),
        }));
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            live: 0,
            capacity: capacity.max(1),
            reserved_oom,
            gc_count: 0,
            swept_total: 0,
        }
    }

    /// Trần slot live.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Đặt trần (tối thiểu 1). Không tự GC; kiểm tra ở lần cấp phát kế tiếp.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.max(1);
    }

    /// Số slot live (đang dùng).
    #[must_use]
    pub fn live(&self) -> usize {
        self.live
    }

    /// Số ô đã từng cấp phát trong arena (không giảm khi sweep; slot tái sử dụng).
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Không còn object live nào.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// Số lần GC mark-sweep đã chạy.
    #[must_use]
    pub fn gc_count(&self) -> usize {
        self.gc_count
    }

    /// Tổng số slot đã sweep.
    #[must_use]
    pub fn swept_total(&self) -> usize {
        self.swept_total
    }

    /// Object `java/lang/OutOfMemoryError` dự trữ (luôn hợp lệ, luôn root).
    #[must_use]
    pub fn oom_value(&self) -> Value {
        Value::Reference(OOM_REF)
    }

    /// Lấy ô. `OOM_REF` → object OOM dự trữ.
    #[must_use]
    pub fn get(&self, r: ObjRef) -> Option<&HeapEntry> {
        if r == OOM_REF {
            return Some(self.reserved_oom.as_ref());
        }
        match self.slots.get(r.0)? {
            Slot::Used(e) => Some(e),
            Slot::Free => None,
        }
    }

    /// Lấy ô mutable. Không trả reserved OOM.
    pub fn get_mut(&mut self, r: ObjRef) -> Option<&mut HeapEntry> {
        if r == OOM_REF {
            return None;
        }
        match self.slots.get_mut(r.0)? {
            Slot::Used(e) => Some(e),
            Slot::Free => None,
        }
    }

    /// Duyệt slot `Used` kèm index slot thật (không lọc bỏ `Free` trước).
    pub fn iter_used(&self) -> impl Iterator<Item = (usize, &HeapEntry)> {
        self.slots.iter().enumerate().filter_map(|(i, s)| match s {
            Slot::Used(e) => Some((i, e)),
            Slot::Free => None,
        })
    }

    /// Các slot `Used` (để test/inspect). Không gồm reserved OOM.
    #[must_use]
    pub fn entries(&self) -> Vec<&HeapEntry> {
        self.slots
            .iter()
            .filter_map(|s| match s {
                Slot::Used(e) => Some(e),
                Slot::Free => None,
            })
            .collect()
    }

    /// Cấp phát object. OOM nếu đầy trần.
    pub fn alloc_object(
        &mut self,
        class_name: String,
        fields: BTreeMap<String, Value>,
    ) -> Result<ObjRef, OutOfMemory> {
        self.alloc(HeapEntry::Object(Object { class_name, fields }))
    }

    /// Cấp phát mảng. OOM nếu đầy trần.
    pub fn alloc_array(
        &mut self,
        kind: ArrayKind,
        component: Option<String>,
        elements: Vec<Value>,
    ) -> Result<ObjRef, OutOfMemory> {
        self.alloc(HeapEntry::Array(Array {
            kind,
            component,
            elements,
        }))
    }

    /// Cấp phát string. OOM nếu đầy trần.
    pub fn alloc_string(&mut self, s: String) -> Result<ObjRef, OutOfMemory> {
        self.alloc(HeapEntry::String(s))
    }

    /// Bump allocate vào slot trống; reuse slot đã sweep; OOM nếu `live >= capacity`.
    fn alloc(&mut self, entry: HeapEntry) -> Result<ObjRef, OutOfMemory> {
        if self.live >= self.capacity {
            return Err(OutOfMemory);
        }
        let idx = match self.free.pop() {
            Some(i) => i,
            None => {
                let i = self.slots.len();
                self.slots.push(Slot::Free);
                i
            }
        };
        self.slots[idx] = Slot::Used(entry);
        self.live += 1;
        Ok(ObjRef(idx))
    }

    /// Kiểm tra trước khi dựng `len` phần tử mảng: đủ trần? (tránh cấp phát khổng lồ).
    pub fn check_array_len(&self, len: usize) -> Result<(), OutOfMemory> {
        // Mảng 1 slot + `len` phần tử: tối thiểu cần 1 slot trống.
        if self.live >= self.capacity || len > self.capacity {
            return Err(OutOfMemory);
        }
        Ok(())
    }

    /// Tên class runtime của reference; `None` nếu null; string → `java/lang/String`.
    #[must_use]
    pub fn class_name_of(&self, r: ObjRef) -> Option<String> {
        match self.get(r)? {
            HeapEntry::Object(o) => Some(o.class_name.clone()),
            HeapEntry::Array(_) => None, // array type xử lý riêng ở instanceof
            HeapEntry::String(_) => Some("java/lang/String".to_owned()),
        }
    }

    // ------------------------------------------------------------------
    // GC mark-sweep (thế hệ đơn, không đồng thời). Chỉ gọi ở điểm an toàn.
    // ------------------------------------------------------------------

    /// Mark-sweep. `roots` = mọi [`ObjRef`] còn có thể truy cập (không null).
    /// Slot không mark bị xoá + đẩy `free`. Không move object (handle ổn định).
    pub fn mark_sweep(&mut self, roots: &[ObjRef]) {
        let mut marks = vec![false; self.slots.len()];
        // Reserved OOM luôn live (không nằm trong arena).
        for &root in roots {
            self.mark(root, &mut marks);
        }
        let mut swept = 0usize;
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if let Slot::Used(_) = slot {
                if marks.get(idx).copied().unwrap_or(false) {
                    continue;
                }
                *slot = Slot::Free;
                self.free.push(idx);
                self.live -= 1;
                swept += 1;
            }
        }
        self.gc_count += 1;
        self.swept_total += swept;
    }

    /// Mark `root` + mọi reference tiếp cận được. `marks` song song `slots`.
    fn mark(&self, root: ObjRef, marks: &mut [bool]) {
        if root == OOM_REF {
            return; // reserved, không nằm arena
        }
        let idx = root.0;
        if idx >= self.slots.len() {
            return;
        }
        if marks[idx] {
            return;
        }
        let entry = match &self.slots[idx] {
            Slot::Used(e) => e,
            Slot::Free => return,
        };
        marks[idx] = true;
        // Thu các reference con trước (tránh borrow lồng marks).
        let mut children = Vec::new();
        collect_entry_refs(entry, &mut children);
        for child in children {
            self.mark(child, marks);
        }
    }
}

/// Handle OOM dự trữ. Index đặc biệt ngoài arena (`usize::MAX`).
pub const OOM_REF: ObjRef = ObjRef(usize::MAX);

/// Đẩy mọi [`ObjRef`] trong `value` vào `out`.
fn collect_value_refs(value: &Value, out: &mut Vec<ObjRef>) {
    if let Value::Reference(r) = value {
        out.push(*r);
    }
}

/// Đẩy mọi reference trong `entry`.
fn collect_entry_refs(entry: &HeapEntry, out: &mut Vec<ObjRef>) {
    match entry {
        HeapEntry::Object(o) => {
            for v in o.fields.values() {
                collect_value_refs(v, out);
            }
        }
        HeapEntry::Array(a) => {
            for v in &a.elements {
                collect_value_refs(v, out);
            }
        }
        HeapEntry::String(_) => {}
    }
}

/// Giá trị default của field/array element theo loại (JVMS §2.3).
#[must_use]
pub fn default_value(kind: &ArrayKind) -> Value {
    match kind {
        ArrayKind::Boolean
        | ArrayKind::Byte
        | ArrayKind::Char
        | ArrayKind::Short
        | ArrayKind::Int => Value::Int(0),
        ArrayKind::Long => Value::Long(0),
        ArrayKind::Float => Value::Float(0.0),
        ArrayKind::Double => Value::Double(0.0),
        ArrayKind::Reference => Value::Null,
    }
}
