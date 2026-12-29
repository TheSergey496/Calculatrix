//! Shared fixtures: parse strictly, evaluate, and format at a chosen precision.

use crate::{evaluate, format_real};
use calc_domain::{CalcError, Precision};
use calc_parser::parse;

pub(super) fn calc(input: &str) -> Result<String, CalcError> {
    Ok(format_real(evaluate(&parse(input)?)?, Precision::default()))
}

pub(super) fn at(input: &str, decimals: u8) -> String {
    format_real(
        evaluate(&parse(input).unwrap()).unwrap(),
        Precision::new(decimals),
    )
}

pub(super) fn value(input: &str) -> f64 {
    evaluate(&parse(input).unwrap()).unwrap()
}
