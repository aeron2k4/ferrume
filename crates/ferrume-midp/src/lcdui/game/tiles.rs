use super::*;
use ferrume_gfx::Rect;
const TILES: &str = "javax/microedition/lcdui/game/TiledLayer";
pub(super) struct Tiles {
    pub sheet: Sheet,
    pub cols: i32,
    pub rows: i32,
    cells: Vec<i32>,
    animated: Vec<i32>,
}
pub(super) type Grid = Rc<RefCell<Tiles>>;
fn grid(vm: &Vm<'_>, a: &[Value]) -> Result<Grid, InterpError> {
    payload(vm, &a[0])
}

pub(super) fn register(vm: &mut Vm<'_>) {
    register_type(
        vm,
        TILES,
        LAYER,
        P | ACC_SUPER,
        &[],
        &[
            ("<init>", "(IILjavax/microedition/lcdui/Image;II)V", init, P),
            (
                "getColumns",
                "()I",
                |vm, a| Ok(Value::Int(grid(vm, a)?.borrow().cols)),
                P,
            ),
            (
                "getRows",
                "()I",
                |vm, a| Ok(Value::Int(grid(vm, a)?.borrow().rows)),
                P,
            ),
            (
                "getCellWidth",
                "()I",
                |vm, a| Ok(Value::Int(grid(vm, a)?.borrow().sheet.w)),
                P,
            ),
            (
                "getCellHeight",
                "()I",
                |vm, a| Ok(Value::Int(grid(vm, a)?.borrow().sheet.h)),
                P,
            ),
            ("getCell", "(II)I", get, P),
            ("setCell", "(III)V", fill, P),
            ("fillCells", "(IIIII)V", fill, P),
            ("createAnimatedTile", "(I)I", create, P),
            ("getAnimatedTile", "(I)I", animated, P),
            ("setAnimatedTile", "(II)V", animated, P),
            (
                "setStaticTileSet",
                "(Ljavax/microedition/lcdui/Image;II)V",
                replace,
                P,
            ),
            ("paint", PAINT, paint, P),
        ],
    );
}
fn size(
    vm: &mut Vm<'_>,
    obj: &Value,
    cols: i32,
    rows: i32,
    sheet: &Sheet,
) -> Result<(), InterpError> {
    let w = cols.checked_mul(sheet.w).ok_or_else(|| illegal(vm))?;
    let h = rows.checked_mul(sheet.h).ok_or_else(|| illegal(vm))?;
    dimensions(vm, obj, w, h);
    Ok(())
}
fn init(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let (cols, rows) = (int(a, 1)?, int(a, 2)?);
    if cols <= 0 || rows <= 0 {
        return Err(illegal(vm));
    }
    let sheet = Sheet::new(vm, &a[3], int(a, 4)?, int(a, 5)?)?;
    let count = i64::from(cols) * i64::from(rows);
    if count > 16 * 1024 * 1024 {
        return Err(InterpError::OutOfMemory);
    }
    size(vm, &a[0], cols, rows, &sheet)?;
    let grid = Tiles {
        sheet,
        cols,
        rows,
        cells: vec![0; count as usize],
        animated: vec![],
    };
    vm.attach_native(reference(&a[0])?, Rc::new(RefCell::new(grid)));
    Ok(Value::Null)
}
fn replace(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let sheet = Sheet::new(vm, &a[1], int(a, 2)?, int(a, 3)?)?;
    let g = grid(vm, a)?;
    let mut t = g.borrow_mut();
    size(vm, &a[0], t.cols, t.rows, &sheet)?;
    if sheet.count < t.sheet.count {
        t.cells.fill(0);
        t.animated.clear();
    }
    t.sheet = sheet;
    Ok(Value::Null)
}
fn get(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let g = grid(vm, a)?;
    let t = g.borrow();
    let (x, y) = (int(a, 1)?, int(a, 2)?);
    if !(0..t.cols).contains(&x) || !(0..t.rows).contains(&y) {
        return Err(bounds(vm));
    }
    Ok(Value::Int(t.cells[(y * t.cols + x) as usize]))
}
fn fill(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let g = grid(vm, a)?;
    let mut t = g.borrow_mut();
    let (x, y) = (int(a, 1)?, int(a, 2)?);
    let (w, h) = if a.len() == 4 {
        (1, 1)
    } else {
        (int(a, 3)?, int(a, 4)?)
    };
    let id = int(a, a.len() - 1)?;
    if w < 0 || h < 0 {
        return Err(illegal(vm));
    }
    if x < 0
        || y < 0
        || x > t.cols - w
        || y > t.rows - h
        || id < -(t.animated.len() as i32)
        || id > t.sheet.count
    {
        return Err(bounds(vm));
    }
    for row in y..y + h {
        let start = (row * t.cols + x) as usize;
        t.cells[start..start + w as usize].fill(id);
    }
    Ok(Value::Null)
}
fn create(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let g = grid(vm, a)?;
    let mut t = g.borrow_mut();
    let id = int(a, 1)?;
    if !(0..=t.sheet.count).contains(&id) {
        return Err(bounds(vm));
    }
    t.animated.push(id);
    Ok(Value::Int(-(t.animated.len() as i32)))
}
fn animated(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let g = grid(vm, a)?;
    let mut t = g.borrow_mut();
    let i = (!int(a, 1)?) as usize;
    if i >= t.animated.len() {
        return Err(bounds(vm));
    }
    if a.len() == 2 {
        return Ok(Value::Int(t.animated[i]));
    }
    let id = int(a, 2)?;
    if !(0..=t.sheet.count).contains(&id) {
        return Err(bounds(vm));
    }
    t.animated[i] = id;
    Ok(Value::Null)
}
impl Tiles {
    pub fn tile(&self, x: i32, y: i32) -> i32 {
        let id = self.cells[(y * self.cols + x) as usize];
        if id < 0 {
            self.animated[(!id) as usize]
        } else {
            id
        }
    }
}
fn paint(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let graphics = payload::<GraphicsData>(vm, &a[1])?;
    let g = graphics.borrow();
    if !g.active || !visible(vm, &a[0]) {
        return Ok(Value::Null);
    }
    let grid = grid(vm, a)?;
    let t = grid.borrow();
    let (x, y) = xy(vm, &a[0]);
    let (w, h) = (t.sheet.w, t.sheet.h);
    let rect = Rect::new(x.into(), y.into(), (w * t.cols).into(), (h * t.rows).into());
    let clip = rect.intersect(g.state.clip());
    if clip.is_empty() {
        return Ok(Value::Null);
    }
    let mut frames = std::collections::HashMap::new();
    for row in (clip.y - rect.y) as i32 / h..=(clip.y + clip.height - 1 - rect.y) as i32 / h {
        for col in (clip.x - rect.x) as i32 / w..=(clip.x + clip.width - 1 - rect.x) as i32 / w {
            let id = t.tile(col, row);
            if id == 0 {
                continue;
            }
            let frame = match frames.entry(id) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(t.sheet.frame(id - 1, 0).map_err(|e| gfx_error(vm, e))?)
                }
            };
            g.state
                .draw_image(
                    &mut g.target.borrow_mut(),
                    frame,
                    x.wrapping_add(col * w),
                    y.wrapping_add(row * h),
                    0,
                )
                .map_err(|e| gfx_error(vm, e))?;
        }
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Value::Int;
    #[test]
    fn animated_cells_share_mapping() {
        let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
        let mut vm = Vm::new(&mut loader);
        super::super::super::register(&mut vm).unwrap();
        let obj = vm.new_object(TILES).unwrap();
        let image = vm.new_object(IMAGE).unwrap();
        vm.attach_native(
            reference(&image).unwrap(),
            Rc::new(RefCell::new(Image::new(4, 2).unwrap())),
        );
        init(
            &mut vm,
            &[obj.clone(), Int(3), Int(2), image, Int(2), Int(2)],
        )
        .unwrap();
        let id = create(&mut vm, &[obj.clone(), Int(2)]).unwrap();
        fill(
            &mut vm,
            &[obj.clone(), Int(1), Int(0), Int(2), Int(2), id.clone()],
        )
        .unwrap();
        let g = payload::<Grid>(&vm, &obj).unwrap();
        assert_eq!(g.borrow().tile(2, 1), 2);
        assert!(fill(&mut vm, &[obj.clone(), Int(3), Int(0), Int(1)]).is_err());
        animated(&mut vm, &[obj, id, Int(1)]).unwrap();
        assert_eq!(g.borrow().tile(1, 0), 1);
        assert_eq!(g.borrow().tile(0, 0), 0);
    }
}
