//! Buffer-level input behaviors: the contextual `e` key (exponent marker vs. Euler constant)
//! and whole-expression sign toggling, including scientific notation.

use super::support::buffer;
use crate::{InputBuffer, Precision, evaluate};

#[test]
fn scientific_e_key_continues_a_numeric_literal() {
    let mut buffer = InputBuffer::new();
    buffer.insert("0.879");
    buffer.insert_e();
    assert_eq!(buffer.text(), "0.879e");
    buffer.insert("-");
    buffer.insert("31");
    assert_eq!(buffer.text(), "0.879e-31");
    assert!(!evaluate(buffer.text(), Precision::default()).is_error());
}

#[test]
fn scientific_e_elsewhere_inserts_euler() {
    let mut after_call = buffer("sin(5)");
    after_call.insert_e();
    assert_eq!(after_call.text(), "sin(5)*e");
    let mut after_operator = buffer("2*");
    after_operator.insert_e();
    assert_eq!(after_operator.text(), "2*e");
}

#[test]
fn toggle_sign_handles_scientific_notation() {
    let mut buffer = buffer("0.879e-31");
    buffer.toggle_sign();
    assert_eq!(buffer.text(), "-0.879e-31");
    buffer.toggle_sign();
    assert_eq!(buffer.text(), "0.879e-31");
}
