//! AST evaluation, scalar mathematics, numeric formatting and rounding policy.
//!
//! Boundary: never parses text, never touches storage or UI.
//!
//! Calculus evaluation is deliberately partial and explicit: functions, constants, powers and
//! *finite* summations/products compute; derivatives, differentials, the imaginary unit and
//! infinite bounds report [`CalcError::Unsupported`] rather than pretending to produce a value.
//! Rendering never depends on any of this succeeding.
//!
//! Trigonometric identities are recognised *structurally*: an argument that is an exact rational
//! multiple of `pi` (built from the `pi` constant, numbers and `+ - * /`) is reduced modulo `2pi`
//! and evaluated at its exact special-angle value. This removes artifacts such as
//! `sin(pi) = 1.22e-16` without ever rounding a genuinely tiny nonzero result: a bare numeric
//! argument (no `pi` in the tree) is never snapped, so `sin(1e-16)` and `sin(3.14159)` keep their
//! true floating-point values.
#![forbid(unsafe_code)]

use calc_domain::{BigOpKind, BinaryOp, CalcError, Constant, Expr, Function, Precision};

/// Maximum number of terms a finite summation/product will expand before refusing.
const MAX_TERMS: f64 = 100_000.0;

/// `sqrt(3)/2`, the sine of `pi/3` and cosine of `pi/6`.
const SQRT_3_OVER_2: f64 = 0.866_025_403_784_438_6;
/// `sqrt(3)`, the tangent of `pi/3`.
const SQRT_3: f64 = 1.732_050_807_568_877_2;

/// Evaluates a parsed expression to a real number, unrounded.
///
/// The editing-only nodes (`Hole`, `Invalid`, `Seq`) are rejected: they exist so the renderer
/// can show incomplete or malformed input, never so it can be evaluated. Evaluation always
/// runs on the strict parser's output, which never contains them; these arms keep the match
/// exhaustive and make the rendering/evaluation separation explicit.
pub fn evaluate(expr: &Expr) -> Result<f64, CalcError> {
    let mut scope: Vec<(char, f64)> = Vec::new();
    eval(expr, &mut scope)
}

fn eval(expr: &Expr, scope: &mut Vec<(char, f64)>) -> Result<f64, CalcError> {
    match expr {
        Expr::Number { value, .. } => Ok(*value),
        Expr::Hole { .. } => Err(CalcError::UnexpectedEnd),
        Expr::Invalid { span } => Err(CalcError::UnexpectedCharacter { at: span.start }),
        Expr::Seq { span, .. } => Err(CalcError::ExpectedOperator { at: span.start }),
        Expr::Neg { operand, .. } => Ok(-eval(operand, scope)?),
        Expr::Constant { constant, .. } => match constant {
            Constant::Pi => Ok(std::f64::consts::PI),
            Constant::E => Ok(std::f64::consts::E),
            Constant::ImaginaryUnit => Err(CalcError::Unsupported {
                feature: "Complex numbers",
            }),
        },
        Expr::Infinity { .. } => Err(CalcError::Unsupported {
            feature: "Infinity as a value",
        }),
        Expr::Variable { name, span } => scope
            .iter()
            .rev()
            .find(|(bound, _)| bound == name)
            .map(|(_, value)| *value)
            .ok_or(CalcError::UnknownVariable { at: span.start }),
        Expr::Call {
            function,
            arg,
            name_span,
            ..
        } => {
            // Exact-angle recognition runs on the *expression*, so only a symbolic `pi` multiple
            // is snapped; a plain numeric argument always takes the ordinary floating-point path.
            if let Some(exact) = exact_trig(*function, arg, name_span.start) {
                return exact;
            }
            let x = eval(arg, scope)?;
            apply_function(*function, x, name_span.start)
        }
        Expr::BigOp {
            kind,
            index,
            lower,
            upper,
            body,
            ..
        } => eval_big_op(*kind, index, lower, upper, body, scope),
        Expr::Derivative { .. } => Err(CalcError::Unsupported {
            feature: "Symbolic differentiation",
        }),
        Expr::Differential { .. } => Err(CalcError::Unsupported {
            feature: "Differentials",
        }),
        Expr::Binary {
            op,
            lhs,
            rhs,
            op_span,
            ..
        } => {
            let left = eval(lhs, scope)?;
            let right = eval(rhs, scope)?;
            let value = match op {
                BinaryOp::Add => left + right,
                BinaryOp::Sub => left - right,
                BinaryOp::Mul => left * right,
                BinaryOp::Div => {
                    if right == 0.0 {
                        return Err(CalcError::DivisionByZero { at: op_span.start });
                    }
                    left / right
                }
                BinaryOp::Pow => left.powf(right),
            };
            finish(value)
        }
    }
}

