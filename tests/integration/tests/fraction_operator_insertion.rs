//! Operator insertion inside fraction components must stay inside the active numerator or
//! denominator, recursively, for every binary operator. These tests assert the structured
//! expression (the `Notation` tree), the serialized source, evaluation round trips and cursor
//! navigation — not merely a displayed string.
//!
//! NOTE: authored for local execution; not run in the assistant environment.

use calc_application::{
    InputBuffer, Notation, Outcome, Precision, evaluate, fraction_after, fraction_before,
    insertion_positions, notation,
};

/// Flatten a notation tree to a structural string: fractions become `(num)/(den)`, structured
/// slots concatenate, so the placement of an operator inside a subtree is visible.
fn flatten(node: &Notation, out: &mut String) {
    match node {
        Notation::Text { text, .. } => out.push_str(text),
        Notation::Row(parts) => {
            for part in parts {
                flatten(part, out);
            }
        }
        Notation::Fraction {
            numerator,
            denominator,
            ..
        } => {
            out.push('(');
            flatten(numerator, out);
            out.push_str(")/(");
            flatten(denominator, out);
            out.push(')');
        }
        Notation::Structured { slots, .. } => {
            for slot in slots {
                flatten(slot, out);
            }
        }
        Notation::Caret => out.push('|'),
    }
}

fn flat(node: &Notation) -> String {
    let mut out = String::new();
    flatten(node, &mut out);
    out
}

/// Assert the top-level node is a fraction and return its flattened numerator/denominator.
fn fraction_parts(text: &str) -> (String, String) {
    let node = notation(text);
    let Notation::Fraction {
        numerator,
        denominator,
        ..
    } = node
    else {
        panic!("expected a top-level fraction for {text:?}");
    };
    (flat(&numerator), flat(&denominator))
}

fn insert_at(text: &str, offset: usize, payload: &str) -> InputBuffer {
    let mut buffer = InputBuffer::new();
    buffer.replace(text);
    buffer.set_cursor(offset);
    buffer.insert(payload);
    buffer
}

fn value(text: &str) -> String {
    match evaluate(text, Precision::default()) {
        Outcome::Value(v) => v,
        other @ Outcome::Error(_) => panic!("expected a value for {text:?}, got {other:?}"),
    }
}

/// Unique, monotonic positions; both ends reachable; no cycle (mirrors the existing corpus rule).
fn assert_traversable(text: &str) {
    let positions = insertion_positions(text);
    let unique: std::collections::HashSet<_> = positions.iter().collect();
    assert_eq!(unique.len(), positions.len(), "{text}: duplicate positions");
    for w in positions.windows(2) {
        assert!(w[0].offset <= w[1].offset, "{text}: offsets not monotonic");
    }
    let mut b = InputBuffer::new();
    b.replace(text);
    b.home();
    for _ in 0..positions.len() + 4 {
        b.move_right();
    }
    assert!(b.at_end(), "{text}: right end not reached");
    for _ in 0..positions.len() + 4 {
        b.move_left();
    }
    assert!(b.at_start(), "{text}: left end not reached");
}

// ---- 1 & 2. Every binary operator, middle of numerator / denominator --------

#[test]
fn every_operator_stays_in_the_numerator_middle() {
    // "1234/4567", caret after '2' (offset 2).
    let cases = [
        ("+", "(12+34)/4567"),
        ("-", "(12-34)/4567"),
        ("*", "(12*34)/4567"),
        ("/", "(12/34)/4567"),
        ("^", "(12^34)/4567"),
    ];
    for (op, expected) in cases {
        let b = insert_at("1234/4567", 2, op);
        assert_eq!(b.text(), expected, "operator {op}");
        let (num, den) = fraction_parts(b.text());
        assert_eq!(den, "4567", "denominator must be untouched for {op}");
        assert!(
            num.contains(op) || op == "^",
            "operator must be in the numerator for {op}"
        );
        assert!(
            b.caret().edge.is_none(),
            "caret must stay interior for {op}"
        );
        assert_traversable(b.text());
    }
    assert_eq!(value("(12+34)/4567"), "0.01");
    assert_eq!(value("(12*34)/4567"), "0.09");
}

