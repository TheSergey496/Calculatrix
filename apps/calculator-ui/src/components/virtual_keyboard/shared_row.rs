//! The one persistent editing row, rendered once by the keyboard container so it occupies the
//! same position in every mode and never moves or duplicates during a swipe. `=` is last
//! (bottom-right). Order: C, Backspace, (, ), =.

use crate::components::key_button::{KeyAction, KeyGrid, KeyKind, KeySpec};
use dioxus::prelude::*;

pub const SHARED_ROW: &[KeySpec] = &[
    KeySpec::new("C", KeyKind::Action, KeyAction::Clear),
    KeySpec::new("\u{232b}", KeyKind::Action, KeyAction::Backspace),
    KeySpec::new("(", KeyKind::Operator, KeyAction::Insert("(")),
    KeySpec::new(")", KeyKind::Operator, KeyAction::Insert(")")),
    KeySpec::new("=", KeyKind::Accent, KeyAction::Evaluate),
];

#[component]
pub fn SharedRow() -> Element {
    rsx! {
        div { class: "shared-row",
            KeyGrid { specs: SHARED_ROW }
        }
    }
}
