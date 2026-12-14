use super::*;
const GAUGE: &str = "javax/microedition/lcdui/Gauge";
const DATE: &str = "javax/microedition/lcdui/DateField";
const DAY: i64 = 86_400_000;
const MINUTE: i64 = 60_000;

pub(super) fn register(vm: &mut Vm<'_>) {
    register_type(
        vm,
        GAUGE,
        ITEM,
        PUBLIC,
        &[
            ("INDEFINITE", -1),
            ("CONTINUOUS_IDLE", 0),
            ("INCREMENTAL_IDLE", 1),
            ("CONTINUOUS_RUNNING", 2),
            ("INCREMENTAL_UPDATING", 3),
        ],
        &[
            ("<init>", "(Ljava/lang/String;ZII)V", gauge, ACC_PUBLIC),
            (
                "getValue",
                "()I",
                |vm, a| Ok(field(vm, &a[0], "$value")),
                ACC_PUBLIC,
            ),
            ("setValue", "(I)V", set_value, ACC_PUBLIC),
            (
                "getMaxValue",
                "()I",
                |vm, a| Ok(field(vm, &a[0], "$max")),
                ACC_PUBLIC,
            ),
            ("setMaxValue", "(I)V", maximum, ACC_PUBLIC),
            (
                "isInteractive",
                "()Z",
                |vm, a| Ok(field(vm, &a[0], "$interactive")),
                ACC_PUBLIC,
            ),
        ],
    );
    register_type(
        vm,
        DATE,
        ITEM,
        PUBLIC,
        &[("DATE", 1), ("TIME", 2), ("DATE_TIME", 3)],
        &[
            ("<init>", "(Ljava/lang/String;I)V", date, ACC_PUBLIC),
            (
                "<init>",
                "(Ljava/lang/String;ILjava/util/TimeZone;)V",
                date,
                ACC_PUBLIC,
            ),
            ("getDate", "()Ljava/util/Date;", get_date, ACC_PUBLIC),
            ("setDate", "(Ljava/util/Date;)V", set_date, ACC_PUBLIC),
            (
                "getInputMode",
                "()I",
                |vm, a| Ok(field(vm, &a[0], "$mode")),
                ACC_PUBLIC,
            ),
            ("setInputMode", "(I)V", mode, ACC_PUBLIC),
        ],
    );
}
fn gauge(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    set_field(vm, &a[0], "$label", a[1].clone());
    set_field(vm, &a[0], "$interactive", a[2].clone());
    maximum(vm, &[a[0].clone(), a[3].clone()])?;
    set_value(vm, &[a[0].clone(), a[4].clone()])
}
fn maximum(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let max = int(a, 1)?;
    let o = &a[0];
    if max <= 0 && (max != -1 || number(vm, o, "$interactive") != 0) {
        return Err(illegal(vm));
    }
    let value = if max == -1 || number(vm, o, "$max") == -1 {
        0
    } else {
        number(vm, o, "$value").min(max)
    };
    set_field(vm, o, "$max", a[1].clone());
    set_field(vm, o, "$value", Value::Int(value));
    refresh(vm, o)
}
fn set_value(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let max = number(vm, &a[0], "$max");
    let mut v = int(a, 1)?;
    if max == -1 {
        if !(0..=3).contains(&v) {
            return Err(illegal(vm));
        }
    } else {
        v = v.clamp(0, max)
    }
    set_field(vm, &a[0], "$value", Value::Int(v));
    refresh(vm, &a[0])
}
fn date(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    set_field(vm, &a[0], "$label", a[1].clone());
    mode(vm, &[a[0].clone(), a[2].clone()])
}
fn mode(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    if !(1..=3).contains(&int(a, 1)?) {
        return Err(illegal(vm));
    }
    set_field(vm, &a[0], "$mode", a[1].clone());
    store_time(vm, &a[0], field(vm, &a[0], "$time"))
}
fn store_time(vm: &mut Vm<'_>, o: &Value, time: Value) -> NativeResult {
    let normalized = match time {
        Value::Long(t) => match number(vm, o, "$mode") {
            1 => Value::Long(t.saturating_sub(t.rem_euclid(DAY))),
            2 if !(0..DAY).contains(&t) => Value::Null,
            _ => Value::Long(t.saturating_sub(t.rem_euclid(MINUTE))),
        },
        _ => Value::Null,
    };
    set_field(vm, o, "$time", normalized);
    refresh(vm, o)
}
fn set_date(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    store_time(vm, &a[0], field(vm, &a[1], "time"))
}
fn get_date(vm: &mut Vm<'_>, a: &[Value]) -> NativeResult {
    let time = field(vm, &a[0], "$time");
    if time == Value::Null {
        return Ok(time);
    }
    let date = vm.new_object("java/util/Date")?;
    set_field(vm, &date, "time", time);
    Ok(date)
}
pub(super) fn adjust(vm: &mut Vm<'_>, o: &Value, forward: bool) -> NativeResult {
    let delta = if forward { 1 } else { -1 };
    if number(vm, o, "$interactive") != 0 {
        let v = number(vm, o, "$value").saturating_add(delta);
        return set_value(vm, &[o.clone(), Value::Int(v)]);
    }
    if vm.is_instance_of(o, DATE) {
        let mode = number(vm, o, "$mode");
        let mut t = field(vm, o, "$time").as_long().unwrap_or(0);
        t = t.saturating_add(i64::from(delta) * if mode == 1 { DAY } else { MINUTE });
        if mode == 2 {
            t = t.rem_euclid(DAY)
        }
        return store_time(vm, o, Value::Long(t));
    }
    Ok(Value::Null)
}
// March-based Gregorian years put the leap day at the end of each year.
fn calendar(days: i64) -> String {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let d = z.rem_euclid(146097);
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let ordinal = d - (365 * y + y / 4 - y / 100);
    let m = (5 * ordinal + 2) / 153;
    let day = ordinal - (153 * m + 2) / 5 + 1;
    let month = (m + 2) % 12 + 1;
    let year = era * 400 + y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
pub(super) fn describe(vm: &Vm<'_>, o: &Value, s: &mut String) {
    if vm.is_instance_of(o, GAUGE) {
        let max = number(vm, o, "$max");
        if max < 0 {
            s.push_str(" ...")
        } else {
            s.push_str(&format!(" {}/{max}", number(vm, o, "$value")))
        }
    }
    if vm.is_instance_of(o, DATE) {
        let Value::Long(t) = field(vm, o, "$time") else {
            s.push_str(" --");
            return;
        };
        let mode = number(vm, o, "$mode");
        if mode != 2 {
            s.push(' ');
            s.push_str(&calendar(t.div_euclid(DAY)))
        }
        if mode != 1 {
            let m = t.rem_euclid(DAY) / MINUTE;
            s.push_str(&format!(" {:02}:{:02}", m / 60, m % 60))
        }
    }
}
pub(super) fn bar(vm: &Vm<'_>, o: &Value, g: &mut Graphics, image: &mut Image, y: i32) {
    if !vm.is_instance_of(o, GAUGE) {
        return;
    }
    let max = number(vm, o, "$max");
    let width = (image.width() - 8).max(0);
    let filled = if max > 0 {
        (i64::from(width) * i64::from(number(vm, o, "$value")) / i64::from(max)) as i32
    } else {
        width / 3
    };
    g.color = 0xaaaaaa;
    g.fill_rect(image, 4, y, width, 4);
    g.color = 0x00aa66;
    g.fill_rect(image, 4, y, filled, 4);
}
#[test]
fn controls_clamp_and_wrap() {
    assert_eq!(calendar(0), "1970-01-01");
    assert_eq!(calendar(11016), "2000-02-29");
    let mut loader = ferrume_jvm::classloader::ClassLoader::with_bundled_system_lib();
    let mut vm = Vm::new(&mut loader);
    super::super::register(&mut vm).unwrap();
    let g = vm.new_object(GAUGE).unwrap();
    gauge(
        &mut vm,
        &[
            g.clone(),
            Value::Null,
            Value::Int(1),
            Value::Int(10),
            Value::Int(15),
        ],
    )
    .unwrap();
    adjust(&mut vm, &g, false).unwrap();
    assert_eq!(number(&vm, &g, "$value"), 9);
    let d = vm.new_object(DATE).unwrap();
    mode(&mut vm, &[d.clone(), Value::Int(2)]).unwrap();
    adjust(&mut vm, &d, false).unwrap();
    assert_eq!(field(&vm, &d, "$time"), Value::Long(DAY - MINUTE));
}