/// Maps a raw floating-point result to a value or a precise error. NaN is undefined; infinities
/// overflow. Exact float comparison is intentional: only a true zero denominator is an error.
#[allow(clippy::float_cmp)]
fn finish(value: f64) -> Result<f64, CalcError> {
    if value.is_nan() {
        Err(CalcError::Undefined)
    } else if value.is_finite() {
        Ok(value)
    } else {
        Err(CalcError::Overflow)
    }
}

#[allow(clippy::float_cmp)]
fn apply_function(function: Function, x: f64, at: usize) -> Result<f64, CalcError> {
    let value = match function {
        Function::Sin => x.sin(),
        Function::Cos => x.cos(),
        Function::Tan => x.tan(),
        Function::Cot => {
            let s = x.sin();
            if s == 0.0 {
                return Err(CalcError::DivisionByZero { at });
            }
            x.cos() / s
        }
        Function::Sec => {
            let c = x.cos();
            if c == 0.0 {
                return Err(CalcError::DivisionByZero { at });
            }
            1.0 / c
        }
        Function::Csc => {
            let s = x.sin();
            if s == 0.0 {
                return Err(CalcError::DivisionByZero { at });
            }
            1.0 / s
        }
        Function::Asin => {
            if !(-1.0..=1.0).contains(&x) {
                return Err(CalcError::Undefined);
            }
            exact_inverse(function, x).unwrap_or_else(|| x.asin())
        }
        Function::Acos => {
            if !(-1.0..=1.0).contains(&x) {
                return Err(CalcError::Undefined);
            }
            exact_inverse(function, x).unwrap_or_else(|| x.acos())
        }
        Function::Atan => exact_inverse(function, x).unwrap_or_else(|| x.atan()),
        Function::Acot => {
            if x == 0.0 {
                std::f64::consts::FRAC_PI_2
            } else if x > 0.0 {
                (1.0 / x).atan()
            } else {
                (1.0 / x).atan() + std::f64::consts::PI
            }
        }
        Function::Asec => {
            if x == 0.0 || x.abs() < 1.0 {
                return Err(CalcError::Undefined);
            }
            (1.0 / x).acos()
        }
        Function::Acsc => {
            if x == 0.0 || x.abs() < 1.0 {
                return Err(CalcError::Undefined);
            }
            (1.0 / x).asin()
        }
    };
    finish(value)
}

// ---------------------------------------------------------------------------
// Exact special-angle recognition
// ---------------------------------------------------------------------------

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
fn exact_trig(function: Function, arg: &Expr, at: usize) -> Option<Result<f64, CalcError>> {
    if !matches!(
        function,
        Function::Sin | Function::Cos | Function::Tan | Function::Cot | Function::Sec | Function::Csc
    ) {
        return None;
    }
    let (n, d) = pi_rational(arg)?;
    let (n, d) = reduce(n, d);
    let period = d.checked_mul(2)?;
    let r = n.rem_euclid(period);

    // Reference angle in `[0, pi/2]` plus the signs of sine and cosine in this quadrant.
    let (ref_n, ref_d, sign_s, sign_c) = if 2 * r <= d {
        (r, d, 1.0, 1.0)
    } else if r <= d {
        (d - r, d, 1.0, -1.0)
    } else if 2 * r <= 3 * d {
        (r - d, d, -1.0, -1.0)
    } else {
        (period - r, d, -1.0, 1.0)
    };
    let (ref_n, ref_d) = reduce(ref_n, ref_d);

    let (Some(s), Some(c)) = (sin_reference(ref_n, ref_d), cos_reference(ref_n, ref_d)) else {
        // Recognised rational, but not a classic special angle: evaluate at the exactly reduced
        // angle rather than the (possibly huge) original argument.
        let angle = (r as f64 / d as f64) * std::f64::consts::PI;
        return Some(apply_function(function, angle, at));
    };
    let s = sign_s * s;
    let c = sign_c * c;

    let value = match function {
        Function::Sin => s,
        Function::Cos => c,
        Function::Tan => {
            if c == 0.0 {
                return Some(Err(CalcError::Undefined));
            }
            s / c
        }
        Function::Cot => {
            if s == 0.0 {
                return Some(Err(CalcError::DivisionByZero { at }));
            }
            c / s
        }
        Function::Sec => {
            if c == 0.0 {
                return Some(Err(CalcError::DivisionByZero { at }));
            }
            1.0 / c
        }
        Function::Csc => {
            if s == 0.0 {
                return Some(Err(CalcError::DivisionByZero { at }));
            }
            1.0 / s
        }
        _ => return None,
    };
    Some(finish(value))
}

