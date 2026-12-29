//! Basic mode: ordinary calculations without mode switching. A 5x4 pad — the numeric core plus
//! a right-hand "science" column (powers and constants) so everyday scientific use never needs
//! to leave Basic. The shared editing row (C, Backspace, (, ), =) is rendered once by the
//! keyboard container below every mode, so it is not duplicated here.
//!
//! The `e` key is contextual (`InsertE`): after a numeric literal it begins a scientific-notation
//! exponent; elsewhere it inserts Euler's constant.

use crate::components::key_button::{KeyAction, KeyGrid, KeyKind, KeySpec};
use dioxus::prelude::*;

pub(crate) const KEYS: &[KeySpec] = &[
    KeySpec::new("7", KeyKind::Digit, KeyAction::Insert("7")),
    KeySpec::new("8", KeyKind::Digit, KeyAction::Insert("8")),
    KeySpec::new("9", KeyKind::Digit, KeyAction::Insert("9")),
    KeySpec::new("\u{00f7}", KeyKind::Operator, KeyAction::Insert("/")),
    KeySpec::new("x\u{00b2}", KeyKind::Action, KeyAction::InsertMath("^2")),
    KeySpec::new("4", KeyKind::Digit, KeyAction::Insert("4")),
    KeySpec::new("5", KeyKind::Digit, KeyAction::Insert("5")),
    KeySpec::new("6", KeyKind::Digit, KeyAction::Insert("6")),
    KeySpec::new("\u{00d7}", KeyKind::Operator, KeyAction::Insert("*")),
    KeySpec::new("x\u{02b8}", KeyKind::Action, KeyAction::InsertMath("^")),
    KeySpec::new("1", KeyKind::Digit, KeyAction::Insert("1")),
    KeySpec::new("2", KeyKind::Digit, KeyAction::Insert("2")),
    KeySpec::new("3", KeyKind::Digit, KeyAction::Insert("3")),
    KeySpec::new("\u{2212}", KeyKind::Operator, KeyAction::Insert("-")),
    KeySpec::new("\u{03c0}", KeyKind::Action, KeyAction::InsertMath("pi")),
    KeySpec::new("\u{00b1}", KeyKind::Action, KeyAction::ToggleSign),
    KeySpec::new("0", KeyKind::Digit, KeyAction::Insert("0")),
    KeySpec::new(".", KeyKind::Digit, KeyAction::Insert(".")),
    KeySpec::new("+", KeyKind::Operator, KeyAction::Insert("+")),
    KeySpec::new("e", KeyKind::Action, KeyAction::InsertE),
];

#[component]
pub fn BasicKeys() -> Element {
    rsx! {
        div { class: "basic-panel",
            KeyGrid { specs: KEYS }
        }
    }
}
