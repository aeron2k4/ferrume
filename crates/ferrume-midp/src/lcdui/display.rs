use std::collections::VecDeque;

use ferrume_core::{EventQueue, InputEvent};
use ferrume_gfx::Rect;
use ferrume_jvm::interpreter::InvokeKindKind;

use super::*;
mod game_canvas;

const DISPLAY: &str = "javax/microedition/lcdui/Display";
const DISPLAYABLE: &str = "javax/microedition/lcdui/Displayable";
const CANVAS: &str = "javax/microedition/lcdui/Canvas";

/// Host-selected device capabilities. Key order is up, down, left, right, fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceProfile {
    pub width: i32,
    pub height: i32,
    pub resizable: bool,
    pub keys: [i32; 5],
    pub heap_slots: usize,
    pub audio: bool,
}

impl DeviceProfile {
    pub const FIXED: Self = Self {
        width: 240,
        height: 320,
        resizable: false,
        keys: [-1, -2, -3, -4, -5],
        heap_slots: 1_000_000,
        audio: true,
    };
    pub const RESIZABLE: Self = Self {
        resizable: true,
        ..Self::FIXED
    };

    /// Apply before starting the MIDlet. Device keys must be distinct negative codes.
    pub fn install(self, vm: &mut Vm<'_>) -> Result<DisplayHandle, InterpError> {
        if self.heap_slots == 0
            || self.keys.iter().enumerate().any(|(i, key)| {
                *key >= 0 || (-9..=-6).contains(key) || self.keys[..i].contains(key)
            })
        {
            return Err(illegal(vm));
        }
        let handle = DisplayHandle::install(vm, self.width, self.height)?;
        vm.set_heap_capacity(self.heap_slots);
        vm.set_native_state(self);
        Ok(handle)
    }
}

fn profile(vm: &Vm<'_>) -> DeviceProfile {
    vm.native_state::<DeviceProfile>()
        .copied()
        .unwrap_or(DeviceProfile::FIXED)
}

struct DisplayState {
    display: Value,
    current: Value,
    requested: Option<Value>,
    serials: VecDeque<Value>,
    framebuffer: ImageData,
    dirty: Option<Rect>,
    painting: bool,
    dispatching: bool,
    revision: u64,
    paints: u64,
}

/// One MIDlet display per VM. The host pumps callbacks on the VM's event thread.
/// Pixel storage and Java objects remain independent of window/GPU resources.
#[derive(Clone)]
pub struct DisplayHandle(Rc<RefCell<DisplayState>>);

impl DisplayHandle {
    /// Install LCDUI before application classes load and choose logical pixels.
    pub fn install(vm: &mut Vm<'_>, width: i32, height: i32) -> Result<Self, InterpError> {
        super::register(vm)?;
        let handle = state(vm)?;
        handle.resize(vm, width, height)?;
        Ok(handle)
    }

    /// Borrow an installed display without creating or resetting it.
    #[must_use]
    pub fn from_vm(vm: &Vm<'_>) -> Option<Self> {
        vm.native_state::<Self>().cloned()
    }

    /// Snapshot of the last painted framebuffer in row-major ARGB.
    #[must_use]
    pub fn framebuffer(&self) -> Image {
        self.0.borrow().framebuffer.borrow().snapshot()
    }

    /// Logical Canvas dimensions, independent of host window scale.
    #[must_use]
    pub fn size(&self) -> (i32, i32) {
        let state = self.0.borrow();
        let image = state.framebuffer.borrow();
        (image.width(), image.height())
    }

