//! Template and operator insertion: caret landing in the first empty slot, auto-multiplication,
//! region protection (operators stay in the active subtree), exponent growth, and the distinct
//! meanings of the denominator-end stop versus the fraction after-edge.

use super::support::buffer;
use crate::{
    EdgeSide, InputBuffer, Notation, Outcome, Precision, Span, StructKind, evaluate,
    insertion_positions, notation,
};

#[test]
fn inserting_template_lands_in_first_empty_slot() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sin()");
    assert_eq!(buffer.text(), "sin()");
    assert_eq!(buffer.cursor(), 4);
}

#[test]
fn inserting_sum_lands_in_empty_upper_limit() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sum(k,1,,)");
    assert_eq!(buffer.text(), "sum(k,1,,)");
    assert_eq!(buffer.cursor(), 8);
}

#[test]
fn template_after_operand_auto_multiplies() {
    let mut buffer = buffer("2");
    buffer.insert_template("pi");
    assert_eq!(buffer.text(), "2*pi");
}

#[test]
fn nested_function_argument_is_editable() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sin()");
    buffer.insert_template("cos()");
    assert_eq!(buffer.text(), "sin(cos())");
    assert_eq!(buffer.cursor(), 8);
}

#[test]
fn fraction_inside_function_argument_is_protected() {
    let mut buffer = buffer("sin(1/2)");
    buffer.set_cursor(7);
    buffer.insert("+");
    assert_eq!(buffer.text(), "sin(1/(2+))");
}

#[test]
fn call_argument_operator_does_not_add_redundant_parens() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sin()");
    buffer.insert("5");
    buffer.insert("+");
    buffer.insert("6");
    assert_eq!(buffer.text(), "sin(5+6)");
}

#[test]
fn power_template_after_number_does_not_auto_multiply() {
    let mut buffer = buffer("2");
    buffer.insert_template("^2");
    assert_eq!(buffer.text(), "2^2");
    assert_eq!(
        evaluate(buffer.text(), Precision::default()),
        Outcome::Value("4".to_string())
    );
}

#[test]
fn power_template_after_fraction_stays_in_the_denominator() {
    let mut buffer = buffer("1/2");
    buffer.set_cursor(3);
    buffer.insert_template("^2");
    assert_eq!(buffer.text(), "1/(2^2)");
    assert_eq!(
        evaluate(buffer.text(), Precision::default()),
        Outcome::Value("0.25".to_string())
    );
}

#[test]
fn exponent_grows_into_a_fraction() {
    let mut buffer = InputBuffer::new();
    buffer.insert("2");
    buffer.insert("^");
    buffer.insert("5");
    buffer.insert("/");
    buffer.insert("8");
    assert_eq!(buffer.text(), "2^(5/8)");
    let Notation::Structured {
        kind: StructKind::Power,
        slots,
        ..
    } = notation(buffer.text())
    else {
        panic!("expected a power");
    };
    assert!(matches!(slots[1], Notation::Fraction { .. }));
    assert!(!evaluate(buffer.text(), Precision::default()).is_error());
}

#[test]
fn exponent_grows_with_operators_and_functions() {
    let mut buffer = buffer("2^3");
    buffer.set_cursor(3);
    buffer.insert("+");
    buffer.insert("4");
    assert_eq!(buffer.text(), "2^(3+4)");
    assert_eq!(
        evaluate(buffer.text(), Precision::default()),
        Outcome::Value("128".to_string())
    );

    let mut nested = InputBuffer::new();
    nested.insert("x");
    nested.insert("^");
    nested.insert_template("sin()");
    nested.insert("y");
    nested.insert("+");
    nested.insert("1");
    assert_eq!(nested.text(), "x^sin(y+1)");
}

#[test]
fn insertion_inside_exponent_lands_structurally() {
    let mut b = buffer("2^(5+3)");
    b.set_cursor(4); // after the '5' inside the exponent
    b.insert("9");
    assert_eq!(b.text(), "2^(59+3)");
}

#[test]
fn after_power_operand_insert_auto_multiplies() {
    let mut b = buffer("2^5");
    b.end();
    b.insert("6");
    assert_eq!(b.text(), "2^5*6");
    // (2^5) * 6 = 32 * 6 = 192.
    assert_eq!(
        evaluate(b.text(), Precision::default()),
        Outcome::Value("192".to_string())
    );
}

#[test]
fn after_power_caret_wraps_for_tighter_operator() {
    let mut b = buffer("2^5");
    b.end();
    b.insert("^");
    assert_eq!(b.text(), "(2^5)^");
}

#[test]
fn after_fraction_inside_exponent_stays_inside() {
    let mut b = buffer("2^(1/2)");
    // Place the caret on the after-edge of the inner fraction (inside the exponent).
    let positions = insertion_positions(b.text());
    let frac_after = positions
        .iter()
        .find(|p| {
            p.edge
                .as_ref()
                .is_some_and(|e| e.side == EdgeSide::After && e.span == Span::new(2, 7))
        })
        .unwrap()
        .clone();
    b.set_caret(frac_after);
    b.insert("+");
    assert_eq!(b.text(), "2^((1/2)+)");
}

/// Inserting at the denominator end extends the denominator; inserting at the after-edge edits
/// the surrounding expression. Same offset, different meaning.
#[test]
fn denominator_end_and_after_edge_insert_differently() {
    let text = "1 + 1/2";
    let positions = insertion_positions(text);
    let den_end = positions
        .iter()
        .find(|p| p.offset == 7 && p.edge.is_none())
        .unwrap()
        .clone();
    let after = positions
        .iter()
        .find(|p| p.offset == 7 && p.edge.is_some())
        .unwrap()
        .clone();
    let mut inside = buffer(text);
    inside.set_caret(den_end);
    inside.insert("3");
    assert_eq!(inside.text(), "1 + 1/23");
    let mut outside = buffer(text);
    outside.set_caret(after);
    outside.insert("+");
    assert_eq!(outside.text(), "1 + 1/2+");
}
