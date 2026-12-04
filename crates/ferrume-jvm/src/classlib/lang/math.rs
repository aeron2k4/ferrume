//! `java.lang.Math` natives. CLDC 1.1 floating-point edge cases.

use crate::interpreter::{Value, Vm};

use super::super::{NativeResult, double_arg, float_arg, int_arg, long_arg};
use super::emit;

pub(crate) fn register(vm: &mut Vm<'_>) {
    for (name, descriptor) in emit::math_signatures() {
        vm.register_native("java/lang/Math", name, descriptor, native(name, descriptor));
    }
}

fn native(name: &str, descriptor: &str) -> super::super::NativeFn {
    match (name, descriptor) {
        ("abs", "(I)I") => native_abs_int,
        ("abs", "(J)J") => native_abs_long,
        ("abs", "(F)F") => native_abs_float,
        ("abs", "(D)D") => native_abs_double,
        ("max", "(II)I") => native_max_int,
        ("max", "(JJ)J") => native_max_long,
        ("max", "(FF)F") => native_max_float,
        ("max", "(DD)D") => native_max_double,
        ("min", "(II)I") => native_min_int,
        ("min", "(JJ)J") => native_min_long,
        ("min", "(FF)F") => native_min_float,
        ("min", "(DD)D") => native_min_double,
        ("ceil", _) => native_ceil,
        ("floor", _) => native_floor,
        ("sin", _) => native_sin,
        ("cos", _) => native_cos,
        ("tan", _) => native_tan,
        ("sqrt", _) => native_sqrt,
        ("toDegrees", _) => native_to_degrees,
        ("toRadians", _) => native_to_radians,
        _ => native_abs_int,
    }
}

fn native_abs_int(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(int_arg(args, 0)?.wrapping_abs()))
}
fn native_abs_long(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Long(long_arg(args, 0)?.wrapping_abs()))
}
fn native_abs_float(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Float(float_arg(args, 0)?.abs()))
}
fn native_abs_double(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.abs()))
}
fn native_ceil(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.ceil()))
}
fn native_floor(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.floor()))
}
fn native_sin(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.sin()))
}
fn native_cos(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.cos()))
}
fn native_tan(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.tan()))
}
fn native_sqrt(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.sqrt()))
}
fn native_to_degrees(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.to_degrees()))
}
fn native_to_radians(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(double_arg(args, 0)?.to_radians()))
}

fn native_max_int(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(int_arg(args, 0)?.max(int_arg(args, 1)?)))
}
fn native_max_long(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Long(long_arg(args, 0)?.max(long_arg(args, 1)?)))
}
fn native_max_float(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Float(max_f32(
        float_arg(args, 0)?,
        float_arg(args, 1)?,
    )))
}
fn native_max_double(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(max_f64(
        double_arg(args, 0)?,
        double_arg(args, 1)?,
    )))
}
fn native_min_int(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Int(int_arg(args, 0)?.min(int_arg(args, 1)?)))
}
fn native_min_long(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Long(long_arg(args, 0)?.min(long_arg(args, 1)?)))
}
fn native_min_float(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Float(min_f32(
        float_arg(args, 0)?,
        float_arg(args, 1)?,
    )))
}
fn native_min_double(_vm: &mut Vm<'_>, args: &[Value]) -> NativeResult {
    Ok(Value::Double(min_f64(
        double_arg(args, 0)?,
        double_arg(args, 1)?,
    )))
}

fn max_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a == b {
        if a == 0.0 && b == 0.0 && (!a.is_sign_negative() || !b.is_sign_negative()) {
            0.0
        } else {
            a
        }
    } else if a > b {
        a
    } else {
        b
    }
}
fn min_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a == b {
        if a == 0.0 && b == 0.0 && (a.is_sign_negative() || b.is_sign_negative()) {
            -0.0
        } else {
            a
        }
    } else if a < b {
        a
    } else {
        b
    }
}
fn max_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a == 0.0 && b == 0.0 && (!a.is_sign_negative() || !b.is_sign_negative()) {
            0.0
        } else {
            a
        }
    } else if a > b {
        a
    } else {
        b
    }
}
fn min_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a == 0.0 && b == 0.0 && (a.is_sign_negative() || b.is_sign_negative()) {
            -0.0
        } else {
            a
        }
    } else if a < b {
        a
    } else {
        b
    }
}
