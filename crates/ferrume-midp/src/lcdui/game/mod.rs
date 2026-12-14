use super::*;
mod sprite;
mod tiles;
use ferrume_jvm::interpreter::InvokeKindKind;

const LAYER: &str = "javax/microedition/lcdui/game/Layer";
const MANAGER: &str = "javax/microedition/lcdui/game/LayerManager";
const PAINT: &str = "(Ljavax/microedition/lcdui/Graphics;)V";
const P: u16 = ACC_PUBLIC;

pub(super) fn register(vm: &mut Vm<'_>) {
    tiles::register(vm);
    sprite::register(vm);
    register_type(
        vm,
        LAYER,
        "java/lang/Object",
        P | ACC_SUPER | ACC_ABSTRACT,
        &[],
        &[
            ("getX", "()I", |vm, a| Ok(field(vm, &a[0], "$x")), P),
            ("getY", "()I", |vm, a| Ok(field(vm, &a[0], "$y")), P),
            ("getWidth", "()I", |vm, a| Ok(field(vm, &a[0], "$w")), P),
            ("getHeight", "()I", |vm, a| Ok(field(vm, &a[0], "$h")), P),
            (
                "isVisible",
                "()Z",
                |vm, a| Ok(field(vm, &a[0], "$visible")),
                P,
            ),
            (
                "setVisible",
                "(Z)V",
                |vm, a| {
                    set_field(vm, &a[0], "$visible", a[1].clone());
                    Ok(Value::Null)
                },
                P,
            ),
            (
                "setPosition",
                "(II)V",
                |vm, a| position(vm, &a[0], int(a, 1)?, int(a, 2)?),
                P,
            ),
            (
                "move",
                "(II)V",
                |vm, a| {
                    let (x, y) = xy(vm, &a[0]);
                    position(
                        vm,
                        &a[0],
                        x.wrapping_add(int(a, 1)?),
                        y.wrapping_add(int(a, 2)?),
                    )
                },
                P,
            ),
            ("paint", PAINT, |_, _| Ok(Value::Null), P | ACC_ABSTRACT),
        ],
    );
    register_class(
        vm,
        MANAGER,
        &[],
        &[
            ("<init>", "()V", init, P),
            (
                "append",
                "(Ljavax/microedition/lcdui/game/Layer;)V",
                insert,
                P,
            ),
            (
                "insert",
                "(Ljavax/microedition/lcdui/game/Layer;I)V",
                insert,
                P,
            ),
            (
                "remove",
                "(Ljavax/microedition/lcdui/game/Layer;)V",
                remove,
                P,
            ),
            (
                "getSize",
                "()I",
                |vm, a| Ok(Value::Int(manager(vm, a)?.borrow().layers.len() as i32)),
                P,
            ),
            (
                "getLayerAt",
                "(I)Ljavax/microedition/lcdui/game/Layer;",
                |vm, a| {
                    manager(vm, a)?
                        .borrow()
                        .layers
                        .get(int(a, 1)? as usize)
                        .cloned()
                        .ok_or_else(|| bounds(vm))
                },
                P,
            ),
            ("setViewWindow", "(IIII)V", view, P),
            (
                "paint",
                "(Ljavax/microedition/lcdui/Graphics;II)V",
                paint,
                P,
            ),
        ],
    );
}
fn bounds(vm: &mut Vm<'_>) -> InterpError {
    java_error(vm, "java/lang/IndexOutOfBoundsException")
}
fn position(vm: &mut Vm<'_>, obj: &Value, x: i32, y: i32) -> NativeResult {
    set_field(vm, obj, "$x", Value::Int(x));
    set_field(vm, obj, "$y", Value::Int(y));
    Ok(Value::Null)
}
fn xy(vm: &Vm<'_>, obj: &Value) -> (i32, i32) {
    (
        field(vm, obj, "$x").as_int().unwrap_or(0),
        field(vm, obj, "$y").as_int().unwrap_or(0),
    )
}
fn visible(vm: &Vm<'_>, obj: &Value) -> bool {
    field(vm, obj, "$visible") != Value::Int(0)
}
fn dimensions(vm: &mut Vm<'_>, obj: &Value, w: i32, h: i32) {
    set_field(vm, obj, "$w", Value::Int(w));
    set_field(vm, obj, "$h", Value::Int(h));
    if field(vm, obj, "$visible") == Value::Null {
        set_field(vm, obj, "$visible", Value::Int(1));
        let _ = position(vm, obj, 0, 0);
    }
}
struct Manager {
    layers: Vec<Value>,
    view: [i32; 4],
}
type Handle = Rc<RefCell<Manager>>;
fn manager(vm: &Vm<'_>, a: &[Value]) -> Result<Handle, InterpError> {
    payload(vm, &a[0])
}
fn init(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    vm.attach_native(
        reference(&a[0])?,
        Rc::new(RefCell::new(Manager {
            layers: vec![],
            view: [0, 0, i32::MAX, i32::MAX],
        })),
    );
    Ok(Value::Null)
}
fn insert(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let id = reference(&a[1])?;
    let m = manager(vm, a)?;
    let mut m = m.borrow_mut();
    let old = m.layers.iter().position(|v| *v == a[1]);
    let end = m.layers.len() - usize::from(old.is_some());
    let index = if a.len() == 3 {
        int(a, 2)? as usize
    } else {
        end
    };
    if index > end {
        return Err(bounds(vm));
    }
    if let Some(i) = old {
        m.layers.remove(i);
    }
    m.layers.insert(index, a[1].clone());
    // Java edges let the collector trace native layer membership.
    set_field(vm, &a[0], &format!("$layer{id:?}"), a[1].clone());
    Ok(Value::Null)
}
fn remove(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let id = reference(&a[1])?;
    let m = manager(vm, a)?;
    let mut m = m.borrow_mut();
    if let Some(i) = m.layers.iter().position(|v| *v == a[1]) {
        m.layers.remove(i);
        set_field(vm, &a[0], &format!("$layer{id:?}"), Value::Null);
    }
    Ok(Value::Null)
}
fn view(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let v = [int(a, 1)?, int(a, 2)?, int(a, 3)?, int(a, 4)?];
    if v[2] < 0 || v[3] < 0 {
        return Err(illegal(vm));
    }
    manager(vm, a)?.borrow_mut().view = v;
    Ok(Value::Null)
}
fn paint(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let m = manager(vm, a)?;
    let [x, y, w, h] = m.borrow().view;
    let layers = m.borrow().layers.clone();
    let g = payload::<GraphicsData>(vm, &a[1])?;
    let saved = g.borrow().state.clone();
    let (dx, dy) = (int(a, 2)?, int(a, 3)?);
    {
        let mut target = g.borrow_mut();
        target.state.clip_rect(dx, dy, w, h);
        target
            .state
            .translate(dx.wrapping_sub(x), dy.wrapping_sub(y));
    }
    let result = layers.into_iter().rev().try_for_each(|obj| {
        if visible(vm, &obj) {
            vm.invoke_virtual(
                LAYER,
                "paint",
                PAINT,
                obj,
                vec![a[1].clone()],
                InvokeKindKind::Virtual,
            )?;
        }
        Ok(())
    });
    g.borrow_mut().state = saved;
    result.map(|_| Value::Null)
}

