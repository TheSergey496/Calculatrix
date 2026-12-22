//! One button renderer and one grid renderer for every keyboard mode.
//! Layouts are static data tables, which keeps components small and modes visually distinct.

use crate::state::{KeyboardState, SessionState};
use dioxus::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Digit,
    Operator,
    Action,
    Accent,
    Future,
}

impl KeyKind {
    const fn class(self) -> &'static str {
        match self {
            Self::Digit => "key-digit",
            Self::Operator => "key-operator",
            Self::Action => "key-action",
            Self::Accent => "key-accent",
            Self::Future => "key-future",
        }
    }
}

/// What a key does. `Future` marks a placeholder for a later phase: it renders disabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Insert(&'static str),
    Backspace,
    Clear,
    ToggleSign,
    Evaluate,
    Future,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySpec {
    pub label: &'static str,
    pub kind: KeyKind,
    pub action: KeyAction,
    pub full_row: bool,
}

impl KeySpec {
    pub const fn new(label: &'static str, kind: KeyKind, action: KeyAction) -> Self {
        Self {
            label,
            kind,
            action,
            full_row: false,
        }
    }

    pub const fn full(label: &'static str, kind: KeyKind, action: KeyAction) -> Self {
        Self {
            label,
            kind,
            action,
            full_row: true,
        }
    }

    pub const fn future(label: &'static str) -> Self {
        Self::new(label, KeyKind::Future, KeyAction::Future)
    }
}

/// Editing controls shared by the advanced modes, all of which are implemented today.
pub const EDIT_ROW: &[KeySpec] = &[
    KeySpec::new("\u{232b}", KeyKind::Action, KeyAction::Backspace),
    KeySpec::new("C", KeyKind::Action, KeyAction::Clear),
    KeySpec::new("(", KeyKind::Operator, KeyAction::Insert("(")),
    KeySpec::new(")", KeyKind::Operator, KeyAction::Insert(")")),
    KeySpec::new("=", KeyKind::Accent, KeyAction::Evaluate),
];

#[component]
pub fn KeyGrid(specs: &'static [KeySpec]) -> Element {
    rsx! {
        div { class: "key-grid",
            for (index, spec) in specs.iter().enumerate() {
                KeyButton { key: "{index}", spec: *spec }
            }
        }
    }
}

#[component]
pub fn KeyButton(spec: KeySpec) -> Element {
    let session = use_context::<SessionState>();
    let keyboard = use_context::<KeyboardState>();
    let is_future = spec.action == KeyAction::Future;
    let kind_class = spec.kind.class();
    let row_class = if spec.full_row { "key-full" } else { "" };
    let hint = if is_future {
        "Planned for a later phase"
    } else {
        spec.label
    };

    rsx! {
        button {
            class: "key {kind_class} {row_class}",
            disabled: is_future,
            title: "{hint}",
            onclick: move |_| {
                if keyboard.take_suppression() {
                    return;
                }
                match spec.action {
                    KeyAction::Insert(text) => session.insert(text),
                    KeyAction::Backspace => session.backspace(),
                    KeyAction::Clear => session.clear(),
                    KeyAction::ToggleSign => session.toggle_sign(),
                    KeyAction::Evaluate => session.evaluate(),
                    KeyAction::Future => {}
                }
            },
            "{spec.label}"
        }
    }
}
