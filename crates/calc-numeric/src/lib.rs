//! AST evaluation, scalar mathematics, numeric formatting and rounding policy.
//!
//! Boundary: never parses text, never touches storage or UI.
#![forbid(unsafe_code)]

use calc_domain::{BinaryOp, CalcError, Expr};

/// Evaluates a parsed expression to a real number.
///
/// Phase One is real-valued only. Complex, exact-rational and quantity values arrive with
/// later phases and will extend the return type, not this call site's contract.
// Exact float comparison is intentional: only a true zero denominator is an error.
#[allow(clippy::float_cmp)]
pub fn evaluate(expr: &Expr) -> Result<f64, CalcError> {
    match expr {
        Expr::Number(value) => Ok(*value),
        Expr::Neg { operand, .. } => Ok(-evaluate(operand)?),
        Expr::Binary {
            op, lhs, rhs, span, ..
        } => {
            let left = evaluate(lhs)?;
            let right = evaluate(rhs)?;
            let value = match op {
                BinaryOp::Add => left + right,
                BinaryOp::Sub => left - right,
                BinaryOp::Mul => left * right,
                BinaryOp::Div => {
                    if right == 0.0 {
                        return Err(CalcError::DivisionByZero { at: span.start });
                    }
                    left / right
                }
            };
            if value.is_finite() {
                Ok(value)
            } else {
                Err(CalcError::Overflow)
            }
        }
    }
}

/// Display policy: ten decimal places inside the "human" magnitude window, nine significant
/// digits in scientific notation outside it. Trailing zeros are stripped so `0.1+0.2` reads
/// as `0.3`. Output is always re-parseable by `calc-parser`.
#[must_use]
pub fn format_real(value: f64) -> String {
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

    let magnitude = value.abs();
    if magnitude > 0.0 && (magnitude >= 1e15 || magnitude < 1e-9) {
        let raw = format!("{value:.9e}");
        if let Some((mantissa, exponent)) = raw.split_once('e') {
            let mantissa = trim_decimal_zeros(mantissa);
            let exponent: i32 = exponent.parse().unwrap_or(0);
            return format!("{mantissa}e{exponent}");
        }
        return raw;
    }

    let trimmed = trim_decimal_zeros(&format!("{value:.10}"));
    if trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed
    }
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
    use super::{evaluate, format_real};
    use calc_domain::CalcError;
    use calc_parser::parse;

    fn calc(input: &str) -> Result<String, CalcError> {
        Ok(format_real(evaluate(&parse(input)?)?))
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
    fn decimals_and_display_rounding() {
        assert_eq!(calc("0.1+0.2").unwrap(), "0.3");
        assert_eq!(calc("10/4").unwrap(), "2.5");
        assert_eq!(calc(".5+.25").unwrap(), "0.75");
        assert_eq!(calc("5.").unwrap(), "5");
        assert_eq!(calc("1/3").unwrap(), "0.3333333333");
        assert_eq!(calc("2/3").unwrap(), "0.6666666667");
        assert_eq!(calc("1/8").unwrap(), "0.125");
        assert_eq!(calc("0-0").unwrap(), "0");
    }

    #[test]
    fn scientific_notation_round_trips() {
        assert_eq!(calc("1e3").unwrap(), "1000");
        assert_eq!(calc("2e-3").unwrap(), "0.002");
        assert_eq!(calc("123456789*1000000000").unwrap(), "1.23456789e17");
        let shown = calc("1/8000000000").unwrap();
        assert_eq!(shown, "1.25e-10");
        assert_eq!(calc(&shown).unwrap(), shown);
    }

    #[test]
    fn division_by_zero_and_overflow() {
        assert_eq!(calc("1/0"), Err(CalcError::DivisionByZero { at: 1 }));
        assert_eq!(calc("2/0*3"), Err(CalcError::DivisionByZero { at: 1 }));
        assert_eq!(calc("1/0.0"), Err(CalcError::DivisionByZero { at: 1 }));
        assert_eq!(calc("1e308*10"), Err(CalcError::Overflow));
    }

    #[test]
    fn formats_special_values() {
        assert_eq!(format_real(f64::NAN), "undefined");
        assert_eq!(format_real(f64::INFINITY), "\u{221e}");
        assert_eq!(format_real(f64::NEG_INFINITY), "-\u{221e}");
        assert_eq!(format_real(-0.0), "0");
    }
}