/// Exact inverse-trig values for the classic special *values*. Only an exact floating-point
/// match snaps, so `asin(0.5000000001)` is untouched.
#[allow(clippy::float_cmp)]
fn exact_inverse(function: Function, x: f64) -> Option<f64> {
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

#[allow(
    clippy::float_cmp,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn eval_big_op(
    kind: BigOpKind,
    index: &Expr,
    lower: &Expr,
    upper: &Expr,
    body: &Expr,
    scope: &mut Vec<(char, f64)>,
) -> Result<f64, CalcError> {
    if matches!(upper, Expr::Infinity { .. }) {
        return Err(CalcError::Unsupported {
            feature: "Infinite summation/product",
        });
    }
    let Expr::Variable { name, .. } = index else {
        return Err(CalcError::InvalidBounds);
    };
    let lo = eval(lower, scope)?;
    let hi = eval(upper, scope)?;
    if lo.fract().abs() > 1e-9 || hi.fract().abs() > 1e-9 || lo > hi {
        return Err(CalcError::InvalidBounds);
    }
    let count = hi - lo + 1.0;
    if count > MAX_TERMS {
        return Err(CalcError::TooManyTerms);
    }
    let count = count as usize;
    let mut acc = match kind {
        BigOpKind::Sum => 0.0,
        BigOpKind::Prod => 1.0,
    };
    for step in 0..count {
        let k = lo + step as f64;
        scope.push((*name, k));
        let term = eval(body, scope);
        scope.pop();
        let term = term?;
        acc = match kind {
            BigOpKind::Sum => acc + term,
            BigOpKind::Prod => acc * term,
        };
        if !acc.is_finite() {
            return finish(acc);
        }
    }
    finish(acc)
}

/// The one rounding policy. Ten significant-looking decimals by default; `precision` decides.
///
/// Magnitudes outside the human window use scientific notation with the same number of
/// decimal places in the mantissa. Trailing zeros are stripped, so `0.1+0.2` reads `0.3`.
/// Rounding is half-to-even, matching the platform formatter. Output is always valid input
/// for `calc-parser`, which is what makes chaining and copying lossless *at this precision*.
#[must_use]
pub fn format_real(value: f64, precision: Precision) -> String {
    if value.is_nan() {
        return "undefined".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-\u{221e}".to_string()
        } else {
            "\u{221e}".to_string()
        };
    }

    let places = usize::from(precision.decimals());
    let magnitude = value.abs();
    if magnitude > 0.0 && (magnitude >= 1e15 || magnitude < 1e-9) {
        let raw = format!("{value:.places$e}");
        if let Some((mantissa, exponent)) = raw.split_once('e') {
            let mantissa = trim_decimal_zeros(mantissa);
            let exponent: i32 = exponent.parse().unwrap_or(0);
            return format!("{mantissa}e{exponent}");
        }
        return raw;
    }

    let trimmed = trim_decimal_zeros(&format!("{value:.places$}"));
    if trimmed == "-0" || trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed
    }
}

/// The value the user actually sees, as a number. Everything downstream — the stored answer,
/// the chained expression, the copied answer — uses this, so what is shown is what computes.
#[must_use]
pub fn round_real(value: f64, precision: Precision) -> f64 {
    format_real(value, precision)
        .parse::<f64>()
        .unwrap_or(value)
}