    /// Changes after a paint or a logical resize; hosts may skip duplicate uploads.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.0.borrow().revision
    }

    pub(crate) fn paint_count(&self) -> u64 {
        self.0.borrow().paints
    }

    /// The host can deliver printable characters while a text editor has focus.
    pub fn accepts_text(&self, vm: &Vm<'_>) -> bool {
        screen::accepts_text(vm, &self.0.borrow().current)
    }

    /// Resize the logical display. Notify the current Canvas on the next pump.
    pub fn resize(&self, vm: &mut Vm<'_>, width: i32, height: i32) -> Result<(), InterpError> {
        self.check_vm(vm)?;
        if self.size() == (width, height) {
            return Ok(());
        }
        let image = Image::new(width, height).map_err(|e| gfx_error(vm, e))?;
        let mut state = self.0.borrow_mut();
        *state.framebuffer.borrow_mut() = image;
        state.dirty = Some(Rect::new(0, 0, i64::from(width), i64::from(height)));
        state.revision = state.revision.wrapping_add(1);
        Ok(())
    }

    /// Deliver a bounded batch of FIFO input, one repaint, then queued Runnables.
    /// Work enqueued by callbacks is left for the next pump, avoiding starvation.
    pub fn pump(&self, vm: &mut Vm<'_>, events: &mut EventQueue) -> Result<(), InterpError> {
        self.check_vm(vm)?;
        if self.0.borrow().dispatching {
            return Ok(());
        }
        self.0.borrow_mut().dispatching = true;
        let result = self.pump_inner(vm, events);
        self.0.borrow_mut().dispatching = false;
        result
    }

    fn pump_inner(&self, vm: &mut Vm<'_>, events: &mut EventQueue) -> Result<(), InterpError> {
        self.transition(vm)?;
        let current = self.0.borrow().current.clone();
        if screen::alert::expired(vm, &current) {
            screen::alert::dismiss(vm, &current, 0)?;
            self.transition(vm)?;
        }
        for _ in 0..events.len() {
            let Some(event) = events.pop() else {
                break;
            };
            let current = self.0.borrow().current.clone();
            if current != Value::Null || matches!(event, InputEvent::Resize { .. }) {
                let (name, args) = match event {
                    InputEvent::Resize { width, height } => {
                        if profile(vm).resizable && width > 0 && height > 0 {
                            self.resize(vm, width, height)?;
                            self.transition(vm)?;
                        }
                        continue;
                    }
                    event if vm.is_instance_of(&current, screen::SCREEN) => {
                        screen::input(vm, &current, event)?;
                        self.transition(vm)?;
                        continue;
                    }
                    event if game_canvas::consume(vm, &current, &event) => continue,
                    InputEvent::KeyPressed(key) => ("keyPressed", vec![Value::Int(key)]),
                    InputEvent::KeyRepeated(key) => ("keyRepeated", vec![Value::Int(key)]),
                    InputEvent::KeyReleased(key) => ("keyReleased", vec![Value::Int(key)]),
                    InputEvent::PointerPressed { x, y } => {
                        ("pointerPressed", vec![Value::Int(x), Value::Int(y)])
                    }
                    InputEvent::PointerDragged { x, y } => {
                        ("pointerDragged", vec![Value::Int(x), Value::Int(y)])
                    }
                    InputEvent::PointerReleased { x, y } => {
                        ("pointerReleased", vec![Value::Int(x), Value::Int(y)])
                    }
                };
                let descriptor = if args.len() == 1 { "(I)V" } else { "(II)V" };
                callback(vm, &current, name, descriptor, args)?;
            }
            self.transition(vm)?;
        }
        self.paint(vm)?;
        let count = self.0.borrow().serials.len();
        for _ in 0..count {
            let Some(runnable) = self.0.borrow_mut().serials.pop_front() else {
                break;
            };
            let result = vm.invoke_virtual(
                "java/lang/Runnable",
                "run",
                "()V",
                runnable.clone(),
                vec![],
                InvokeKindKind::Virtual,
            );
            vm.release_external_root(&runnable);
            result?;
            self.transition(vm)?;
        }
        Ok(())
    }

    fn transition(&self, vm: &mut Vm<'_>) -> Result<(), InterpError> {
        let requested = self.0.borrow_mut().requested.take();
        if let Some(next) = requested {
            let previous = self.0.borrow().current.clone();
            if vm.is_instance_of(&next, screen::alert::ALERT) {
                screen::alert::start(vm, &next);
            }
            if next != previous {
                if vm.is_instance_of(&previous, screen::alert::ALERT) {
                    set_field(vm, &previous, "$return", Value::Null);
                }
                // The pending root becomes the current root before callbacks.
                self.0.borrow_mut().current = next.clone();
                vm.release_external_root(&previous);
                self.0.borrow_mut().dirty = Some(self.full_rect());
                if vm.is_instance_of(&previous, CANVAS) {
                    game_canvas::clear(vm, &previous);
                    callback(vm, &previous, "hideNotify", "()V", vec![])?;
                }
                self.notify_size(vm, &next)?;
                if vm.is_instance_of(&next, CANVAS) {
                    callback(vm, &next, "showNotify", "()V", vec![])?;
                }
            } else {
                vm.release_external_root(&next);
            }
        }
        let current = self.0.borrow().current.clone();
        if current != Value::Null {
            self.notify_size(vm, &current)?;
        }
        Ok(())
    }

    fn notify_size(&self, vm: &mut Vm<'_>, canvas: &Value) -> Result<(), InterpError> {
        let (width, height) = self.size();
        if field(vm, canvas, "$width") != Value::Int(width)
            || field(vm, canvas, "$height") != Value::Int(height)
        {
            set_field(vm, canvas, "$width", Value::Int(width));
            set_field(vm, canvas, "$height", Value::Int(height));
            game_canvas::resize(vm, canvas, width, height)?;
            callback(
                vm,
                canvas,
                "sizeChanged",
                "(II)V",
                vec![Value::Int(width), Value::Int(height)],
            )?;
        }
        Ok(())
    }

    fn paint(&self, vm: &mut Vm<'_>) -> Result<(), InterpError> {
        let (canvas, target, dirty) = {
            let mut state = self.0.borrow_mut();
            if state.painting || state.current == Value::Null {
                return Ok(());
            }
            let Some(dirty) = state.dirty.take() else {
                return Ok(());
            };
            (state.current.clone(), state.framebuffer.clone(), dirty)
        };
        if dirty.is_empty() {
            return Ok(());
        }
        let (width, height) = self.size();
        if vm.is_instance_of(&canvas, screen::SCREEN) {
            screen::paint(vm, &canvas, &mut target.borrow_mut())?;
            let mut state = self.0.borrow_mut();
            state.paints = state.paints.wrapping_add(1);
            state.revision = state.revision.wrapping_add(1);
            return Ok(());
        }
        let graphics = new_graphics(
            vm,
            Graphics::with_clip(width, height, dirty),
            target,
            Value::Null,
        )?;
        let data = payload::<GraphicsData>(vm, &graphics)?;
        self.0.borrow_mut().painting = true;
        let result = callback(
            vm,
            &canvas,
            "paint",
            "(Ljavax/microedition/lcdui/Graphics;)V",
            vec![graphics],
        );
        data.borrow_mut().active = false;
        let mut state = self.0.borrow_mut();
        state.painting = false;
        if result.is_ok() {
            state.paints = state.paints.wrapping_add(1);
        }
        state.revision = state.revision.wrapping_add(1);
        result.map(|_| ())
    }

    fn full_rect(&self) -> Rect {
        let (width, height) = self.size();
        Rect::new(0, 0, i64::from(width), i64::from(height))
    }

    fn request_repaint(&self, canvas: &Value, rect: Rect) {
        let rect = rect.intersect(self.full_rect());
        if rect.is_empty() {
            return;
        }
        let mut state = self.0.borrow_mut();
        if state.current == *canvas {
            state.dirty = Some(state.dirty.map_or(rect, |dirty| dirty.union(rect)));
        }
    }

    fn check_vm(&self, vm: &Vm<'_>) -> Result<(), InterpError> {
        if vm
            .native_state::<Self>()
            .is_some_and(|other| Rc::ptr_eq(&self.0, &other.0))
        {
            Ok(())
        } else {
            Err(error("display belongs to another VM"))
        }
    }
}

