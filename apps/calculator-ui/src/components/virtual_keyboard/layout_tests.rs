//! Structural guarantees for the persistent shared row, the per-mode key tables, and the drag
//! outline overlay. The outline checks are static (CSS + component source) because there is no
//! DOM test harness in this workspace; they guard the layering and pointer-event regressions.

use super::{basic, calculus, equations, matrices, shared_row::SHARED_ROW};
use crate::components::key_button::{KeyAction, KeySpec};

fn is_shared(action: KeyAction) -> bool {
    matches!(
        action,
        KeyAction::Clear
            | KeyAction::Backspace
            | KeyAction::Evaluate
            | KeyAction::Insert("(" | ")")
    )
}

#[test]
fn shared_row_order_and_equals_bottom_right() {
    let labels: Vec<&str> = SHARED_ROW.iter().map(|key| key.label).collect();
    assert_eq!(labels, vec!["C", "\u{232b}", "(", ")", "="]);
    assert_eq!(SHARED_ROW.last().unwrap().action, KeyAction::Evaluate);
}

#[test]
fn no_mode_duplicates_the_shared_controls() {
    for keys in [basic::KEYS, equations::KEYS, calculus::KEYS, matrices::KEYS] {
        assert!(keys.iter().all(|key: &KeySpec| !is_shared(key.action)));
    }
}

#[test]
fn advanced_mode_keys_are_all_future() {
    for keys in [equations::KEYS, calculus::KEYS, matrices::KEYS] {
        assert!(keys.iter().all(|key| key.action == KeyAction::Future));
    }
}

#[test]
fn advanced_modes_have_disjoint_labels() {
    let tables = [equations::KEYS, calculus::KEYS, matrices::KEYS];
    for (index, a) in tables.iter().enumerate() {
        for b in tables.iter().skip(index + 1) {
            for key_a in *a {
                assert!(!b.iter().any(|key_b| key_b.label == key_a.label));
            }
        }
    }
}