#[test]
fn every_operator_stays_in_the_denominator_middle() {
    // "1234/4567", caret after '5' (offset 7).
    let cases = [
        ("+", "1234/(45+67)"),
        ("-", "1234/(45-67)"),
        ("*", "1234/(45*67)"),
        ("/", "1234/(45/67)"),
        ("^", "1234/(45^67)"),
    ];
    for (op, expected) in cases {
        let b = insert_at("1234/4567", 7, op);
        assert_eq!(b.text(), expected, "operator {op}");
        let (num, den) = fraction_parts(b.text());
        assert_eq!(num, "1234", "numerator must be untouched for {op}");
        assert!(
            den.contains(op) || op == "^",
            "operator must be in the denominator for {op}"
        );
        assert!(
            b.caret().edge.is_none(),
            "caret must stay interior for {op}"
        );
        assert_traversable(b.text());
    }
    assert_eq!(value("1234/(45+67)"), "11.02");
    assert_eq!(value("1234/(45*67)"), "0.41");
    assert_eq!(value("1234/(45-67)"), "-56.09");
    assert_eq!(value("1234/(45/67)"), "1837.29");
}

// ---- 3. Beginning, middle and end of each component -------------------------

#[test]
fn operator_at_numerator_beginning_middle_end_stays_inside() {
    let begin = insert_at("1234/4567", 0, "+");
    assert_eq!(begin.text(), "(+1234)/4567");
    let middle = insert_at("1234/4567", 2, "+");
    assert_eq!(middle.text(), "(12+34)/4567");
    let end = insert_at("1234/4567", 4, "+");
    assert_eq!(end.text(), "(1234+)/4567");
    for b in [&begin, &middle, &end] {
        let (_, den) = fraction_parts(b.text());
        assert_eq!(den, "4567");
        assert!(b.caret().edge.is_none());
    }
}

#[test]
fn operator_at_denominator_beginning_middle_end_stays_inside() {
    let begin = insert_at("1234/4567", 5, "+");
    assert_eq!(begin.text(), "1234/(+4567)");
    let middle = insert_at("1234/4567", 7, "+");
    assert_eq!(middle.text(), "1234/(45+67)");
    let end = insert_at("1234/4567", 9, "+");
    assert_eq!(end.text(), "1234/(4567+)");
    for b in [&begin, &middle, &end] {
        let (num, _) = fraction_parts(b.text());
        assert_eq!(num, "1234");
        assert!(b.caret().edge.is_none());
    }
}

#[test]
fn operator_into_empty_component_stays_inside() {
    let mut b = InputBuffer::new();
    b.replace("5/");
    b.set_cursor(2); // the empty denominator hole
    b.insert("+");
    assert_eq!(b.text(), "5/(+)");
    let (num, den) = fraction_parts(b.text());
    assert_eq!(num, "5");
    assert!(den.contains('+'));
}

// ---- 4. A fraction whose component already contains an operation ------------

#[test]
fn editing_a_component_that_already_has_an_operation() {
    // Extend the existing numerator operation at its end.
    let mut b = insert_at("(1+2)/3", 4, "+");
    assert_eq!(b.text(), "(1+2+)/3");
    b.insert("4");
    assert_eq!(b.text(), "(1+2+4)/3");
    assert_eq!(value(b.text()), "2.33");
    let (num, den) = fraction_parts("(1+2+4)/3");
    assert_eq!(num, "1+2+4");
    assert_eq!(den, "3");

    // Insert in the middle of an existing numerator operation: still confined.
    let mid = insert_at("(12+34)/56", 3, "*");
    assert_eq!(mid.text(), "(12*+34)/56");
    let (num, den) = fraction_parts(mid.text());
    assert_eq!(den, "56");
    assert!(num.contains('*'));
}

#[test]
fn already_grouped_component_is_not_double_wrapped() {
    // "(12)/34": the numerator is already parenthesized; insert in place, no new parens.
    let b = insert_at("(12)/34", 2, "+");
    assert_eq!(b.text(), "(1+2)/34");
    assert_eq!(b.cursor(), 3);
    let (num, den) = fraction_parts(b.text());
    assert_eq!(num, "1+2");
    assert_eq!(den, "34");
}

// ---- 5. Nested fractions -----------------------------------------------------

#[test]
fn nested_fraction_in_numerator_edits_only_the_inner_component() {
    let mut b = insert_at("(1/2)/3", 2, "+");
    assert_eq!(b.text(), "((1+)/2)/3");
    b.insert("5");
    assert_eq!(b.text(), "((1+5)/2)/3");
    assert_eq!(value(b.text()), "1");
    let (_, den) = fraction_parts(b.text());
    assert_eq!(den, "3", "outer denominator must be untouched");
    assert_traversable(b.text());
}

#[test]
fn nested_fraction_in_denominator_edits_only_the_inner_component() {
    let mut b = insert_at("1/(2/3)", 4, "+");
    assert_eq!(b.text(), "1/((2+)/3)");
    b.insert("5");
    assert_eq!(b.text(), "1/((2+5)/3)");
    let (num, _) = fraction_parts(b.text());
    assert_eq!(num, "1", "outer numerator must be untouched");
    assert_traversable(b.text());
}

