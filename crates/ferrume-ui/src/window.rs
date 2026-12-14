use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ferrume_core::{EventQueue, InputEvent};
use ferrume_jvm::interpreter::Vm;
use ferrume_midp::lcdui::DisplayHandle;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::device::{Layout, PAD};
use crate::gpu::Presenter;

/// Desktop presentation options. Logical Canvas dimensions belong to LCDUI.
#[derive(Clone, Debug)]
pub struct WindowOptions {
    pub title: String,
    /// Use the full client area for the Canvas and hide the device keypad.
    pub resizable: bool,
    /// Optional finite run for automated window/GPU smoke checks.
    pub frame_limit: Option<u64>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: "FerruME".into(),
            resizable: false,
            frame_limit: None,
        }
    }
}

/// Present a MIDlet framebuffer using winit + wgpu on the calling event thread.
/// Arrow keys, Enter/Space, keypad digits, * and # map to MIDP key codes.
/// F12 saves the original Canvas pixels to a new PNG in the working directory.
pub fn run(vm: &mut Vm<'_>, display: DisplayHandle, options: WindowOptions) -> Result<(), String> {
    if options.frame_limit == Some(0) {
        return Err("frame limit must be positive".into());
    }
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = WindowApp {
        vm,
        display,
        options,
        window: None,
        presenter: None,
        events: EventQueue::new(256),
        pointer: PhysicalPosition::new(0.0, 0.0),
        pointer_down: false,
        touch_id: None,
        keys: Keys::default(),
        frames: 0,
        next_frame: Instant::now(),
        last_tick: Instant::now(),
        error: None,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}

#[derive(Clone, Copy)]
pub(crate) struct Viewport {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Viewport {
    pub(crate) fn new(
        window_width: u32,
        window_height: u32,
        canvas_width: i32,
        canvas_height: i32,
    ) -> Self {
        let scale = (f64::from(window_width) / f64::from(canvas_width))
            .min(f64::from(window_height) / f64::from(canvas_height));
        let width = f64::from(canvas_width) * scale;
        let height = f64::from(canvas_height) * scale;
        Self {
            x: (f64::from(window_width) - width) / 2.0,
            y: (f64::from(window_height) - height) / 2.0,
            width,
            height,
        }
    }

    pub(crate) fn pointer(
        self,
        point: PhysicalPosition<f64>,
        size: (i32, i32),
        clamp: bool,
    ) -> Option<(i32, i32)> {
        if self.width == 0.0 || self.height == 0.0 {
            return None;
        }
        let x = ((point.x - self.x) * f64::from(size.0) / self.width).floor() as i32;
        let y = ((point.y - self.y) * f64::from(size.1) / self.height).floor() as i32;
        if !clamp && (x < 0 || y < 0 || x >= size.0 || y >= size.1) {
            return None;
        }
        Some((x.clamp(0, size.0 - 1), y.clamp(0, size.1 - 1)))
    }
}

#[derive(Default)]
struct Keys {
    // None identifies the single mouse/touch capture. Keep the original logical
    // code until release even if keyboard modifiers change in the meantime.
    held: BTreeMap<Option<PhysicalKey>, i32>,
}

impl Keys {
    fn press(&mut self, source: Option<PhysicalKey>, code: i32) -> Option<InputEvent> {
        if let Some(&held) = self.held.get(&source) {
            return source.map(|_| InputEvent::KeyRepeated(held));
        }
        let first = !self.held.values().any(|&k| k == code);
        self.held.insert(source, code);
        first.then_some(InputEvent::KeyPressed(code))
    }

    fn release(&mut self, source: Option<PhysicalKey>) -> Option<InputEvent> {
        let code = self.held.remove(&source)?;
        (!self.held.values().any(|&k| k == code)).then_some(InputEvent::KeyReleased(code))
    }
}

struct WindowApp<'vm, 'loader> {
    vm: &'vm mut Vm<'loader>,
    display: DisplayHandle,
    options: WindowOptions,
    window: Option<Arc<Window>>,
    presenter: Option<Presenter>,
    events: EventQueue,
    pointer: PhysicalPosition<f64>,
    pointer_down: bool,
    touch_id: Option<u64>,
    keys: Keys,
    frames: u64,
    next_frame: Instant,
    last_tick: Instant,
    error: Option<String>,
}

impl WindowApp<'_, '_> {
    fn layout(&self) -> Layout {
        let size = self.window.as_ref().expect("window created").inner_size();
        Layout::new(size, self.display.size(), self.options.resizable)
    }

    fn enqueue(&mut self, event: InputEvent) {
        let _ = self.events.push(event);
    }

    fn pointer_button(&mut self, pressed: bool) {
        if self.keys.held.contains_key(&None) {
            if !pressed && let Some(event) = self.keys.release(None) {
                self.enqueue(event);
            }
            return;
        }
        if pressed == self.pointer_down {
            return;
        }
        let layout = self.layout();
        if pressed && let Some(code) = layout.key(self.pointer) {
            if let Some(event) = self.keys.press(None, code) {
                self.enqueue(event);
            }
            return;
        }
        if let Some((x, y)) = layout
            .canvas
            .pointer(self.pointer, self.display.size(), !pressed)
        {
            self.pointer_down = pressed;
            self.enqueue(if pressed {
                InputEvent::PointerPressed { x, y }
            } else {
                InputEvent::PointerReleased { x, y }
            });
        }
    }

    fn pointer_move(&mut self, position: PhysicalPosition<f64>) {
        self.pointer = position;
        if self.pointer_down
            && let Some((x, y)) = self
                .layout()
                .canvas
                .pointer(position, self.display.size(), true)
        {
            self.enqueue(InputEvent::PointerDragged { x, y });
        }
    }

    fn draw(&mut self) -> Result<(), String> {
        let millis = self.last_tick.elapsed().as_millis() as u64;
        self.last_tick += Duration::from_millis(millis);
        self.vm.advance_virtual_time(millis);
        self.vm.run_scheduler_slice(8).map_err(|e| e.to_string())?;
        let window = self.window.as_ref().expect("window created");
        let size = window.inner_size();
        if self.options.resizable && size.width > 0 && size.height > 0 {
            // Match the initial 2x zoom. Coalesce resize bursts and retry on a full queue.
            let logical = size.to_logical::<i32>(window.scale_factor() * 2.0);
            let width = logical.width.max(1);
            let height = logical.height.max(1);
            if self.display.size() != (width, height) {
                self.enqueue(InputEvent::Resize { width, height });
            }
        }
        self.display
            .pump(self.vm, &mut self.events)
            .map_err(|e| e.to_string())?;
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        let layout = self.layout();
        if self
            .presenter
            .as_mut()
            .expect("presenter created")
            .present(&self.display.framebuffer(), layout)?
        {
            self.frames += 1;
        }
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, message: String) {
        self.error = Some(message);
        event_loop.exit();
    }
}

impl ApplicationHandler for WindowApp<'_, '_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (width, height) = self.display.size();
        let size = if self.options.resizable {
            LogicalSize::new(width * 2, height * 2)
        } else {
            LogicalSize::new(width.max(PAD.0), height + PAD.1)
        };
        let attributes = Window::default_attributes()
            .with_title(&self.options.title)
            .with_resizable(self.options.resizable)
            .with_inner_size(size);
        match event_loop.create_window(attributes) {
            Ok(window) => {
                let window = Arc::new(window);
                match pollster::block_on(Presenter::new(
                    window.clone(),
                    &self.display.framebuffer(),
                )) {
                    Ok(presenter) => {
                        self.presenter = Some(presenter);
                        self.window = Some(window);
                    }
                    Err(error) => self.fail(event_loop, error),
                }
            }
            Err(error) => self.fail(event_loop, error.to_string()),
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self
            .window
            .as_ref()
            .is_none_or(|window| window.id() != window_id)
        {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => self
                .presenter
                .as_mut()
                .expect("presenter created")
                .resize(size),
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.draw() {
                    self.fail(event_loop, error);
                }
                self.next_frame = Instant::now() + Duration::from_millis(16);
                if self
                    .options
                    .frame_limit
                    .is_some_and(|limit| self.frames >= limit)
                {
                    event_loop.exit();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.logical_key == Key::Named(NamedKey::F12) {
                    if event.state == ElementState::Pressed && !event.repeat {
                        match crate::screenshot::save(&self.display.framebuffer(), ".".as_ref()) {
                            Ok(path) => eprintln!("Screenshot saved to {}", path.display()),
                            Err(error) => eprintln!("Screenshot failed: {error}"),
                        }
                    }
                } else {
                    let source = Some(event.physical_key);
                    let input = match event.state {
                        ElementState::Pressed => {
                            key_code(&event.logical_key, self.display.accepts_text(self.vm))
                                .and_then(|code| self.keys.press(source, code))
                        }
                        ElementState::Released => self.keys.release(source),
                    };
                    if let Some(input) = input {
                        self.enqueue(input);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } if self.touch_id.is_none() => {
                self.pointer_move(position)
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.touch_id.is_none() => self.pointer_button(state == ElementState::Pressed),
            WindowEvent::Touch(touch) => {
                if touch.phase == TouchPhase::Started && self.touch_id.is_none() {
                    self.touch_id = Some(touch.id);
                    self.pointer = touch.location;
                    self.pointer_button(true);
                } else if self.touch_id == Some(touch.id) {
                    self.pointer_move(touch.location);
                    if matches!(touch.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                        self.pointer_button(false);
                        self.touch_id = None;
                    }
                }
            }
            WindowEvent::Focused(false) => {
                while let Some(&source) = self.keys.held.keys().next() {
                    if let Some(event) = self.keys.release(source) {
                        self.enqueue(event);
                    }
                }
                self.pointer_button(false);
                self.touch_id = None;
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // EGL teardown must run while the window and Wayland connection are alive.
        self.presenter = None;
        self.window = None;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            if Instant::now() >= self.next_frame {
                window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
        }
    }
}

fn key_code(key: &Key, editing: bool) -> Option<i32> {
    match key {
        Key::Named(NamedKey::ArrowUp) => Some(-1),
        Key::Named(NamedKey::ArrowDown) => Some(-2),
        Key::Named(NamedKey::ArrowLeft) => Some(-3),
        Key::Named(NamedKey::ArrowRight) => Some(-4),
        Key::Named(NamedKey::Space) if editing => Some(32),
        Key::Named(NamedKey::Enter | NamedKey::Space) => Some(-5),
        Key::Named(NamedKey::F1) => Some(-6),
        Key::Named(NamedKey::F2) => Some(-7),
        Key::Named(NamedKey::Backspace) => Some(-8),
        Key::Named(NamedKey::Escape) => Some(-9),
        Key::Character(text) if text.chars().count() == 1 => text
            .chars()
            .next()
            .filter(|c| editing || c.is_ascii_digit() || matches!(c, '*' | '#'))
            .map(|c| c as i32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_and_physical_fire_share_one_press_until_last_release() {
        let mut keys = Keys::default();
        let enter = Some(PhysicalKey::Code(winit::keyboard::KeyCode::Enter));
        let code = key_code(&Key::Named(NamedKey::Enter), false).unwrap();
        assert_eq!(keys.press(None, -5), Some(InputEvent::KeyPressed(-5)));
        assert_eq!(keys.press(enter, code), None);
        assert_eq!(keys.press(enter, code), Some(InputEvent::KeyRepeated(-5)));
        assert_eq!(keys.release(None), None);
        assert_eq!(keys.release(enter), Some(InputEvent::KeyReleased(-5)));
        assert_eq!(keys.release(enter), None);
    }

    #[test]
    fn letterbox_coordinates_match_presented_canvas_and_release_clamps() {
        let viewport = Viewport::new(1000, 640, 240, 320);
        assert_eq!(
            viewport.pointer(PhysicalPosition::new(260.0, 0.0), (240, 320), false),
            Some((0, 0))
        );
        assert_eq!(
            viewport.pointer(PhysicalPosition::new(739.0, 639.0), (240, 320), false),
            Some((239, 319))
        );
        assert_eq!(
            viewport.pointer(PhysicalPosition::new(100.0, 100.0), (240, 320), false),
            None
        );
        assert_eq!(
            viewport.pointer(PhysicalPosition::new(1200.0, -10.0), (240, 320), true),
            Some((239, 0))
        );
        assert_eq!(key_code(&Key::Named(NamedKey::ArrowUp), false), Some(-1));
        assert_eq!(key_code(&Key::Character("5".into()), false), Some(53));
        assert_eq!(key_code(&Key::Character("é".into()), true), Some(233));
        assert_eq!(key_code(&Key::Named(NamedKey::Space), true), Some(32));
        assert_eq!(key_code(&Key::Named(NamedKey::Space), false), Some(-5));
    }
}
