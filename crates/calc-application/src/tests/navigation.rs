//! The canonical insertion sequence: full-traversal regression corpora and the boundary
//! ownership rules at fraction ends.
//!
//! These are regression suites for previously fixed cursor bugs: nested fractions/powers must
//! be traversable in both directions without cycles; a fraction-end boundary must be owned
//! exactly once (no parent-level plain duplicate that renders back inside the denominator);
//! and the preceded-fraction trap `1 + 1/2 + 1` must expose exactly two distinct stops at the
//! fraction end — denominator end (plain) and after-edge — with navigation advancing into the
//! tail. The corpora intentionally overlap in places; each names a distinct failure class.

use super::support::{assert_full_traversal, buffer};
use crate::{Cursor, EdgeSide, Span, insertion_positions};

#[test]
fn navigation_enters_and_exits_call() {
    let mut buffer = buffer("sin(5)");
    buffer.home();
    assert_eq!(buffer.cursor(), 0);
    buffer.move_right();
    assert_eq!(buffer.cursor(), 4);
    buffer.move_right();
    assert_eq!(buffer.cursor(), 5);
    buffer.move_right();
    assert_eq!(buffer.cursor(), 6);
    buffer.move_left();
    assert_eq!(buffer.cursor(), 5);
}

#[test]
fn nested_powers_and_fractions_are_fully_traversable() {
    for text in [
        "2^(1/2)",
        "2^(1/(3+4))",
        "2^((1/2)+3)",
        "(1/2)^3",
        "2^((1/2)^(3/4))",
        "2^(5)",
        "2^5",
        "sin(5)",
        "(1/2)+3",
        "123/456",
        "sum(k,1,10,k)",
        "2^(3+4)",
        "sin(1/2)",
        "2^(sin(1/2))",
    ] {
        assert_full_traversal(text);
    }
}

#[test]
fn cursor_can_exit_an_exponent() {
    let mut b = buffer("2^5");
    b.end();
    // The last position is the outside after-edge of the power, distinct from exponent end.
    let last = b.caret();
    assert!(last.edge.is_some());
    assert_eq!(last.edge.as_ref().unwrap().side, EdgeSide::After);
    // Typing an operator there stays outside the power.
    b.insert("+");
    assert_eq!(b.text(), "2^5+");
}

/// Regression: walking right through a fraction inside an exponent never cycles and finishes
/// at the power's after-edge (offset 7). The full-traversal helper covers the walk invariants;
/// the explicit end-offset pin is kept here.
#[test]
fn fraction_in_exponent_has_no_cycle() {
    assert_full_traversal("2^(1/2)");
    let mut b = buffer("2^(1/2)");
    b.end();
    assert_eq!(b.cursor(), 7);
    assert!(b.at_end());
}

/// Regression corpus for fraction-end boundary ownership: every position is reachable in both
/// directions with no cycles, including fractions in parents, exponents, calls and
/// summation/product bodies. Covers the no-revisit invariant for `((1)/(2)) + 1` (every stop
/// is visited exactly once, in order, in `len - 1` steps).
#[test]
fn fraction_end_regression_corpus_is_fully_traversable() {
    for text in [
        "((1)/(2)) + 1",
        "2^(1/2) + 1",
        "2^(1/(3+4)) + 1",
        "(1/2) + (3/4)",
        "sin(1/2) + 1",
        "sum(k,1,10,1/2)",
        "prod(k,1,4,1/2) + 1",
        "((1)/(2))^(3/4) + 1",
        "sin(1/(2+3)) + 1",
    ] {
        assert_full_traversal(text);
    }
}