// ---- 6. Fractions inside exponents and function arguments -------------------

#[test]
fn fraction_inside_exponent_edits_only_the_inner_component() {
    let mut b = insert_at("2^(1/2)", 4, "+");
    assert_eq!(b.text(), "2^((1+)/2)");
    b.insert("5");
    assert_eq!(b.text(), "2^((1+5)/2)");
    assert_eq!(value(b.text()), "8");
    assert_traversable(b.text());
}

#[test]
fn fraction_inside_function_argument_edits_only_the_inner_component() {
    let mut b = insert_at("sin(1/2)", 5, "+");
    assert_eq!(b.text(), "sin((1+)/2)");
    b.insert("5");
    assert_eq!(b.text(), "sin((1+5)/2)");
    assert_eq!(value(b.text()), "0.14");
    assert_traversable(b.text());
}

// ---- 7. Fractions inside summation / product bodies -------------------------

#[test]
fn fraction_inside_summation_body_edits_only_the_inner_component() {
    let mut b = insert_at("sum(k,1,3,1/2)", 11, "+");
    assert_eq!(b.text(), "sum(k,1,3,(1+)/2)");
    b.insert("5");
    assert_eq!(b.text(), "sum(k,1,3,(1+5)/2)");
    assert_eq!(value(b.text()), "9");
    assert_traversable(b.text());
}

#[test]
fn fraction_inside_product_body_edits_only_the_inner_component() {
    let mut b = insert_at("prod(k,1,3,1/2)", 11, "+");
    assert_eq!(b.text(), "prod(k,1,3,(1+)/2)");
    b.insert("5");
    assert_eq!(b.text(), "prod(k,1,3,(1+5)/2)");
    assert_eq!(value(b.text()), "27");
    assert_traversable(b.text());
}

// ---- 8. Outside a fraction: normal behavior is unchanged --------------------

#[test]
fn operator_after_the_fraction_stays_outside() {
    let text = "1/2";
    let after = fraction_after(text, 3).expect("after-edge");
    let mut b = InputBuffer::new();
    b.replace(text);
    b.set_caret(after);
    b.insert("+");
    assert_eq!(b.text(), "1/2+");
    assert!(!matches!(notation(b.text()), Notation::Fraction { .. }));
}

#[test]
fn operator_before_the_fraction_stays_outside() {
    let text = "1/2";
    let before = fraction_before(text, 0).expect("before-edge");
    let mut b = InputBuffer::new();
    b.replace(text);
    b.set_caret(before);
    b.insert("+");
    assert_eq!(b.text(), "+1/2");
    assert!(!matches!(notation(b.text()), Notation::Fraction { .. }));
}

#[test]
fn preceded_fraction_after_edge_insert_stays_outside() {
    let text = "1 + 1/2";
    let after = fraction_after(text, 7).expect("after-edge");
    let mut b = InputBuffer::new();
    b.replace(text);
    b.set_caret(after);
    b.insert("+");
    assert_eq!(b.text(), "1 + 1/2+");
}

// ---- 9 & 10. Cursor location after insertion and left/right navigation ------

#[test]
fn caret_lands_after_the_operator_inside_the_numerator_and_navigates() {
    let mut b = insert_at("1234/4567", 2, "+");
    assert_eq!(b.text(), "(12+34)/4567");
    assert_eq!(b.cursor(), 4); // right after the inserted '+'
    assert!(b.caret().edge.is_none());
    let here = b.caret();
    b.move_left();
    assert_eq!(b.cursor(), 3);
    b.move_right();
    assert_eq!(
        b.caret(),
        here,
        "left then right must return to the same caret"
    );
    assert_traversable(b.text());
}

#[test]
fn caret_lands_after_the_operator_inside_the_denominator_and_navigates() {
    let mut b = insert_at("1234/4567", 7, "+");
    assert_eq!(b.text(), "1234/(45+67)");
    assert_eq!(b.cursor(), 9);
    assert!(b.caret().edge.is_none());
    let here = b.caret();
    b.move_left();
    assert_eq!(b.cursor(), 8);
    b.move_right();
    assert_eq!(b.caret(), here);
    assert_traversable(b.text());
}

#[test]
fn repeated_interior_edits_do_not_accumulate_parens_or_break_navigation() {
    let mut b = insert_at("1234/4567", 2, "+");
    assert_eq!(b.text(), "(12+34)/4567");
    // Edit again inside the now-grouped numerator: no extra wrapping.
    b.set_cursor(4);
    b.insert("*");
    assert_eq!(b.text(), "(12+*34)/4567");
    let (num, den) = fraction_parts(b.text());
    assert_eq!(den, "4567");
    assert!(num.contains('*'));
    assert_traversable(b.text());
}
