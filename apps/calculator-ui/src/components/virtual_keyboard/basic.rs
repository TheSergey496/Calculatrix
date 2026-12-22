//! Basic mode: the only mode with implemented mathematics in Phase One.
//!
//! Columns 1-3 are the numeric keypad, column 4 holds sign/point/zero, column 5 the
//! operators. `=` spans the bottom row so it is easy to reach with a thumb.

use crate::components::key_button::{KeyAction, KeyGrid, KeyKind, KeySpec};
use dioxus::prelude::*;

const KEYS: &[KeySpec] = &[
    KeySpec::new("C", KeyKind::Action, KeyAction::Clear),
    KeySpec::new("\u{232b}", KeyKind::Action, KeyAction::Backspace),
    KeySpec::new("(", KeyKind::Operator, KeyAction::Insert("(")),
    KeySpec::new(")", KeyKind::Operator, KeyAction::Insert(")")),
    KeySpec::new("\u{00f7}", KeyKind::Operator, KeyAction::Insert("/")),
    KeySpec::new("7", KeyKind::Digit, KeyAction::Insert("7")),
    KeySpec::new("8", KeyKind::Digit, KeyAction::Insert("8")),
    KeySpec::new("9", KeyKind::Digit, KeyAction::Insert("9")),
    KeySpec::new("\u{00b1}", KeyKind::Action, KeyAction::ToggleSign),
    KeySpec::new("\u{00d7}", KeyKind::Operator, KeyAction::Insert("*")),
    KeySpec::new("4", KeyKind::Digit, KeyAction::Insert("4")),
    KeySpec::new("5", KeyKind::Digit, KeyAction::Insert("5")),
    KeySpec::new("6", KeyKind::Digit, KeyAction::Insert("6")),
    KeySpec::new(".", KeyKind::Digit, KeyAction::Insert(".")),
    KeySpec::new("\u{2212}", KeyKind::Operator, KeyAction::Insert("-")),
    KeySpec::new("1", KeyKind::Digit, KeyAction::Insert("1")),
    KeySpec::new("2", KeyKind::Digit, KeyAction::Insert("2")),
    KeySpec::new("3", KeyKind::Digit, KeyAction::Insert("3")),
    KeySpec::new("0", KeyKind::Digit, KeyAction::Insert("0")),
    KeySpec::new("+", KeyKind::Operator, KeyAction::Insert("+")),
    KeySpec::full("=", KeyKind::Accent, KeyAction::Evaluate),
];

#[component]
pub fn BasicKeys() -> Element {
    rsx! {
        div { class: "basic-panel",
            KeyGrid { specs: KEYS }
        }
    }
}
