use super::*;
use ferrume_gfx::Rect;

pub(super) fn define(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let rect = [int(a, 1)?, int(a, 2)?, int(a, 3)?, int(a, 4)?];
    if rect[2] < 0 || rect[3] < 0 {
        return Err(illegal(vm));
    }
    actor(vm, a)?.borrow_mut().collision = rect;
    Ok(Value::Null)
}
struct Hitbox {
    rect: Rect,
    x: i64,
    y: i64,
    image: Option<Image>,
}
impl Hitbox {
    fn new(vm: &mut Vm<'_>, obj: &Value, pixels: bool) -> Result<Self, InterpError> {
        let sprite = payload::<Actor>(vm, obj)?;
        let s = sprite.borrow();
        let (px, py) = xy(vm, obj);
        let (x, y) = (i64::from(px), i64::from(py));
        let [mut left, mut top, mut w, mut h] = s.collision.map(i64::from);
        if s.transform & 2 != 0 {
            left = i64::from(s.sheet.w) - left - w;
        }
        if s.transform & 1 != 0 {
            top = i64::from(s.sheet.h) - top - h;
        }
        if s.transform & 4 != 0 {
            (left, top, w, h) = (top, left, h, w);
        }
        let mut rect = Rect::new(x + left, y + top, w, h);
        if !visible(vm, obj) {
            rect.width = 0;
        }
        let image = if pixels {
            let image = s.image().map_err(|e| gfx_error(vm, e))?;
            rect = rect.intersect(Rect::new(x, y, image.width().into(), image.height().into()));
            Some(image)
        } else {
            None
        };
        Ok(Self { x, y, rect, image })
    }
    fn overlaps(&self, rect: Rect, other: impl Fn(i64, i64) -> bool) -> bool {
        let r = self.rect.intersect(rect);
        if r.is_empty() {
            return false;
        }
        let Some(image) = &self.image else {
            return true;
        };
        (r.y..r.y + r.height).any(|y| {
            (r.x..r.x + r.width).any(|x| opaque(image, x - self.x, y - self.y) && other(x, y))
        })
    }
}
fn opaque(image: &Image, x: i64, y: i64) -> bool {
    image
        .pixel(x as i32, y as i32)
        .is_some_and(|v| v >> 24 == 255)
}
pub(super) fn sprite(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let pixels = int(a, 2)? != 0;
    let b = Hitbox::new(vm, &a[1], pixels)?;
    let hit = Hitbox::new(vm, &a[0], pixels)?.overlaps(b.rect, |x, y| {
        b.image
            .as_ref()
            .is_some_and(|i| opaque(i, x - b.x, y - b.y))
    });
    Ok(Value::Int(hit as i32))
}
pub(super) fn image(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let image = payload::<ImageData>(vm, &a[1])?;
    let image = image.borrow();
    let rect = Rect::new(
        int(a, 2)?.into(),
        int(a, 3)?.into(),
        image.width().into(),
        image.height().into(),
    );
    let hit = Hitbox::new(vm, &a[0], int(a, 4)? != 0)?
        .overlaps(rect, |x, y| opaque(&image, x - rect.x, y - rect.y));
    Ok(Value::Int(hit as i32))
}
pub(super) fn tiles(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let grid = payload::<tiles::Grid>(vm, &a[1])?;
    let t = grid.borrow();
    if !visible(vm, &a[1]) {
        return Ok(Value::Int(0));
    }
    let b = Hitbox::new(vm, &a[0], int(a, 2)? != 0)?;
    let (x, y) = xy(vm, &a[1]);
    let (w, h) = (t.sheet.w, t.sheet.h);
    let r = b.rect.intersect(Rect::new(
        x.into(),
        y.into(),
        (t.cols * w).into(),
        (t.rows * h).into(),
    ));
    if r.is_empty() {
        return Ok(Value::Int(0));
    }
    let (x, y) = (i64::from(x), i64::from(y));
    let img = t.sheet.image.borrow();
    for row in (r.y - y) as i32 / h..=(r.y + r.height - y - 1) as i32 / h {
        for col in (r.x - x) as i32 / w..=(r.x + r.width - x - 1) as i32 / w {
            let id = t.tile(col, row);
            if id == 0 {
                continue;
            }
            let cell = Rect::new(
                x + i64::from(col * w),
                y + i64::from(row * h),
                w.into(),
                h.into(),
            );
            if b.overlaps(cell, |i, j| {
                opaque(
                    &img,
                    i64::from((id - 1) % t.sheet.cols * w) + i - cell.x,
                    i64::from((id - 1) / t.sheet.cols * h) + j - cell.y,
                )
            }) {
                return Ok(Value::Int(1));
            }
        }
    }
    Ok(Value::Int(0))
}
