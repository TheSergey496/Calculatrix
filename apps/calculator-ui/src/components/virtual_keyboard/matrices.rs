//! Matrices mode: layout foundation for P3 (`calc-linear-algebra`).
//! The shared editing row is rendered by the keyboard container, not here.

use crate::components::key_button::{KeyGrid, KeySpec};
use dioxus::prelude::*;

pub(crate) const KEYS: &[KeySpec] = &[
    KeySpec::future("2\u{00d7}2"),
    KeySpec::future("3\u{00d7}3"),
    KeySpec::future("m\u{00d7}n"),
    KeySpec::future("I"),
    KeySpec::future("0"),
    KeySpec::future("[ ]"),
    KeySpec::future("\u{23a1}\u{23a4}"),
    KeySpec::future("\u{27e8}\u{27e9}"),
    KeySpec::future("det"),
    KeySpec::future("tr"),
    KeySpec::future("+row"),
    KeySpec::future("\u{2212}row"),
    KeySpec::future("+col"),
    KeySpec::future("\u{2212}col"),
    KeySpec::future("A\u{1d40}"),
    KeySpec::future("A\u{207b}\u{00b9}"),
    KeySpec::future("A\u{00b7}B"),
    KeySpec::future("rank"),
    KeySpec::future("vec"),
    KeySpec::future("\u{2297}"),
];

#[component]
pub fn MatricesKeys() -> Element {
    rsx! {
        div { class: "advanced-panel",
            KeyGrid { specs: KEYS }
        }
    }
}
