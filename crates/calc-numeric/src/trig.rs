//! Exact special-angle recognition.
//!
//! Two pure decision procedures over values and expression trees:
//!
//! * [`exact_trig`] recognises an argument that is an exact rational multiple of `pi`, reduces
//!   it modulo `2pi`, and decides between an exact table value, a precise domain error, or
//!   evaluation at the exactly reduced angle. It never calls the evaluator; the caller
//!   interprets [`ExactOutcome`].
//! * [`exact_inverse`] snaps the classic special *values* of the inverse functions, by exact
//!   floating-point match only.
//!
//! Only expressions that *structurally contain* the `pi` constant qualify for forward-trig
//! recognition; a bare number never does, which is what keeps genuinely tiny values
//! (`sin(1e-16)`) and nearby non-special angles (`sin(3.14159)`) on the ordinary
//! floating-point path.

use calc_domain::{BinaryOp, CalcError, Constant, Expr, Function};

/// `sqrt(3)/2`, the sine of `pi/3` and cosine of `pi/6`.
const SQRT_3_OVER_2: f64 = 0.866_025_403_784_438_6;
/// `sqrt(3)`, the tangent of `pi/3`.
const SQRT_3: f64 = 1.732_050_807_568_877_2;

/// What the forward-trig recognizer decided about a call. The evaluator carries the decision
/// out, so this module never depends on it.
pub(crate) enum ExactOutcome {
    /// An exact table value (or guarded ratio); the evaluator applies its NaN/overflow gate.
    Value(f64),
    /// A precise domain error at the call site.
    Error(CalcError),
    /// A recognised rational multiple of `pi` that is not a classic special angle: evaluate
    /// the function at this exactly reduced angle instead of the original argument.
    ReducedAngle(f64),
}

/// Recognises an argument that is an exact rational multiple of `pi`, returning `(num, den)`
/// with `den > 0`. Only expressions that *structurally contain* the `pi` constant qualify; a
/// bare number never does, which is what keeps genuinely tiny values (`sin(1e-16)`) and nearby
/// non-special angles (`sin(3.14159)`) on the ordinary floating-point path.
fn pi_rational(expr: &Expr) -> Option<(i64, i64)> {
    match expr {
        Expr::Constant {
            constant: Constant::Pi,
            ..
        } => Some((1, 1)),
        Expr::Neg { operand, .. } => pi_rational(operand).map(|(n, d)| (-n, d)),
        Expr::Binary { op, lhs, rhs, .. } => match op {
            BinaryOp::Add | BinaryOp::Sub => {
                let (a, b) = pi_rational(lhs)?;
                let (c, d) = pi_rational(rhs)?;
                let cb = c.checked_mul(b)?;
                let num = a.checked_mul(d)?.checked_add(if *op == BinaryOp::Add {
                    cb
                } else {
                    cb.checked_neg()?
                })?;
                let den = b.checked_mul(d)?;
                Some(reduce(num, den))
            }
            BinaryOp::Mul => {
                if let Expr::Number { value, .. } = lhs.as_ref() {
                    let (n, d) = pi_rational(rhs)?;
                    let (cn, cd) = rational_coefficient(*value)?;
                    Some(reduce(cn.checked_mul(n)?, cd.checked_mul(d)?))
                } else if let Expr::Number { value, .. } = rhs.as_ref() {
                    let (n, d) = pi_rational(lhs)?;
                    let (cn, cd) = rational_coefficient(*value)?;
                    Some(reduce(cn.checked_mul(n)?, cd.checked_mul(d)?))
                } else {
                    None
                }
            }
            BinaryOp::Div => {
                let Expr::Number { value, .. } = rhs.as_ref() else {
                    return None;
                };
                if *value == 0.0 {
                    return None;
                }
                let (n, d) = pi_rational(lhs)?;
                let (cn, cd) = rational_coefficient(*value)?;
                if cn == 0 {
                    return None;
                }
                Some(reduce(n.checked_mul(cd)?, d.checked_mul(cn)?))
            }
            BinaryOp::Pow => None,
        },
        _ => None,
    }
}