fn trim_decimal_zeros(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{evaluate, format_real, round_real};
    use calc_domain::{CalcError, Expr, Precision, Span};
    use calc_parser::parse;

    fn calc(input: &str) -> Result<String, CalcError> {
        Ok(format_real(evaluate(&parse(input)?)?, Precision::default()))
    }

    fn at(input: &str, decimals: u8) -> String {
        format_real(
            evaluate(&parse(input).unwrap()).unwrap(),
            Precision::new(decimals),
        )
    }

    fn value(input: &str) -> f64 {
        evaluate(&parse(input).unwrap()).unwrap()
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(calc("2+3*4").unwrap(), "14");
        assert_eq!(calc("(2+3)*4").unwrap(), "20");
        assert_eq!(calc("2+3*4-6/2").unwrap(), "11");
        assert_eq!(calc("2*(3+4*(5-1))").unwrap(), "38");
        assert_eq!(calc("8/2/2").unwrap(), "2");
        assert_eq!(calc("10-3-2").unwrap(), "5");
    }

    #[test]
    fn unary_minus() {
        assert_eq!(calc("-2+3").unwrap(), "1");
        assert_eq!(calc("2*-3").unwrap(), "-6");
        assert_eq!(calc("-(2+3)*2").unwrap(), "-10");
        assert_eq!(calc("--5").unwrap(), "5");
        assert_eq!(calc("3.5*-2").unwrap(), "-7");
    }

    #[test]
    fn decimals_and_default_rounding() {
        assert_eq!(calc("0.1+0.2").unwrap(), "0.3");
        assert_eq!(calc("10/4").unwrap(), "2.5");
        assert_eq!(calc(".5+.25").unwrap(), "0.75");
        assert_eq!(calc("5.").unwrap(), "5");
        assert_eq!(calc("1/3").unwrap(), "0.3333333333");
        assert_eq!(calc("1/8").unwrap(), "0.125");
        assert_eq!(calc("0-0").unwrap(), "0");
    }

    #[test]
    fn precision_setting_changes_every_result() {
        assert_eq!(at("1/3", 0), "0");
        assert_eq!(at("1/3", 2), "0.33");
        assert_eq!(at("1/3", 6), "0.333333");
        assert_eq!(at("2/3", 4), "0.6667");
        assert_eq!(at("1/8", 2), "0.12");
        assert_eq!(at("123456789*1000000000", 3), "1.235e17");
        assert_eq!(at("1/8000000000", 4), "1.25e-10");
    }

    #[test]
    fn rounded_value_and_shown_text_agree() {
        for input in ["0.1+0.2", "1/3", "2/3", "125*8", "1/8000000000"] {
            for decimals in [0u8, 2, 6, 10, 15] {
                let precision = Precision::new(decimals);
                let raw = evaluate(&parse(input).unwrap()).unwrap();
                let shown = format_real(raw, precision);
                let rounded = round_real(raw, precision);
                assert_eq!(format_real(rounded, precision), shown, "{input} @ {decimals}");
                assert_eq!(evaluate(&parse(&shown).unwrap()).unwrap(), rounded);
            }
        }
    }

    #[test]
    fn scientific_notation_round_trips() {
        assert_eq!(calc("1e3").unwrap(), "1000");
        assert_eq!(calc("2e-3").unwrap(), "0.002");
        let shown = calc("1/8000000000").unwrap();
        assert_eq!(calc(&shown).unwrap(), shown);
    }

    #[test]
    fn division_by_zero_and_overflow() {
        assert_eq!(calc("1/0"), Err(CalcError::DivisionByZero { at: 1 }));
        assert_eq!(calc("2/0*3"), Err(CalcError::DivisionByZero { at: 1 }));
        assert_eq!(calc("1e308*10"), Err(CalcError::Overflow));
    }

    #[test]
    fn formats_special_values() {
        let p = Precision::default();
        assert_eq!(format_real(f64::NAN, p), "undefined");
        assert_eq!(format_real(f64::INFINITY, p), "\u{221e}");
        assert_eq!(format_real(f64::NEG_INFINITY, p), "-\u{221e}");
        assert_eq!(format_real(-0.0, p), "0");
    }

    #[test]
    fn editing_only_nodes_are_not_values() {
        let point = Span::new(0, 0);
        assert!(evaluate(&Expr::Hole { span: point }).is_err());
        assert!(evaluate(&Expr::Invalid { span: point }).is_err());
        assert!(
            evaluate(&Expr::Seq {
                items: vec![Expr::Number { value: 1.0, span: point }],
                span: point,
            })
                .is_err()
        );
    }

    #[test]
    fn powers_evaluate_with_correct_precedence() {
        assert_eq!(calc("2^10").unwrap(), "1024");
        assert_eq!(calc("-2^2").unwrap(), "-4");
        assert_eq!(calc("2^3^2").unwrap(), "512");
        assert_eq!(calc("9^0.5").unwrap(), "3");
        assert_eq!(calc("2^-2").unwrap(), "0.25");
    }

    #[test]
    fn power_domain_errors() {
        assert_eq!(calc("(-8)^0.5"), Err(CalcError::Undefined));
        assert_eq!(calc("0^-1"), Err(CalcError::Overflow));
    }

    #[test]
    fn constants_and_trig_evaluate_in_radians() {
        assert!((value("pi") - std::f64::consts::PI).abs() < 1e-12);
        assert!((value("e") - std::f64::consts::E).abs() < 1e-12);
        assert!(value("sin(0)").abs() < 1e-12);
        assert!((value("cos(0)") - 1.0).abs() < 1e-12);
        assert!((value("sin(pi/2)") - 1.0).abs() < 1e-9);
        assert!((value("tan(pi/4)") - 1.0).abs() < 1e-9);
        assert!((value("asin(1)") - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((value("atan(1)") - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
    }

    #[test]
    fn reciprocal_trig_and_domain_errors() {
        assert!((value("sec(0)") - 1.0).abs() < 1e-12);
        assert!((value("csc(pi/2)") - 1.0).abs() < 1e-9);
        assert!(matches!(
            evaluate(&parse("cot(0)").unwrap()),
            Err(CalcError::DivisionByZero { .. })
        ));
        assert_eq!(calc("asin(2)"), Err(CalcError::Undefined));
        assert_eq!(calc("asec(0.5)"), Err(CalcError::Undefined));
    }

    #[test]
    fn finite_summation_and_product_evaluate() {
        assert_eq!(calc("sum(k,1,10,k)").unwrap(), "55");
        assert_eq!(calc("sum(k,1,4,k^2)").unwrap(), "30");
        assert_eq!(calc("prod(k,1,5,k)").unwrap(), "120");
        assert_eq!(calc("sum(k,0,3,2^k)").unwrap(), "15");
        assert_eq!(calc("sum(k,1,100,1/k^2)").unwrap(), "1.6349839002");
    }

    #[test]
    fn summation_bounds_are_validated() {
        assert_eq!(calc("sum(k,1,0,k)"), Err(CalcError::InvalidBounds));
        assert_eq!(calc("sum(k,1.5,3,k)"), Err(CalcError::InvalidBounds));
        assert_eq!(calc("sum(k,1,1000000,k)"), Err(CalcError::TooManyTerms));
        assert!(matches!(
            evaluate(&parse("sum(k,1,inf,k)").unwrap()),
            Err(CalcError::Unsupported { .. })
        ));
    }

    #[test]
    fn deferred_calculus_operations_are_explicitly_unsupported() {
        for input in ["diff(x,x^2)", "pdiff(y,f)", "d(x)", "i", "2*i"] {
            assert!(
                matches!(evaluate(&parse(input).unwrap()), Err(CalcError::Unsupported { .. })),
                "{input:?} should be explicitly unsupported"
            );
        }
    }

    #[test]
    fn free_variables_are_unknown_until_bound() {
        assert!(matches!(
            evaluate(&parse("x+1").unwrap()),
            Err(CalcError::UnknownVariable { .. })
        ));
        assert_eq!(calc("sum(k,1,3,k)").unwrap(), "6");
    }

    // ---- Exact special-angle handling ----------------------------------------

    #[test]
    fn sin_pi_is_exactly_zero() {
        assert_eq!(calc("sin(pi)").unwrap(), "0");
        assert_eq!(value("sin(pi)"), 0.0);
        assert_eq!(calc("sin(0)").unwrap(), "0");
        assert_eq!(calc("cos(pi)").unwrap(), "-1");
        assert_eq!(calc("cos(0)").unwrap(), "1");
    }

    #[test]
    fn classic_special_angles_are_exact() {
        assert_eq!(value("sin(pi/2)"), 1.0);
        assert_eq!(value("cos(pi/2)"), 0.0);
        assert_eq!(value("sin(pi/6)"), 0.5);
        assert_eq!(value("cos(pi/3)"), 0.5);
        assert_eq!(value("tan(pi/4)"), 1.0);
        assert_eq!(value("sin(2*pi)"), 0.0);
        assert_eq!(value("cos(2*pi)"), 1.0);
        assert_eq!(value("sin(-pi)"), 0.0);
        assert_eq!(value("cos(-pi)"), -1.0);
        assert!((value("sin(pi/4)") - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-15);
        assert!((value("cos(pi/6)") - 0.866_025_403_784_438_6).abs() < 1e-15);
    }

    #[test]
    fn large_multiples_reduce_exactly() {
        assert_eq!(value("sin(100*pi)"), 0.0);
        assert_eq!(value("cos(1000*pi)"), 1.0);
        assert_eq!(value("sin(100*pi+pi/2)"), 1.0);
        assert_eq!(value("sin(pi+pi)"), 0.0);
    }

    #[test]
    fn undefined_and_zero_reciprocal_angles_are_exact() {
        assert!(matches!(
            evaluate(&parse("tan(pi/2)").unwrap()),
            Err(CalcError::Undefined)
        ));
        assert!(matches!(
            evaluate(&parse("cot(pi)").unwrap()),
            Err(CalcError::DivisionByZero { .. })
        ));
        assert!(matches!(
            evaluate(&parse("sec(pi/2)").unwrap()),
            Err(CalcError::DivisionByZero { .. })
        ));
        assert_eq!(value("csc(pi/2)"), 1.0);
    }

    #[test]
    fn genuinely_tiny_values_are_preserved() {
        let tiny = value("sin(1e-16)");
        assert!(tiny > 0.0 && tiny < 1e-15, "sin(1e-16) = {tiny}");
        assert_eq!(value("sin(1e-300)"), 1e-300);
        let tiny_pi = value("sin(1e-300*pi)");
        assert!(tiny_pi > 0.0, "sin(1e-300*pi) = {tiny_pi}");
        assert_ne!(calc("1/8000000000").unwrap(), "0");
    }

    #[test]
    fn nearby_non_special_angles_are_not_snapped() {
        let v = value("sin(3.14159)");
        assert!(v > 1e-6, "sin(3.14159) = {v}");
        let w = value("sin(0.33*pi)");
        assert!((w - (0.33 * std::f64::consts::PI).sin()).abs() < 1e-12);
        assert_ne!(value("cos(3.14)"), -1.0);
    }

    #[test]
    fn inverse_special_values_are_exact() {
        assert_eq!(value("asin(0)"), 0.0);
        assert_eq!(value("asin(1)"), std::f64::consts::FRAC_PI_2);
        assert_eq!(value("acos(1)"), 0.0);
        assert_eq!(value("atan(0)"), 0.0);
        assert!((value("asin(0.5)") - std::f64::consts::FRAC_PI_6).abs() < 1e-15);
        assert!((value("acos(0.5)") - std::f64::consts::FRAC_PI_3).abs() < 1e-15);
        assert!((value("atan(1)") - std::f64::consts::FRAC_PI_4).abs() < 1e-15);
        let v = value("asin(0.5000000001)");
        assert!((v - 0.5000000001f64.asin()).abs() < 1e-15);
    }

    #[test]
    fn nested_sums_with_distinct_indices_evaluate() {
        assert_eq!(calc("sum(k,1,10,sum(n,1,k,k*n))").unwrap(), "1705");
        assert_eq!(calc("prod(k,1,4,prod(n,1,2,k+n))").unwrap(), "43200");
    }
}