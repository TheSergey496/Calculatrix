//! Structural guarantees for the persistent shared row and the per-mode key tables. Phase Two
//! makes Calculus live and groups related operations behind long-press keys; these tests guard
//! the allocation (no shared-control duplication, grouped defaults are templates, future keys
//! stay disabled) without a DOM harness.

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
fn equations_and_matrices_keys_are_all_future() {
    for keys in [equations::KEYS, matrices::KEYS] {
        assert!(keys.iter().all(|key| key.action == KeyAction::Future));
    }
}

#[test]
fn calculus_has_live_keys_and_only_clearly_later_futures() {
    let live = calculus::KEYS
        .iter()
        .filter(|key| key.action != KeyAction::Future)
        .count();
    assert!(live >= 10, "calculus must expose its required categories");
    for key in calculus::KEYS {
        if key.action == KeyAction::Future {
            assert!(
                matches!(
                    key.label,
                    "lim" | "\u{222b}" | "\u{222c}" | "\u{222e}" | "\u{2207}"
                ),
                "unexpected future key {}",
                key.label
            );
        }
    }
}

#[test]
fn grouped_defaults_insert_templates() {
    for key in calculus::KEYS {
        if let KeyAction::Grouped(spec) = key.action {
            assert!(!spec.options.is_empty());
            // The default (first) option is what a plain tap inserts.
            assert!(!spec.options[0].template.is_empty());
        }
    }
}

#[test]
fn basic_gains_powers_and_constants() {
    let templates: Vec<&str> = basic::KEYS
        .iter()
        .filter_map(|key| match key.action {
            KeyAction::InsertMath(text) => Some(text),
            _ => None,
        })
        .collect();
    assert!(templates.contains(&"^2"));
    assert!(templates.contains(&"^"));
    assert!(templates.contains(&"pi"));
    assert!(templates.contains(&"e"));
}

#[test]
fn advanced_modes_have_disjoint_labels() {
    use crate::components::key_button::{KeyKind, KeySpec};
    use crate::components::virtual_keyboard::{calculus, equations, matrices};

    // Phase Two turned Calculus into a live keyboard: its variable group ("x") and power group
    // ("x²") deliberately cover symbols that Equations still sketches as disabled P3 placeholders.
    // The invariant that still matches the design is that the *planned* (Future) keys of the
    // advanced modes stay disjoint, so no upcoming operation is double-booked across modes.
    let modes: [&[KeySpec]; 3] = [equations::KEYS, calculus::KEYS, matrices::KEYS];
    let planned: [Vec<&str>; 3] = modes.map(|keys| {
        keys.iter()
            .filter(|key| key.kind == KeyKind::Future)
            .map(|key| key.label)
            .collect()
    });
    for (index, a) in planned.iter().enumerate() {
        for b in planned.iter().skip(index + 1) {
            for label in a {
                assert!(
                    !b.contains(label),
                    "planned key appears in two advanced modes: {label}"
                );
            }
        }
    }
}
