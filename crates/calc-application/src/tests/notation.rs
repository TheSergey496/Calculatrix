//! Lowering to the notation tree: structural shapes, atomic leaves, editable slots and caret
//! rendering.

use super::support::flat;
use crate::{Notation, StructKind, TokenClass, editable_notation, insertion_positions, notation};

#[test]
fn division_lowers_to_a_fraction() {
    assert!(matches!(notation("125/8"), Notation::Fraction { .. }));
}

#[test]
fn empty_denominator_is_an_editable_slot() {
    assert!(matches!(notation("5/"), Notation::Fraction { .. }));
    assert!(insertion_positions("5/").iter().any(|p| p.offset == 2));
}

#[test]
fn functions_lower_to_structured_call() {
    let Notation::Structured { kind, slots, .. } = notation("sin(5)") else {
        panic!("expected a structured call");
    };
    assert!(matches!(kind, StructKind::Call(_)));
    assert_eq!(slots.len(), 1);
}

#[test]
fn constants_are_atomic_leaves() {
    assert!(matches!(
        notation("pi"),
        Notation::Text {
            atomic: true,
            class: TokenClass::Constant,
            ..
        }
    ));
    let positions = insertion_positions("pi");
    assert_eq!(positions.len(), 2);
    assert_eq!(positions[0].offset, 0);
    assert_eq!(positions[1].offset, 2);
}

#[test]
fn power_lowers_to_structured_power() {
    assert!(matches!(
        notation("2^3"),
        Notation::Structured {
            kind: StructKind::Power,
            ..
        }
    ));
}

#[test]
fn summation_has_four_editable_slots() {
    let Notation::Structured { kind, slots, .. } = notation("sum(k,1,n,k^2)") else {
        panic!("expected a summation");
    };
    assert_eq!(kind, StructKind::Sum);
    assert_eq!(slots.len(), 4);
}

#[test]
fn caret_rendered_inside_argument() {
    assert!(flat(&editable_notation("sin(5)", 4)).contains('|'));
}

#[test]
fn scientific_number_displays_as_number_not_invalid() {
    fn all_numbers(node: &Notation) -> bool {
        match node {
            Notation::Text { class, .. } => *class == TokenClass::Number,
            Notation::Row(parts) => parts.iter().all(all_numbers),
            _ => false,
        }
    }
    assert!(all_numbers(&notation("0.879e-31")));
}
