use crate::components::virtual_keyboard::basic::BasicKeys;
use crate::components::virtual_keyboard::calculus::CalculusKeys;
use crate::components::virtual_keyboard::equations::EquationsKeys;
use crate::components::virtual_keyboard::matrices::MatricesKeys;
use crate::components::virtual_keyboard::mode_switcher::ModeSwitcher;
use crate::state::{KeyboardMode, KeyboardState};
use dioxus::prelude::*;

/// Hosts the four mode panels and the single set of pointer handlers that drive navigation.
///
/// Pointer events unify mouse and touch on every target `WebView`, so one code path serves
/// desktop and Android. `touch-action: none` on the surface stops the browser from
/// interpreting the same gesture as a scroll or zoom.
#[component]
pub fn VirtualKeyboard() -> Element {
    let keyboard = use_context::<KeyboardState>();
    let mode = (keyboard.mode)();
    let slug = mode.slug();

    rsx! {
        section { class: "keyboard",
            ModeSwitcher {}
            div {
                class: "keyboard-surface",
                onpointerdown: move |event| {
                    let point = event.client_coordinates();
                    keyboard.begin(event.pointer_id(), point.x, point.y);
                },
                onpointerup: move |event| {
                    let point = event.client_coordinates();
                    keyboard.end(event.pointer_id(), point.x, point.y);
                },
                onpointerleave: move |event| {
                    let point = event.client_coordinates();
                    keyboard.end(event.pointer_id(), point.x, point.y);
                },
                onpointercancel: move |_| keyboard.cancel(),
                // Keying on the mode remounts the panel, which replays the entry animation.
                div { key: "{slug}", class: "keyboard-panel",
                    if mode == KeyboardMode::Basic { BasicKeys {} }
                    if mode == KeyboardMode::Equations { EquationsKeys {} }
                    if mode == KeyboardMode::Calculus { CalculusKeys {} }
                    if mode == KeyboardMode::Matrices { MatricesKeys {} }
                }
            }
        }
    }
}
