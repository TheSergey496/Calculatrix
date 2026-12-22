//! Calculus mode: layout foundation for P4, gated on the symbolic decision (ADR D1).

use crate::components::key_button::{EDIT_ROW, KeyGrid, KeySpec};
use dioxus::prelude::*;

const KEYS: &[KeySpec] = &[
    KeySpec::future("\u{222b}"),
    KeySpec::future("\u{222c}"),
    KeySpec::future("\u{222e}"),
    KeySpec::future("\u{2202}"),
    KeySpec::future("\u{2207}"),
    KeySpec::future("d/dx"),
    KeySpec::future("\u{2202}/\u{2202}x"),
    KeySpec::future("lim"),
    KeySpec::future("\u{2192}"),
    KeySpec::future("\u{221e}"),
    KeySpec::future("\u{2211}"),
    KeySpec::future("\u{220f}"),
    KeySpec::future("\u{0394}"),
    KeySpec::future("dx"),
    KeySpec::future("dt"),
    KeySpec::future("["),
    KeySpec::future("]"),
    KeySpec::future(";"),
    KeySpec::future("\u{2248}"),
    KeySpec::future("\u{2261}"),
];

#[component]
pub fn CalculusKeys() -> Element {
    rsx! {
        div { class: "advanced-panel",
            KeyGrid { specs: KEYS }
            KeyGrid { specs: EDIT_ROW }
        }
    }
}
