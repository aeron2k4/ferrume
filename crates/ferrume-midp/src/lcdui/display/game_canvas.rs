use super::*;
use std::collections::BTreeSet;

const GAME: &str = "javax/microedition/lcdui/game/GameCanvas";
#[derive(Default)]
struct Keys {
    held: BTreeSet<i32>,
    latched: i32,
    suppress: bool,
}
struct Canvas {
    image: ImageData,
    keys: RefCell<Keys>,
}
type Handle = Rc<Canvas>;

pub(super) fn register(vm: &mut Vm<'_>) {
    register_type(
        vm,
        GAME,
        CANVAS,
        ACC_PUBLIC | ACC_ABSTRACT | ACC_SUPER,
        &[
            ("UP_PRESSED", 2),
            ("LEFT_PRESSED", 4),
            ("RIGHT_PRESSED", 32),
            ("DOWN_PRESSED", 64),
            ("FIRE_PRESSED", 256),
            ("GAME_A_PRESSED", 512),
            ("GAME_B_PRESSED", 1024),
            ("GAME_C_PRESSED", 2048),
            ("GAME_D_PRESSED", 4096),
        ],
        &[
            ("<init>", "(Z)V", init, ACC_PROTECTED),
            (
                "getGraphics",
                "()Ljavax/microedition/lcdui/Graphics;",
                graphics,
                ACC_PROTECTED,
            ),
            ("getKeyStates", "()I", keys, ACC_PUBLIC),
            ("flushGraphics", "()V", flush, ACC_PUBLIC),
            ("flushGraphics", "(IIII)V", flush, ACC_PUBLIC),
            (
                "paint",
                "(Ljavax/microedition/lcdui/Graphics;)V",
                paint,
                ACC_PUBLIC,
            ),
        ],
    );
}
fn init(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let (w, h) = state(vm)?.size();
    let image = Rc::new(RefCell::new(
        Image::new(w, h).map_err(|e| gfx_error(vm, e))?,
    ));
    let keys = RefCell::new(Keys {
        suppress: int(a, 1)? != 0,
        ..Default::default()
    });
    vm.attach_native(reference(&a[0])?, Rc::new(Canvas { image, keys }));
    Ok(Value::Null)
}
pub(super) fn resize(vm: &mut Vm<'_>, obj: &Value, w: i32, h: i32) -> Result<(), InterpError> {
    if let Ok(c) = payload::<Handle>(vm, obj) {
        let mut image = c.image.borrow_mut();
        if (image.width(), image.height()) != (w, h) {
            let mut next = Image::new(w, h).map_err(|e| gfx_error(vm, e))?;
            Graphics::new(w, h)
                .draw_image(&mut next, &image, 0, 0, 0)
                .map_err(|e| gfx_error(vm, e))?;
            *image = next;
        }
    }
    Ok(())
}
pub(super) fn clear(vm: &Vm<'_>, obj: &Value) {
    if let Ok(c) = payload::<Handle>(vm, obj) {
        let mut k = c.keys.borrow_mut();
        k.held.clear();
        k.latched = 0;
    }
}
pub(super) fn consume(vm: &Vm<'_>, obj: &Value, event: &InputEvent) -> bool {
    let key = match *event {
        InputEvent::KeyPressed(k) | InputEvent::KeyReleased(k) | InputEvent::KeyRepeated(k) => k,
        _ => return false,
    };
    let Some(c) = reference(obj)
        .ok()
        .and_then(|r| vm.native_object::<Handle>(r))
    else {
        return false;
    };
    let action = action(key);
    if action == 0 {
        return false;
    }
    let mut keys = c.keys.borrow_mut();
    match event {
        InputEvent::KeyPressed(_) => {
            keys.held.insert(key);
            keys.latched |= 1 << action;
        }
        InputEvent::KeyReleased(_) => {
            keys.held.remove(&key);
        }
        _ => (),
    }
    keys.suppress
}
fn keys(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let c = payload::<Handle>(vm, &a[0])?;
    let mut k = c.keys.borrow_mut();
    let latched = std::mem::take(&mut k.latched);
    Ok(Value::Int(
        k.held
            .iter()
            .fold(latched, |mask, &key| mask | (1 << action(key))),
    ))
}
fn graphics(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let c = payload::<Handle>(vm, &a[0])?;
    let (w, h) = state(vm)?.size();
    new_graphics(vm, Graphics::new(w, h), c.image.clone(), a[0].clone())
}
fn paint(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let c = payload::<Handle>(vm, &a[0])?;
    let g = payload::<GraphicsData>(vm, &a[1])?;
    let g = g.borrow();
    if g.active && !Rc::ptr_eq(&g.target, &c.image) {
        g.state
            .draw_image(&mut g.target.borrow_mut(), &c.image.borrow(), 0, 0, 0)
            .map_err(|e| gfx_error(vm, e))?;
    }
    Ok(Value::Null)
}
fn flush(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let display = state(vm)?;
    let (w, h) = display.size();
    let mut g = Graphics::new(w, h);
    if a.len() > 1 {
        g.clip_rect(int(a, 1)?, int(a, 2)?, int(a, 3)?, int(a, 4)?);
    }
    let mut s = display.0.borrow_mut();
    if s.current == a[0] && !g.clip().is_empty() {
        let c = payload::<Handle>(vm, &a[0])?;
        g.draw_image(&mut s.framebuffer.borrow_mut(), &c.image.borrow(), 0, 0, 0)
            .map_err(|e| gfx_error(vm, e))?;
        s.paints = s.paints.wrapping_add(1);
        s.revision = s.revision.wrapping_add(1);
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latched_and_held_keys_and_partial_flush() {
        let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
        let mut vm = Vm::new(&mut loader);
        let display = DisplayHandle::install(&mut vm, 5, 5).unwrap();
        let obj = vm.new_object(GAME).unwrap();
        init(&mut vm, &[obj.clone(), Value::Int(1)]).unwrap();
        display.0.borrow_mut().current = obj.clone();
        for event in [
            InputEvent::KeyPressed(-4),
            InputEvent::KeyReleased(-4),
            InputEvent::KeyPressed(-1),
        ] {
            assert!(consume(&vm, &obj, &event));
        }
        assert!(!consume(&vm, &obj, &InputEvent::KeyPressed(42)));
        assert_eq!(
            keys(&mut vm, std::slice::from_ref(&obj)).unwrap(),
            Value::Int(34)
        );
        assert_eq!(
            keys(&mut vm, std::slice::from_ref(&obj)).unwrap(),
            Value::Int(2)
        );
        let c = payload::<Handle>(&vm, &obj).unwrap();
        Graphics::new(5, 5).fill_rect(&mut c.image.borrow_mut(), 0, 0, 5, 5);
        flush(
            &mut vm,
            &[
                obj,
                Value::Int(1),
                Value::Int(1),
                Value::Int(2),
                Value::Int(2),
            ],
        )
        .unwrap();
        assert_eq!(crate::runtime_stats(&vm).frames, 1);
        assert_eq!(display.framebuffer().pixel(1, 1), Some(0xff000000));
        assert_eq!(display.framebuffer().pixel(3, 1), Some(0xffffffff));
    }
}