/// Reconstructs a small-denominator rational approximation of a numeric coefficient with a
/// *relative* tolerance. A nonzero value is never approximated as zero, so a tiny coefficient
/// such as `1e-300` in `sin(1e-300*pi)` is rejected and the genuine tiny result is preserved.
#[allow(clippy::cast_possible_truncation)]
fn rational_coefficient(x: f64) -> Option<(i64, i64)> {
    if x == 0.0 {
        return Some((0, 1));
    }
    if !x.is_finite() {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    for den in 1i64..=12 {
        let scaled = x * den as f64;
        let num = scaled.round() as i64;
        if num == 0 || num.abs() > 1_000_000_000 {
            continue;
        }
        if (scaled - num as f64).abs() <= 1e-9 * scaled.abs() {
            return Some(reduce(num, den));
        }
    }
    None
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

/// Reduces a fraction and normalises the sign so the denominator is positive.
fn reduce(num: i64, den: i64) -> (i64, i64) {
    if den == 0 {
        return (num, 1);
    }
    let (mut n, mut d) = (num, den);
    if d < 0 {
        n = -n;
        d = -d;
    }
    let g = gcd(n, d);
    (n / g, d / g)
}

/// Exact sine of a reduced reference angle `num/den * pi` in `[0, pi/2]`, when it is one of the
/// classic special angles. `None` for anything outside the table.
fn sin_reference(num: i64, den: i64) -> Option<f64> {
    match (num, den) {
        (0, _) => Some(0.0),
        (1, 6) => Some(0.5),
        (1, 4) => Some(std::f64::consts::FRAC_1_SQRT_2),
        (1, 3) => Some(SQRT_3_OVER_2),
        (1, 2) => Some(1.0),
        _ => None,
    }
}

/// Exact cosine of a reduced reference angle `num/den * pi` in `[0, pi/2]`.
fn cos_reference(num: i64, den: i64) -> Option<f64> {
    match (num, den) {
        (0, _) => Some(1.0),
        (1, 6) => Some(SQRT_3_OVER_2),
        (1, 4) => Some(std::f64::consts::FRAC_1_SQRT_2),
        (1, 3) => Some(0.5),
        (1, 2) => Some(0.0),
        _ => None,
    }
}

/// Evaluates a forward trigonometric call exactly when its argument is a recognised rational
/// multiple of `pi`. The angle is reduced modulo `2pi` first (so `sin(100*pi)` is exactly zero),
/// then mapped to a reference angle with quadrant signs. Non-table rationals still benefit from
/// the exact reduction and are evaluated at the reduced angle.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn exact_trig(function: Function, arg: &Expr, at: usize) -> Option<ExactOutcome> {
    if !matches!(
        function,
        Function::Sin
            | Function::Cos
            | Function::Tan
            | Function::Cot
            | Function::Sec
            | Function::Csc
    ) {
        return None;
    }
    let (num, den) = pi_rational(arg)?;
    let (num, den) = reduce(num, den);
    let period = den.checked_mul(2)?;
    let r = num.rem_euclid(period);

    // Reference angle in `[0, pi/2]` plus the signs of sine and cosine in this quadrant.
    let (ref_n, ref_d, sign_s, sign_c) = if 2 * r <= den {
        (r, den, 1.0, 1.0)
    } else if r <= den {
        (den - r, den, 1.0, -1.0)
    } else if 2 * r <= 3 * den {
        (r - den, den, -1.0, -1.0)
    } else {
        (period - r, den, -1.0, 1.0)
    };
    let (ref_n, ref_d) = reduce(ref_n, ref_d);

    let (Some(s), Some(c)) = (sin_reference(ref_n, ref_d), cos_reference(ref_n, ref_d)) else {
        // Recognised rational, but not a classic special angle: evaluate at the exactly reduced
        // angle rather than the (possibly huge) original argument.
        let angle = (r as f64 / den as f64) * std::f64::consts::PI;
        return Some(ExactOutcome::ReducedAngle(angle));
    };
    let s = sign_s * s;
    let c = sign_c * c;

    let value = match function {
        Function::Sin => s,
        Function::Cos => c,
        Function::Tan => {
            if c == 0.0 {
                return Some(ExactOutcome::Error(CalcError::Undefined));
            }
            s / c
        }
        Function::Cot => {
            if s == 0.0 {
                return Some(ExactOutcome::Error(CalcError::DivisionByZero { at }));
            }
            c / s
        }
        Function::Sec => {
            if c == 0.0 {
                return Some(ExactOutcome::Error(CalcError::DivisionByZero { at }));
            }
            1.0 / c
        }
        Function::Csc => {
            if s == 0.0 {
                return Some(ExactOutcome::Error(CalcError::DivisionByZero { at }));
            }
            1.0 / s
        }
        _ => return None,
    };
    Some(ExactOutcome::Value(value))
}

/// Exact inverse-trig values for the classic special *values*. Only an exact floating-point
/// match snaps, so `asin(0.5000000001)` is untouched.
#[allow(clippy::float_cmp)]
pub(crate) fn exact_inverse(function: Function, x: f64) -> Option<f64> {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_4, FRAC_PI_6, PI};
    let h = std::f64::consts::FRAC_1_SQRT_2;
    match function {
        Function::Asin => match x {
            0.0 => Some(0.0),
            1.0 => Some(FRAC_PI_2),
            -1.0 => Some(-FRAC_PI_2),
            0.5 => Some(FRAC_PI_6),
            -0.5 => Some(-FRAC_PI_6),
            v if v == h => Some(FRAC_PI_4),
            v if v == -h => Some(-FRAC_PI_4),
            v if v == SQRT_3_OVER_2 => Some(FRAC_PI_3),
            v if v == -SQRT_3_OVER_2 => Some(-FRAC_PI_3),
            _ => None,
        },
        Function::Acos => match x {
            1.0 => Some(0.0),
            -1.0 => Some(PI),
            0.0 => Some(FRAC_PI_2),
            0.5 => Some(FRAC_PI_3),
            -0.5 => Some(2.0 * FRAC_PI_3),
            v if v == h => Some(FRAC_PI_4),
            v if v == -h => Some(3.0 * FRAC_PI_4),
            v if v == SQRT_3_OVER_2 => Some(FRAC_PI_6),
            v if v == -SQRT_3_OVER_2 => Some(5.0 * FRAC_PI_6),
            _ => None,
        },
        Function::Atan => match x {
            0.0 => Some(0.0),
            1.0 => Some(FRAC_PI_4),
            -1.0 => Some(-FRAC_PI_4),
            v if v == SQRT_3 => Some(FRAC_PI_3),
            v if v == -SQRT_3 => Some(-FRAC_PI_3),
            v if v == 1.0 / SQRT_3 => Some(FRAC_PI_6),
            v if v == -1.0 / SQRT_3 => Some(-FRAC_PI_6),
            _ => None,
        },
        _ => None,
    }
}
