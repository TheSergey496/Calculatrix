//! The editing contract: agreement with the strict parser on complete input, totality and
//! losslessness for every intermediate state, and editable holes in incomplete structures.

use super::support::assert_lossless;
use crate::{parse, parse_editing};
use calc_domain::{BinaryOp, Expr, Span};

#[test]
fn editing_parse_matches_strict_parse_on_complete_input() {
    for input in [
        "2+3*4",
        "(2+3)/4",
        "125/8",
        "1/2/3",
        "-2+3",
        "2*-3",
        "(6+7)/(9*8)",
        "6/(9/(1/2))",
        "1.25e-10",
        "10-3-2",
        "2^3^2",
        "-2^2",
        "sin(0)",
        "cos(pi/2)",
        "sum(k,1,n,k^2)",
        "prod(k,1,inf,1/k^2)",
        "diff(x,x^2)",
        "diff(x,2,x^3)",
        "pdiff(y,f)",
        "d(y)/d(x)",
        "2*pi",
    ] {
        assert_eq!(parse_editing(input), parse(input).unwrap(), "{input:?}");
    }
}

#[test]
fn editing_parse_is_total_and_lossless_for_every_intermediate_state() {
    for input in [
        "",
        "   ",
        "+",
        "5+",
        "+5",
        "5/",
        "/5",
        "5/6 ++++",
        "5 * /",
        "(5+6",
        "()",
        "5/(6+",
        "(5/6)/(+)",
        "2 3",
        "2(3)",
        "2..3",
        "abc",
        "2+3)",
        ")",
        "(",
        "(-)",
        "(/)",
        "5//6",
        "6/(9/(/))",
        "1++2++3",
        "5?3",
        "  12 + 34/  ",
        "(((",
        ")))",
        "1/0",
        "-(2+3",
        "3..14/2",
        "1e",
        "2e+3-4",
        // Calculus intermediate states.
        "sin(",
        "sin()",
        "sin(5",
        "sin(cos(",
        "sum(",
        "sum(k,1,,)",
        "sum(k,1,n,)",
        "prod(k,0,inf,1/k)",
        "diff(x,)",
        "diff(x,2,)",
        "pdiff(y,",
        "d(",
        "d(x",
        "d(y)/d(x)",
        "2^",
        "2^3+",
        "pi",
        "2pi",
        "x+y",
        "1,2",
        "sin(,)",
        "sum(k,1,n,k^2",
    ] {
        assert_lossless(input);
    }
}

#[test]
fn editing_parse_keeps_the_fraction_in_a_malformed_tail() {
    fn walk(e: &Expr, found: &mut bool) {
        match e {
            Expr::Binary { op, lhs, rhs, .. } => {
                if *op == BinaryOp::Div {
                    *found = true;
                }
                walk(lhs, found);
                walk(rhs, found);
            }
            Expr::Neg { operand, .. } => walk(operand, found),
            Expr::Seq { items, .. } => {
                for item in items {
                    walk(item, found);
                }
            }
            Expr::Call { arg, .. } => walk(arg, found),
            Expr::BigOp {
                index,
                lower,
                upper,
                body,
                ..
            } => {
                walk(index, found);
                walk(lower, found);
                walk(upper, found);
                walk(body, found);
            }
            Expr::Derivative {
                variable,
                order,
                operand,
                ..
            } => {
                walk(variable, found);
                if let Some(order) = order {
                    walk(order, found);
                }
                walk(operand, found);
            }
            Expr::Differential { variable, .. } => walk(variable, found),
            _ => {}
        }
    }
    let expr = parse_editing("5/6 ++++");
    let mut found_div = false;
    walk(&expr, &mut found_div);
    assert!(found_div, "the 5/6 fraction must remain a division node");
}

#[test]
fn empty_group_keeps_its_parentheses_with_an_editable_slot() {
    let expr = parse_editing("()");
    let Expr::Seq { items, span } = expr else {
        panic!("() must be a Seq wrapping a hole, got {expr:?}");
    };
    assert_eq!(span, Span::new(0, 2));
    assert!(matches!(items.as_slice(), [Expr::Hole { .. }]));
}

#[test]
fn stray_close_paren_and_invalid_number_are_preserved_as_invalid() {
    assert!(matches!(parse_editing(")"), Expr::Invalid { .. }));
    assert!(matches!(parse_editing("2..3"), Expr::Invalid { .. }));
    let expr = parse_editing("2+3)");
    let Expr::Binary { op, rhs, .. } = &expr else {
        panic!("2+3) must keep the addition at the root, got {expr:?}");
    };
    assert_eq!(*op, BinaryOp::Add);
    let Expr::Seq { items, .. } = rhs.as_ref() else {
        panic!("the right operand must juxtapose 3 and the stray ), got {rhs:?}");
    };
    let [number, invalid] = items.as_slice() else {
        panic!("expected [3, Invalid())], got {items:?}");
    };
    assert!(matches!(number, Expr::Number { .. }));
    let Expr::Invalid { span } = invalid else {
        panic!("the stray ) must be preserved as Invalid, got {invalid:?}");
    };
    assert_eq!(*span, Span::new(3, 4));
}

#[test]
fn juxtaposed_operands_become_a_seq() {
    assert!(matches!(parse_editing("2 3"), Expr::Seq { .. }));
    assert!(matches!(parse_editing("2(3)"), Expr::Seq { .. }));
}

#[test]
fn missing_denominator_is_a_hole() {
    let Expr::Binary { op, rhs, .. } = parse_editing("12+34/") else {
        panic!("expected addition at the root");
    };
    assert_eq!(op, BinaryOp::Add);
    let Expr::Binary { op, rhs, .. } = *rhs else {
        panic!("expected a division as the right operand");
    };
    assert_eq!(op, BinaryOp::Div);
    assert!(matches!(*rhs, Expr::Hole { .. }));
}

#[test]
fn incomplete_templates_keep_their_slots_editable() {
    // sin() has an empty argument hole.
    let Expr::Call { arg, .. } = parse_editing("sin()") else {
        panic!("expected a call");
    };
    assert!(matches!(*arg, Expr::Hole { .. }));
    // sum(k,1,,) keeps index and lower, with empty upper and body holes.
    let Expr::BigOp {
        index,
        lower,
        upper,
        body,
        ..
    } = parse_editing("sum(k,1,,)")
    else {
        panic!("expected a summation");
    };
    assert!(matches!(*index, Expr::Variable { name: 'k', .. }));
    assert!(matches!(*lower, Expr::Number { .. }));
    assert!(matches!(*upper, Expr::Hole { .. }));
    assert!(matches!(*body, Expr::Hole { .. }));
}

#[test]
fn deep_nesting_stays_total_in_editing_mode() {
    let deep = format!("{}5{}", "(".repeat(200), ")".repeat(200));
    assert_lossless(&deep);
    let flat_junk = "1 ".repeat(500);
    assert_lossless(flat_junk.trim_end());
}