pub(super) fn register(vm: &mut Vm<'_>) -> Result<(), InterpError> {
    const FINAL: u16 = ACC_PUBLIC | ACC_FINAL;
    register_class(
        vm,
        DISPLAY,
        &[
            ("COLOR_BACKGROUND", 0),
            ("COLOR_FOREGROUND", 1),
            ("COLOR_HIGHLIGHTED_BACKGROUND", 2),
            ("COLOR_HIGHLIGHTED_FOREGROUND", 3),
            ("COLOR_BORDER", 4),
            ("COLOR_HIGHLIGHTED_BORDER", 5),
            ("LIST_ELEMENT", 1),
            ("CHOICE_GROUP_ELEMENT", 2),
            ("ALERT", 3),
        ],
        &[
            (
                "getDisplay",
                "(Ljavax/microedition/midlet/MIDlet;)Ljavax/microedition/lcdui/Display;",
                get_display,
                ACC_PUBLIC | ACC_STATIC,
            ),
            (
                "getCurrent",
                "()Ljavax/microedition/lcdui/Displayable;",
                get_current,
                ACC_PUBLIC,
            ),
            (
                "setCurrent",
                "(Ljavax/microedition/lcdui/Displayable;)V",
                set_current,
                ACC_PUBLIC,
            ),
            (
                "setCurrent",
                "(Ljavax/microedition/lcdui/Alert;Ljavax/microedition/lcdui/Displayable;)V",
                set_current,
                ACC_PUBLIC,
            ),
            (
                "callSerially",
                "(Ljava/lang/Runnable;)V",
                call_serially,
                ACC_PUBLIC,
            ),
            ("isColor", "()Z", yes, ACC_PUBLIC),
            ("numColors", "()I", colors, ACC_PUBLIC),
            ("numAlphaLevels", "()I", alpha_levels, ACC_PUBLIC),
            ("getColor", "(I)I", ui_color, ACC_PUBLIC),
            ("getBorderStyle", "(Z)I", zero, ACC_PUBLIC),
            ("flashBacklight", "(I)Z", unsupported_effect, ACC_PUBLIC),
            ("vibrate", "(I)Z", unsupported_effect, ACC_PUBLIC),
            ("getBestImageWidth", "(I)I", best_image, ACC_PUBLIC),
            ("getBestImageHeight", "(I)I", best_image, ACC_PUBLIC),
        ],
    );
    register_type(
        vm,
        DISPLAYABLE,
        "java/lang/Object",
        ACC_PUBLIC | ACC_SUPER | ACC_ABSTRACT,
        &[],
        &[
            ("<init>", "()V", noop, ACC_PROTECTED),
            ("getWidth", "()I", width, ACC_PUBLIC),
            ("getHeight", "()I", height, ACC_PUBLIC),
            ("isShown", "()Z", is_shown, ACC_PUBLIC),
            ("getTitle", "()Ljava/lang/String;", title, ACC_PUBLIC),
            ("setTitle", "(Ljava/lang/String;)V", set_title, ACC_PUBLIC),
            (
                "addCommand",
                "(Ljavax/microedition/lcdui/Command;)V",
                screen::add_command,
                ACC_PUBLIC,
            ),
            (
                "removeCommand",
                "(Ljavax/microedition/lcdui/Command;)V",
                screen::remove_command,
                ACC_PUBLIC,
            ),
            (
                "setCommandListener",
                "(Ljavax/microedition/lcdui/CommandListener;)V",
                screen::listener,
                ACC_PUBLIC,
            ),
            ("sizeChanged", "(II)V", noop, ACC_PROTECTED),
        ],
    );
    register_type(
        vm,
        CANVAS,
        DISPLAYABLE,
        ACC_PUBLIC | ACC_SUPER | ACC_ABSTRACT,
        &[
            ("UP", 1),
            ("LEFT", 2),
            ("RIGHT", 5),
            ("DOWN", 6),
            ("FIRE", 8),
            ("GAME_A", 9),
            ("GAME_B", 10),
            ("GAME_C", 11),
            ("GAME_D", 12),
            ("KEY_NUM0", 48),
            ("KEY_NUM1", 49),
            ("KEY_NUM2", 50),
            ("KEY_NUM3", 51),
            ("KEY_NUM4", 52),
            ("KEY_NUM5", 53),
            ("KEY_NUM6", 54),
            ("KEY_NUM7", 55),
            ("KEY_NUM8", 56),
            ("KEY_NUM9", 57),
            ("KEY_STAR", 42),
            ("KEY_POUND", 35),
        ],
        &[
            ("<init>", "()V", noop, ACC_PROTECTED),
            (
                "paint",
                "(Ljavax/microedition/lcdui/Graphics;)V",
                noop,
                ACC_PROTECTED | ACC_ABSTRACT,
            ),
            ("showNotify", "()V", noop, ACC_PROTECTED),
            ("hideNotify", "()V", noop, ACC_PROTECTED),
            ("keyPressed", "(I)V", noop, ACC_PROTECTED),
            ("keyRepeated", "(I)V", noop, ACC_PROTECTED),
            ("keyReleased", "(I)V", noop, ACC_PROTECTED),
            ("pointerPressed", "(II)V", noop, ACC_PROTECTED),
            ("pointerDragged", "(II)V", noop, ACC_PROTECTED),
            ("pointerReleased", "(II)V", noop, ACC_PROTECTED),
            ("repaint", "()V", repaint_all, FINAL),
            ("repaint", "(IIII)V", repaint, FINAL),
            ("serviceRepaints", "()V", service_repaints, FINAL),
            ("hasPointerEvents", "()Z", yes, ACC_PUBLIC),
            ("hasPointerMotionEvents", "()Z", yes, ACC_PUBLIC),
            ("hasRepeatEvents", "()Z", yes, ACC_PUBLIC),
            ("isDoubleBuffered", "()Z", yes, ACC_PUBLIC),
            ("getGameAction", "(I)I", game_action, ACC_PUBLIC),
            ("getKeyCode", "(I)I", key_code, ACC_PUBLIC),
            ("getKeyName", "(I)Ljava/lang/String;", key_name, ACC_PUBLIC),
            ("setFullScreenMode", "(Z)V", noop, ACC_PUBLIC),
        ],
    );
    game_canvas::register(vm);
    let device = profile(vm);
    let framebuffer = Image::new(device.width, device.height).map_err(|e| gfx_error(vm, e))?;
    vm.set_native_state(DisplayHandle(Rc::new(RefCell::new(DisplayState {
        display: Value::Null,
        current: Value::Null,
        requested: None,
        serials: VecDeque::new(),
        framebuffer: Rc::new(RefCell::new(framebuffer)),
        dirty: None,
        painting: false,
        dispatching: false,
        revision: 0,
        paints: 0,
    }))));
    Ok(())
}

