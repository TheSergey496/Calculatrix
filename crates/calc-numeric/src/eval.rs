//! The scalar evaluator: expression dispatch, function application, finite summation/product
//! expansion, and `finish` — the single gate that maps raw floating-point results to values or
//! precise errors.
//!
//! Exact-angle recognition is consulted on the *expression* before numeric evaluation, so only
//! a symbolic `pi` multiple is snapped; the recognizer ([`crate::trig`]) returns a decision and
//! this module carries it out.

use crate::trig::{ExactOutcome, exact_inverse, exact_trig};
use calc_domain::{BigOpKind, BinaryOp, CalcError, Constant, Expr, Function};

/// Maximum number of terms a finite summation/product will expand before refusing.
const MAX_TERMS: f64 = 100_000.0;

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
            match exact_trig(*function, arg, name_span.start) {
                Some(ExactOutcome::Value(value)) => return finish(value),
                Some(ExactOutcome::Error(error)) => return Err(error),
                Some(ExactOutcome::ReducedAngle(angle)) => {
                    return apply_function(*function, angle, name_span.start);
                }
                None => {}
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
    #[allow(clippy::cast_precision_loss)]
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
