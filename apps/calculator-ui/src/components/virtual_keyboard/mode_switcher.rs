//! Accessible, gesture-free mode switching plus a permanent reminder of the swipe mapping.

use crate::components::virtual_keyboard::gesture_handler::KeyboardMode;
use crate::state::KeyboardState;
use dioxus::prelude::*;

#[component]
pub fn ModeSwitcher() -> Element {
    let keyboard = use_context::<KeyboardState>();
    let active = (keyboard.mode)();
    let note = format!(
        "{} layout preview \u{2014} these operations arrive in {}.",
        active.label(),
        active.phase()
    );

    rsx! {
        div { class: "mode-bar",
            div { class: "mode-tabs", role: "tablist",
                for mode in KeyboardMode::ALL {
                    button {
                        key: "{mode.slug()}",
                        class: if mode == active { "mode-tab is-active" } else { "mode-tab" },
                        role: "tab",
                        title: "Switch to {mode.label()}",
                        onclick: move |_| keyboard.set_mode(mode),
                        span { class: "mode-tab-label", "{mode.label()}" }
                        if !mode.available() {
                            span { class: "mode-soon", "{mode.phase()}" }
                        }
                    }
                }
            }
            div { class: "swipe-hint",
                "\u{2193} Basic \u{00b7} \u{2192} Equations \u{00b7} \u{2190} Calculus \u{00b7} \u{2191} Matrices"
            }
            if !active.available() {
                div { class: "mode-note", "{note}" }
            }
        }
    }
}