pub(super) fn reset(vm: &mut Vm<'_>) {
    let Some(handle) = DisplayHandle::from_vm(vm) else {
        return;
    };
    let mut state = handle.0.borrow_mut();
    vm.release_external_root(&state.display);
    vm.release_external_root(&state.current);
    if let Some(pending) = state.requested.take() {
        vm.release_external_root(&pending);
    }
    for runnable in state.serials.drain(..) {
        vm.release_external_root(&runnable);
    }
    state.display = Value::Null;
    state.current = Value::Null;
    state.dirty = None;
}

fn state(vm: &Vm<'_>) -> Result<DisplayHandle, InterpError> {
    DisplayHandle::from_vm(vm).ok_or_else(|| error("LCDUI display not installed"))
}

fn callback(
    vm: &mut Vm<'_>,
    canvas: &Value,
    name: &str,
    descriptor: &str,
    args: Vec<Value>,
) -> NativeResult {
    vm.invoke_virtual(
        if name == "sizeChanged" {
            DISPLAYABLE
        } else {
            CANVAS
        },
        name,
        descriptor,
        canvas.clone(),
        args,
        InvokeKindKind::Virtual,
    )
}

fn noop(_: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(Value::Null)
}
fn yes(_: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(Value::Int(1))
}
fn zero(_: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(Value::Int(0))
}
fn colors(_: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(Value::Int(1 << 24))
}
fn alpha_levels(_: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(Value::Int(256))
}
fn unsupported_effect(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    if int(args, 1)? < 0 {
        return Err(illegal(vm));
    }
    Ok(Value::Int(0))
}
fn best_image(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    if !(1..=3).contains(&int(args, 1)?) {
        return Err(illegal(vm));
    }
    Ok(Value::Int(0))
}
fn ui_color(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let colors = [0xffffff, 0, 0x336699, 0xffffff, 0x808080, 0x003366];
    let index = int(args, 1)?;
    Ok(Value::Int(
        *colors.get(index as usize).ok_or_else(|| illegal(vm))?,
    ))
}
fn get_display(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    reference(&args[0])?;
    let handle = state(vm)?;
    let existing = handle.0.borrow().display.clone();
    if existing != Value::Null {
        return Ok(existing);
    }
    let display = vm.new_object(DISPLAY)?;
    set_field(vm, &display, "$midlet", args[0].clone());
    vm.retain_external_root(&display);
    handle.0.borrow_mut().display = display.clone();
    Ok(display)
}
fn get_current(vm: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(state(vm)?.0.borrow().current.clone())
}
pub(super) fn set_current(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    if args.len() == 3 {
        reference(&args[1])?;
        reference(&args[2])?;
    }
    // A null argument is only a background request; this host keeps foreground.
    if args[1] == Value::Null {
        return Ok(Value::Null);
    }
    if !vm.is_instance_of(&args[1], CANVAS) && !vm.is_instance_of(&args[1], screen::SCREEN) {
        return Err(illegal(vm));
    }
    let handle = state(vm)?;
    if vm.is_instance_of(&args[1], screen::alert::ALERT) {
        let next = args
            .get(2)
            .cloned()
            .unwrap_or_else(|| handle.0.borrow().current.clone());
        if vm.is_instance_of(&next, screen::alert::ALERT) {
            return Err(illegal(vm));
        }
        set_field(vm, &args[1], "$return", next);
    }
    vm.retain_external_root(&args[1]);
    if let Some(old) = handle.0.borrow_mut().requested.replace(args[1].clone()) {
        vm.release_external_root(&old);
    }
    Ok(Value::Null)
}
fn call_serially(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    reference(&args[1])?;
    vm.retain_external_root(&args[1]);
    state(vm)?.0.borrow_mut().serials.push_back(args[1].clone());
    Ok(Value::Null)
}
fn width(vm: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(Value::Int(state(vm)?.size().0))
}
fn height(vm: &mut Vm<'_>, _: &[Value]) -> NativeResult {
    Ok(Value::Int(state(vm)?.size().1))
}
fn is_shown(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(i32::from(
        state(vm)?.0.borrow().current == args[0],
    )))
}
fn title(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(field(vm, &args[0], "$title"))
}
fn set_title(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    set_field(vm, &args[0], "$title", args[1].clone());
    refresh(vm, &args[0])
}
pub(super) fn refresh(vm: &Vm<'_>, object: &Value) -> NativeResult {
    let handle = state(vm)?;
    let owner = field(vm, object, "$owner");
    handle.request_repaint(
        if owner == Value::Null { object } else { &owner },
        handle.full_rect(),
    );
    Ok(Value::Null)
}
fn repaint_all(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let handle = state(vm)?;
    handle.request_repaint(&args[0], handle.full_rect());
    Ok(Value::Null)
}
fn repaint(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    state(vm)?.request_repaint(
        &args[0],
        Rect::new(
            i64::from(int(args, 1)?),
            i64::from(int(args, 2)?),
            i64::from(int(args, 3)?),
            i64::from(int(args, 4)?),
        ),
    );
    Ok(Value::Null)
}
fn service_repaints(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let handle = state(vm)?;
    if handle.0.borrow().current == args[0] {
        handle.paint(vm)?;
    }
    Ok(Value::Null)
}

