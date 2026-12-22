use crate::components::calculation_history::CalculationHistory;
use crate::components::current_input::CurrentInput;
use crate::state::{KeyboardState, SessionState};
use crate::themes::ThemeState;
use dioxus::prelude::*;

#[component]
pub fn CalculatorWorkspace() -> Element {
    let session = use_context::<SessionState>();
    let keyboard = use_context::<KeyboardState>();
    let theme = use_context::<ThemeState>();

    let history_empty = session.history.read().is_empty();
    let mode = (keyboard.mode)();
    let mode_label = mode.label();
    let mode_glyph = mode.glyph();
    let mode_phase = mode.phase();
    let mode_available = mode.available();
    let theme_label = (theme.mode)().label();

    rsx! {
        section { class: "workspace",
            header { class: "workspace-bar",
                div { class: "brand",
                    span { class: "brand-mark", "\u{2211}" }
                    span { class: "brand-name", "Calculatrix" }
                }
                div { class: "workspace-actions",
                    span {
                        class: "mode-chip",
                        title: "Swipe {mode_glyph} to reach {mode_label}",
                        span { class: "mode-glyph", "{mode_glyph}" }
                        span { "{mode_label}" }
                        if !mode_available {
                            span { class: "mode-soon", "{mode_phase}" }
                        }
                    }
                    button {
                        class: "ghost-button",
                        disabled: history_empty,
                        onclick: move |_| session.clear_history(),
                        "Clear history"
                    }
                    button {
                        class: "ghost-button",
                        onclick: move |_| theme.cycle(),
                        "Theme: {theme_label}"
                    }
                }
            }
            CalculationHistory {}
            CurrentInput {}
        }
    }
}
