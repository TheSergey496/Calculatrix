//! Shared fixtures and the full-traversal invariant checker.
//!
//! There is deliberately a single traversal helper: `assert_full_traversal` is strictly
//! stronger than a reachability/uniqueness walk — it additionally pins exact visit order,
//! exact step count, clamping at both ends, exact backward reversibility and one-caret
//! rendering at every stop — so every regression corpus uses it.

use crate::{InputBuffer, Notation, editable_notation_at, insertion_positions};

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

pub(super) fn flat(node: &Notation) -> String {
    let mut out = String::new();
    flatten(node, &mut out);
    out
}

pub(super) fn buffer(text: &str) -> InputBuffer {
    let mut buffer = InputBuffer::new();
    buffer.replace(text);
    buffer
}

/// Walk the entire sequence forwards then backwards. Asserts: unique identities,
/// non-decreasing offsets, every position visited exactly once forwards, the final position
/// reached, clamping at both ends, and that each backward step is the exact reverse of the
/// corresponding forward step. Also asserts every canonical stop renders exactly one caret.
pub(super) fn assert_full_traversal(text: &str) {
    let positions = insertion_positions(text);
    assert!(!positions.is_empty(), "{text}: no positions");
    let unique: std::collections::HashSet<_> = positions.iter().collect();
    assert_eq!(
        unique.len(),
        positions.len(),
        "{text}: duplicate logical positions"
    );
    for w in positions.windows(2) {
        assert!(
            w[0].offset <= w[1].offset,
            "{text}: offsets not in document order"
        );
    }
    let mut b = buffer(text);
    b.home();
    let mut forward = vec![b.caret()];
    for _ in 1..positions.len() {
        b.move_right();
        forward.push(b.caret());
    }
    assert_eq!(
        forward, positions,
        "{text}: forward walk must visit every stop once, in order"
    );
    assert!(b.at_end(), "{text}: final position not reached");
    b.move_right();
    assert_eq!(
        b.caret(),
        *positions.last().unwrap(),
        "{text}: right must clamp at the end"
    );
    let mut backward = vec![b.caret()];
    for _ in 1..positions.len() {
        b.move_left();
        backward.push(b.caret());
    }
    let mut reversed = forward.clone();
    reversed.reverse();
    assert_eq!(
        backward, reversed,
        "{text}: backward steps must reverse forward steps exactly"
    );
    assert!(b.at_start(), "{text}: first position not reached");
    b.move_left();
    assert_eq!(
        b.caret(),
        positions[0],
        "{text}: left must clamp at the start"
    );
    for p in &positions {
        let rendered = flat(&editable_notation_at(text, p));
        assert_eq!(
            rendered.matches('|').count(),
            1,
            "{text}: caret not rendered once at {p:?}"
        );
    }
}