/// At the fraction's end boundary there is exactly one stop (the after-edge); the following
/// parent text does not contribute a duplicate plain stop that would render back inside the
/// denominator. Right navigation then advances into the `+ 1` tail.
#[test]
fn fraction_end_boundary_is_owned_once_and_advances_into_parent() {
    let text = "((1)/(2)) + 1";
    let positions = insertion_positions(text);
    let at_end: Vec<_> = positions.iter().filter(|p| p.offset == 9).collect();
    assert_eq!(
        at_end.len(),
        1,
        "fraction end boundary must be a single stop"
    );
    assert!(
        at_end[0].edge.is_some(),
        "the stop must be the fraction after-edge"
    );
    assert_eq!(at_end[0].edge.as_ref().unwrap().side, EdgeSide::After);

    let mut b = buffer(text);
    b.home();
    let mut offsets = vec![b.cursor()];
    for _ in 0..positions.len() + 2 {
        b.move_right();
        offsets.push(b.cursor());
    }
    for w in offsets.windows(2) {
        assert!(w[0] <= w[1], "right navigation must be monotonic");
    }
    assert!(offsets.contains(&12), "must reach the trailing operand");
    assert_eq!(*offsets.last().unwrap(), text.len());
    assert!(b.at_end());

    // Left navigation is the exact reverse traversal back to the start.
    for _ in 0..positions.len() + 2 {
        b.move_left();
    }
    assert!(b.at_start());
    assert_eq!(b.cursor(), positions[0].offset);
}

/// A fraction inside an exponent: leaving the inner fraction, then the power, advances to
/// the parent tail without revisiting the denominator-end visual position.
#[test]
fn fraction_in_exponent_advances_to_parent_tail() {
    let text = "2^(1/2) + 1";
    let positions = insertion_positions(text);
    // Offset 7 is shared by the inner fraction after-edge and the power after-edge (two
    // distinct logical edges), but there is no plain interior duplicate at that offset.
    let plain_at_seven = positions
        .iter()
        .filter(|p| p.offset == 7 && p.edge.is_none())
        .count();
    assert_eq!(plain_at_seven, 0);
    let mut b = buffer(text);
    b.home();
    let mut offsets = vec![b.cursor()];
    for _ in 0..positions.len() + 2 {
        b.move_right();
        offsets.push(b.cursor());
    }
    for w in offsets.windows(2) {
        assert!(w[0] <= w[1]);
    }
    assert_eq!(*offsets.last().unwrap(), text.len());
}

/// Empty structural slots remain reachable insertion positions: the empty summation/product
/// body exposes an interior stop at its hole offset.
#[test]
fn empty_big_op_body_has_an_interior_insertion_stop() {
    for text in ["sum(k,1,,)", "prod(k,1,,)"] {
        let positions = insertion_positions(text);
        let body_offset = text.len() - 1; // the hole just before the closing ')'
        assert!(
            positions
                .iter()
                .any(|p| p.edge.is_none() && p.offset == body_offset),
            "{text}: empty body must expose an interior stop"
        );
    }
}

/// The essential nested-fraction regression corpus, including the exact previously failing
/// case `1 + 1/2 + 1` (a fraction preceded by an operand and operator).
#[test]
fn essential_nested_fraction_corpus_fully_traverses() {
    for text in [
        "1/2 + 1",
        "1 + 1/2 + 1",
        "1 + (1/2) + 1",
        "3 * (1/2) + 4",
        "(1/2) * (3/4) + 1",
        "2^(1/2) + 1",
        "2^(1/(3+4)) + 1",
        "sin(1/2) + 1",
        "sum(k,1,3,1/2) + 1",
        "1 + (1/(2+3))/(4/5) + 1",
        "((1)/(2)) + 1",
        "1 + 1/2",
        "1 + (1/2 + 3)",
        "1 + 2^3 + 4",
        "1 + sin(1/2) + 4",
        "2^3 * 4 * 5",
        "1 + 2^(3/4) * 5 + 6",
    ] {
        assert_full_traversal(text);
    }
}

