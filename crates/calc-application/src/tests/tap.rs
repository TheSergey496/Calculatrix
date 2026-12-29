//! Touch hit-testing mapping: a symbol tap resolves to the first canonical insertion position
//! at or after the symbol's end, inside its own structural region.

use crate::{Span, cursor_after_symbol};

#[test]
fn tap_on_function_name_enters_argument() {
    let caret = cursor_after_symbol("sin(5)", Span::new(0, 3));
    assert_eq!(caret.offset, 4);
    assert!(caret.edge.is_none());
}

#[test]
fn tap_inside_exponent_places_caret_after_symbol() {
    // "2^(5+3)": the '5' is at 3..4.
    let caret = cursor_after_symbol("2^(5+3)", Span::new(3, 4));
    assert_eq!(caret.offset, 4);
    assert!(caret.edge.is_none());
}

#[test]
fn tap_on_base_stays_in_base() {
    let caret = cursor_after_symbol("2^(5+3)", Span::new(0, 1));
    assert_eq!(caret.offset, 1);
    assert!(caret.edge.is_none());
}

#[test]
fn tap_inside_function_argument() {
    // "sin(2+3)": '2' at 4..5.
    let caret = cursor_after_symbol("sin(2+3)", Span::new(4, 5));
    assert_eq!(caret.offset, 5);
}

#[test]
fn tap_inside_sum_body() {
    // "sum(k,1,3,k^2)": body 'k' at 10..11.
    let caret = cursor_after_symbol("sum(k,1,3,k^2)", Span::new(10, 11));
    assert_eq!(caret.offset, 11);
}

#[test]
fn tap_inside_nested_fraction_in_exponent() {
    // "2^(1/2)": denominator '2' at 5..6.
    let caret = cursor_after_symbol("2^(1/2)", Span::new(5, 6));
    assert_eq!(caret.offset, 6);
    assert!(caret.edge.is_none());
}