fn standard_key(vm: &mut Vm<'_>, key: i32) -> Result<i32, InterpError> {
    if let Some(index) = profile(vm).keys.iter().position(|&code| code == key) {
        Ok(-1 - index as i32)
    } else if matches!(key, -9..=-6 | 35 | 42 | 48..=57) {
        Ok(key)
    } else {
        Err(illegal(vm))
    }
}
fn game_action(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let key = standard_key(vm, int(args, 1)?)?;
    Ok(Value::Int(action(key)))
}
fn action(key: i32) -> i32 {
    match key {
        -1 | 50 => 1,
        -2 | 56 => 6,
        -3 | 52 => 2,
        -4 | 54 => 5,
        -5 | 53 => 8,
        -6 | 49 => 9,
        -7 | 51 => 10,
        -8 | 55 => 11,
        -9 | 57 => 12,
        _ => 0,
    }
}
fn key_code(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(match int(args, 1)? {
        1 => profile(vm).keys[0],
        6 => profile(vm).keys[1],
        2 => profile(vm).keys[2],
        5 => profile(vm).keys[3],
        8 => profile(vm).keys[4],
        9 => 49,
        10 => 51,
        11 => 55,
        12 => 57,
        _ => return Err(illegal(vm)),
    }))
}
fn key_name(vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    let key = standard_key(vm, int(args, 1)?)?;
    let name = match key {
        -1 => "Up".into(),
        -2 => "Down".into(),
        -3 => "Left".into(),
        -4 => "Right".into(),
        -5 => "Fire".into(),
        -6 => "Soft 1".into(),
        -7 => "Soft 2".into(),
        -8 => "Clear".into(),
        -9 => "Back".into(),
        _ => char::from_u32(key as u32).unwrap().to_string(),
    };
    Ok(Value::Reference(vm.heap_mut().alloc_string(name)?))
}
