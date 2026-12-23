use crate::components::calculation_history::CalculationHistory;
use crate::components::current_input::CurrentInput;
use crate::state::SessionState;
use crate::themes::ThemeState;
use dioxus::prelude::*;

#[component]
pub fn CalculatorWorkspace() -> Element {
    let session = use_context::<SessionState>();
    let theme = use_context::<ThemeState>();

    let history_empty = session.history.read().is_empty();
    let theme_label = (theme.mode)().label();

    rsx! {
        section { class: "workspace",
            header { class: "workspace-bar",
                div { class: "brand",
                    span { class: "brand-mark", "\u{2211}" }
                    span { class: "brand-name", "Calculatrix" }
                }
                div { class: "workspace-actions",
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
