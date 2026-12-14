use super::*;
mod collision;
const SPRITE: &str = "javax/microedition/lcdui/game/Sprite";
#[derive(Clone)]
struct Sprite {
    sheet: Sheet,
    sequence: Option<Vec<i32>>,
    frame: i32,
    transform: i32,
    origin: (i32, i32),
    collision: [i32; 4],
}
type Actor = Rc<RefCell<Sprite>>;
fn actor(vm: &Vm<'_>, a: &[Value]) -> Result<Actor, InterpError> {
    payload(vm, &a[0])
}
impl Sprite {
    fn len(&self) -> i32 {
        self.sequence
            .as_ref()
            .map_or(self.sheet.count, |seq| seq.len() as i32)
    }
    fn image(&self) -> Result<Image, GfxError> {
        let id = self
            .sequence
            .as_ref()
            .map_or(self.frame, |seq| seq[self.frame as usize]);
        self.sheet.frame(id, self.transform)
    }
    fn point(&self, (mut x, mut y): (i32, i32)) -> (i32, i32) {
        if self.transform & 2 != 0 {
            x = (self.sheet.w - 1).wrapping_sub(x);
        }
        if self.transform & 1 != 0 {
            y = (self.sheet.h - 1).wrapping_sub(y);
        }
        if self.transform & 4 != 0 {
            (y, x)
        } else {
            (x, y)
        }
    }
    fn absolute(&self, (x, y): (i32, i32)) -> (i32, i32) {
        let (dx, dy) = self.point(self.origin);
        (x.wrapping_add(dx), y.wrapping_add(dy))
    }
    fn place(&self, vm: &mut Vm<'_>, obj: &Value, (x, y): (i32, i32)) -> NativeResult {
        let (dx, dy) = self.point(self.origin);
        let (w, h) = (self.sheet.w, self.sheet.h);
        if self.transform >= 4 {
            dimensions(vm, obj, h, w);
        } else {
            dimensions(vm, obj, w, h);
        }
        position(vm, obj, x.wrapping_sub(dx), y.wrapping_sub(dy))
    }
}
pub(super) fn register(vm: &mut Vm<'_>) {
    register_type(
        vm,
        SPRITE,
        LAYER,
        P | ACC_SUPER,
        &[
            ("TRANS_NONE", 0),
            ("TRANS_MIRROR_ROT180", 1),
            ("TRANS_MIRROR", 2),
            ("TRANS_ROT180", 3),
            ("TRANS_MIRROR_ROT270", 4),
            ("TRANS_ROT90", 5),
            ("TRANS_ROT270", 6),
            ("TRANS_MIRROR_ROT90", 7),
        ],
        &[
            ("<init>", "(Ljavax/microedition/lcdui/Image;)V", init, P),
            ("<init>", "(Ljavax/microedition/lcdui/Image;II)V", init, P),
            (
                "<init>",
                "(Ljavax/microedition/lcdui/game/Sprite;)V",
                copy,
                P,
            ),
            (
                "getFrame",
                "()I",
                |vm, a| Ok(Value::Int(actor(vm, a)?.borrow().frame)),
                P,
            ),
            (
                "getFrameSequenceLength",
                "()I",
                |vm, a| Ok(Value::Int(actor(vm, a)?.borrow().len())),
                P,
            ),
            (
                "getRawFrameCount",
                "()I",
                |vm, a| Ok(Value::Int(actor(vm, a)?.borrow().sheet.count)),
                P,
            ),
            ("setFrame", "(I)V", frame, P),
            ("nextFrame", "()V", |vm, a| advance(vm, a, 1), P),
            ("prevFrame", "()V", |vm, a| advance(vm, a, -1), P),
            ("setFrameSequence", "([I)V", sequence, P),
            (
                "setImage",
                "(Ljavax/microedition/lcdui/Image;II)V",
                replace,
                P,
            ),
            (
                "defineReferencePixel",
                "(II)V",
                |vm, a| {
                    actor(vm, a)?.borrow_mut().origin = (int(a, 1)?, int(a, 2)?);
                    Ok(Value::Null)
                },
                P,
            ),
            (
                "getRefPixelX",
                "()I",
                |vm, a| Ok(Value::Int(actor(vm, a)?.borrow().absolute(xy(vm, &a[0])).0)),
                P,
            ),
            (
                "getRefPixelY",
                "()I",
                |vm, a| Ok(Value::Int(actor(vm, a)?.borrow().absolute(xy(vm, &a[0])).1)),
                P,
            ),
            (
                "setRefPixelPosition",
                "(II)V",
                |vm, a| {
                    actor(vm, a)?
                        .borrow()
                        .place(vm, &a[0], (int(a, 1)?, int(a, 2)?))
                },
                P,
            ),
            ("setTransform", "(I)V", transform, P),
            ("paint", PAINT, paint, P),
            ("defineCollisionRectangle", "(IIII)V", collision::define, P),
            (
                "collidesWith",
                "(Ljavax/microedition/lcdui/game/Sprite;Z)Z",
                collision::sprite,
                P,
            ),
            (
                "collidesWith",
                "(Ljavax/microedition/lcdui/game/TiledLayer;Z)Z",
                collision::tiles,
                P,
            ),
            (
                "collidesWith",
                "(Ljavax/microedition/lcdui/Image;IIZ)Z",
                collision::image,
                P,
            ),
        ],
    );
}
fn init(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let (w, h) = if a.len() == 2 {
        let image = payload::<ImageData>(vm, &a[1])?;
        let i = image.borrow();
        (i.width(), i.height())
    } else {
        (int(a, 2)?, int(a, 3)?)
    };
    let sheet = Sheet::new(vm, &a[1], w, h)?;
    let sprite = Sprite {
        sheet,
        sequence: None,
        frame: 0,
        transform: 0,
        origin: (0, 0),
        collision: [0, 0, w, h],
    };
    dimensions(vm, &a[0], w, h);
    vm.attach_native(reference(&a[0])?, Rc::new(RefCell::new(sprite)));
    Ok(Value::Null)
}
fn copy(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let sprite = payload::<Actor>(vm, &a[1])?.borrow().clone();
    for key in ["$x", "$y", "$w", "$h", "$visible"] {
        set_field(vm, &a[0], key, field(vm, &a[1], key));
    }
    vm.attach_native(reference(&a[0])?, Rc::new(RefCell::new(sprite)));
    Ok(Value::Null)
}
fn frame(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let sprite = actor(vm, a)?;
    let mut s = sprite.borrow_mut();
    let i = int(a, 1)?;
    if !(0..s.len()).contains(&i) {
        return Err(bounds(vm));
    }
    s.frame = i;
    Ok(Value::Null)
}
fn advance(vm: &mut Vm<'_>, a: &[Value], delta: i32) -> NativeResult {
    let sprite = actor(vm, a)?;
    let mut s = sprite.borrow_mut();
    s.frame = (s.frame + delta).rem_euclid(s.len());
    Ok(Value::Null)
}
fn sequence(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let sprite = actor(vm, a)?;
    let mut s = sprite.borrow_mut();
    s.sequence = if a[1] == Value::Null {
        None
    } else {
        let seq = array(vm, &a[1], ArrayKind::Int)?;
        if seq.is_empty() {
            return Err(illegal(vm));
        }
        if seq.iter().any(|i| !(0..s.sheet.count).contains(i)) {
            return Err(bounds(vm));
        }
        Some(seq)
    };
    s.frame = 0;
    Ok(Value::Null)
}
fn replace(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let sprite = actor(vm, a)?;
    let mut s = sprite.borrow_mut();
    let origin = s.absolute(xy(vm, &a[0]));
    let sheet = Sheet::new(vm, &a[1], int(a, 2)?, int(a, 3)?)?;
    if sheet.count < s.sheet.count {
        s.frame = 0;
        s.sequence = None;
    }
    if (sheet.w, sheet.h) != (s.sheet.w, s.sheet.h) {
        s.collision = [0, 0, sheet.w, sheet.h];
    }
    s.sheet = sheet;
    s.place(vm, &a[0], origin)
}
fn transform(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let sprite = actor(vm, a)?;
    let mut s = sprite.borrow_mut();
    let origin = s.absolute(xy(vm, &a[0]));
    let t = int(a, 1)?;
    if !(0..8).contains(&t) {
        return Err(illegal(vm));
    }
    s.transform = t;
    s.place(vm, &a[0], origin)
}
fn paint(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let graphics = payload::<GraphicsData>(vm, &a[1])?;
    let g = graphics.borrow();
    if g.active && visible(vm, &a[0]) {
        let (x, y) = xy(vm, &a[0]);
        let image = actor(vm, a)?
            .borrow()
            .image()
            .map_err(|e| gfx_error(vm, e))?;
        g.state
            .draw_image(&mut g.target.borrow_mut(), &image, x, y, 0)
            .map_err(|e| gfx_error(vm, e))?;
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Value::Int;
    #[test]
    fn collisions_respect_alpha_transform_and_visibility() {
        let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
        let mut vm = Vm::new(&mut loader);
        super::super::super::register(&mut vm).unwrap();
        let obj = vm.new_object(SPRITE).unwrap();
        let image = vm.new_object(IMAGE).unwrap();
        let pixels = Image::from_argb(2, 1, &[0xffffffff, 0], true).unwrap();
        vm.attach_native(reference(&image).unwrap(), Rc::new(RefCell::new(pixels)));
        init(&mut vm, &[obj.clone(), image]).unwrap();
        let other = vm.new_object(SPRITE).unwrap();
        copy(&mut vm, &[other.clone(), obj.clone()]).unwrap();
        transform(&mut vm, &[other.clone(), Int(2)]).unwrap();
        position(&mut vm, &other, 0, 0).unwrap();
        let mut args = [obj, other, Int(0)];
        assert_eq!(collision::sprite(&mut vm, &args).unwrap(), Int(1));
        args[2] = Int(1);
        assert_eq!(collision::sprite(&mut vm, &args).unwrap(), Int(0));
        position(&mut vm, &args[1], -1, 0).unwrap();
        assert_eq!(collision::sprite(&mut vm, &args).unwrap(), Int(1));
        set_field(&mut vm, &args[1], "$visible", Int(0));
        assert_eq!(collision::sprite(&mut vm, &args).unwrap(), Int(0));
    }
    #[test]
    fn reference_pixel_stays_fixed_through_all_transforms() {
        let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
        let mut vm = Vm::new(&mut loader);
        super::super::super::register(&mut vm).unwrap();
        let obj = vm.new_object(SPRITE).unwrap();
        let image = vm.new_object(IMAGE).unwrap();
        let mut pixels = Image::new(6, 2).unwrap();
        Graphics::new(6, 2).fill_rect(&mut pixels, 5, 0, 1, 1);
        vm.attach_native(reference(&image).unwrap(), Rc::new(RefCell::new(pixels)));
        init(&mut vm, &[obj.clone(), image, Int(3), Int(2)]).unwrap();
        advance(&mut vm, std::slice::from_ref(&obj), -1).unwrap();
        let actor = payload::<Actor>(&vm, &obj).unwrap();
        actor.borrow_mut().origin = (2, 0);
        for t in 0..8 {
            transform(&mut vm, &[obj.clone(), Int(t)]).unwrap();
            let s = actor.borrow();
            let (x, y) = xy(&vm, &obj);
            assert_eq!(s.absolute((x, y)), (2, 0));
            assert_eq!(s.image().unwrap().pixel(2 - x, -y), Some(0xff000000));
        }
    }
}
