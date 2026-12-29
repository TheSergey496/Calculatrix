//! Evaluation outcomes: parse strictly, evaluate numerically, round to the configured precision.
//!
//! The shown text is the single source of truth for a result — history stores it and chained
//! editing continues from it — so rounding happens here, once, before anything is displayed.

use calc_domain::{CalcError, Precision};

/// The answer is stored exactly as shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Value(String),
    Error(String),
}

impl Outcome {
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Value(text) | Self::Error(text) => text,
        }
    }

    #[must_use]
    pub const fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

/// Evaluate the current text under the given precision, returning the rounded numeric value.
pub fn evaluate_value(input: &str, precision: Precision) -> Result<f64, CalcError> {
    let expr = calc_parser::parse(input)?;
    let value = calc_numeric::evaluate(&expr)?;
    Ok(calc_numeric::round_real(value, precision))
}

/// Evaluate the current text under the given precision, producing the shown outcome.
#[must_use]
pub fn evaluate(input: &str, precision: Precision) -> Outcome {
    match evaluate_value(input, precision) {
        Ok(value) => Outcome::Value(calc_numeric::format_real(value, precision)),
        Err(error) => Outcome::Error(error.to_string()),
    }
}
