use crate::components::calculator_workspace::CalculatorWorkspace;
use crate::components::virtual_keyboard::VirtualKeyboard;
use dioxus::prelude::*;

/// The homepage is the calculator: ~70% workspace above, ~30% keyboard below.
/// The split itself is expressed in CSS so it can adapt to orientation without Rust changes.
#[component]
pub fn CalculatorScreen() -> Element {
    rsx! {
        div { class: "screen",
            CalculatorWorkspace {}
            VirtualKeyboard {}
        }
    }
}