/// The preceded-fraction trap: in `1 + 1/2 + 1` the fraction end boundary must be exactly two
/// distinct stops — the denominator end (plain) and the fraction after-edge — with no third,
/// parent-level plain duplicate, and right navigation must advance into the tail.
#[test]
fn preceded_fraction_end_is_not_a_cycle() {
    let text = "1 + 1/2 + 1";
    let positions = insertion_positions(text);
    let at_seven: Vec<_> = positions.iter().filter(|p| p.offset == 7).collect();
    assert_eq!(
        at_seven.len(),
        2,
        "exactly denominator-end and after-edge at the fraction end"
    );
    assert_eq!(
        at_seven.iter().filter(|p| p.edge.is_none()).count(),
        1,
        "denominator end"
    );
    assert_eq!(
        at_seven.iter().filter(|p| p.edge.is_some()).count(),
        1,
        "after-edge"
    );
    let after = positions
        .iter()
        .find(|p| p.offset == 7 && p.edge.is_some())
        .unwrap();
    assert_eq!(after.edge.as_ref().unwrap().side, EdgeSide::After);
    assert_eq!(after.edge.as_ref().unwrap().span, Span::new(4, 7));
    let den_end = positions
        .iter()
        .position(|p| p.offset == 7 && p.edge.is_none())
        .unwrap();
    let after_idx = positions
        .iter()
        .position(|p| p.offset == 7 && p.edge.is_some())
        .unwrap();
    assert_eq!(
        after_idx,
        den_end + 1,
        "after-edge must immediately follow denominator end"
    );
    assert_eq!(
        positions[after_idx + 1].offset,
        8,
        "next stop must advance past the fraction"
    );
    // Boundary stops around both operators exist and are plain interior positions.
    for off in [2, 3, 8, 9] {
        assert!(
            positions
                .iter()
                .any(|p| p.offset == off && p.edge.is_none()),
            "missing operator boundary stop at {off}"
        );
    }
    let mut b = buffer(text);
    b.home();
    let mut seen: std::collections::HashSet<Cursor> = std::collections::HashSet::new();
    assert!(seen.insert(b.caret()));
    for _ in 1..positions.len() {
        b.move_right();
        assert!(
            seen.insert(b.caret()),
            "{text}: revisited a logical position (cycle)"
        );
    }
    assert_eq!(b.caret(), *positions.last().unwrap());
}

/// Deterministic generated corpus (no external dependency): nested fractions, powers, calls
/// and summations with surrounding operators at increasing depth. Every generated expression
/// must satisfy the full traversal invariants.
#[test]
fn generated_nested_expressions_fully_traverse() {
    fn lcg(state: &mut u64) -> u64 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *state >> 33
    }
    fn gener(state: &mut u64, depth: u32) -> String {
        let modulus = if depth == 0 { 3 } else { 8 };
        let pick = lcg(state) % modulus;
        match pick {
            0 => format!("{}", 1 + lcg(state) % 9),
            1 => format!("{}.{}", 1 + lcg(state) % 9, lcg(state) % 9),
            2 => "x".to_string(),
            3 => format!(
                "({})/({})",
                gener(state, depth - 1),
                gener(state, depth - 1)
            ),
            4 => format!(
                "({})^({})",
                gener(state, depth - 1),
                gener(state, depth - 1)
            ),
            5 => format!("sin({})", gener(state, depth - 1)),
            6 => format!("sum(k,1,3,{})", gener(state, depth - 1)),
            _ => {
                let op = match lcg(state) % 3 {
                    0 => "+",
                    1 => "-",
                    _ => "*",
                };
                format!(
                    "{} {op} {}",
                    gener(state, depth - 1),
                    gener(state, depth - 1)
                )
            }
        }
    }
    let mut state = 0x5EED_1234_ABCD_0001u64;
    for case in 0..200u32 {
        let depth = 1 + case % 3;
        let inner = gener(&mut state, depth);
        let text = match case % 4 {
            0 => format!("1 + {inner} + 1"),
            1 => format!("{inner} + 1"),
            2 => format!("3 * ({inner}) + 4"),
            _ => inner,
        };
        assert_full_traversal(&text);
    }
}