#[derive(Clone)]
struct Sheet {
    image: ImageData,
    w: i32,
    h: i32,
    cols: i32,
    count: i32,
}
impl Sheet {
    fn new(vm: &mut Vm<'_>, obj: &Value, w: i32, h: i32) -> Result<Self, InterpError> {
        let image = payload::<ImageData>(vm, obj)?;
        let (width, height) = {
            let img = image.borrow();
            (img.width(), img.height())
        };
        if w <= 0 || h <= 0 || width % w != 0 || height % h != 0 {
            return Err(illegal(vm));
        }
        let cols = width / w;
        Ok(Self {
            image,
            w,
            h,
            cols,
            count: cols * (height / h),
        })
    }
    fn frame(&self, index: i32, transform: i32) -> Result<Image, GfxError> {
        self.image.borrow().region(
            index % self.cols * self.w,
            index / self.cols * self.h,
            self.w,
            self.h,
            transform,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manager_reorders_and_roots_layers() {
        let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
        let mut vm = Vm::new(&mut loader);
        super::super::register(&mut vm).unwrap();
        let m = vm.new_object(MANAGER).unwrap();
        vm.retain_external_root(&m);
        init(&mut vm, std::slice::from_ref(&m)).unwrap();
        let a = vm.new_object(LAYER).unwrap();
        let b = vm.new_object(LAYER).unwrap();
        dimensions(&mut vm, &a, 2, 3);
        for obj in [&a, &b, &a] {
            insert(&mut vm, &[m.clone(), obj.clone()]).unwrap();
        }
        vm.collect_garbage();
        assert_eq!(field(&vm, &a, "$w"), Value::Int(2));
        assert_eq!(
            manager(&vm, std::slice::from_ref(&m))
                .unwrap()
                .borrow()
                .layers,
            [b, a.clone()]
        );
        remove(&mut vm, &[m, a.clone()]).unwrap();
        vm.collect_garbage();
        assert!(vm.heap().get(reference(&a).unwrap()).is_none());
    }
}
