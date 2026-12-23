//! Equations mode: layout foundation for P3. Every mathematical key is disabled.
//! The shared editing row is rendered by the keyboard container, not here.

use crate::components::key_button::{KeyGrid, KeySpec};
use dioxus::prelude::*;

pub(crate) const KEYS: &[KeySpec] = &[
    KeySpec::future("x"),
    KeySpec::future("y"),
    KeySpec::future("z"),
    KeySpec::future("a"),
    KeySpec::future("b"),
    KeySpec::future("="),
    KeySpec::future("\u{2260}"),
    KeySpec::future("<"),
    KeySpec::future(">"),
    KeySpec::future("\u{2264}"),
    KeySpec::future("x\u{00b2}"),
    KeySpec::future("x\u{207f}"),
    KeySpec::future("\u{221a}"),
    KeySpec::future("\u{207f}\u{221a}"),
    KeySpec::future("\u{2265}"),
    KeySpec::future("{"),
    KeySpec::future("}"),
    KeySpec::future(","),
    KeySpec::future("|"),
    KeySpec::future("\u{2234}"),
];

#[component]
pub fn EquationsKeys() -> Element {
    rsx! {
        div { class: "advanced-panel",
            KeyGrid { specs: KEYS }
        }
    }
}
