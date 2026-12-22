use crate::components::expression_display::ExpressionDisplay;
use crate::state::SessionState;
use calc_application::{HistoryEntry, Outcome};
use dioxus::prelude::*;
use std::rc::Rc;

#[component]
pub fn CalculationHistory() -> Element {
    let session = use_context::<SessionState>();
    let mut anchor = use_signal(|| None::<Rc<MountedData>>);

    // Auto-scroll only when a new entry lands, never on every keystroke, so the user can
    // scroll back through history without being yanked to the bottom.
    use_effect(move || {
        let count = session.history.read().len();
        if count == 0 {
            return;
        }
        if let Some(node) = anchor() {
            spawn(async move {
                let _ = node
                    .scroll_to_with_options(ScrollToOptions {
                        behavior: ScrollBehavior::Smooth,
                        vertical: ScrollLogicalPosition::End,
                        horizontal: ScrollLogicalPosition::Nearest,
                    })
                    .await;
            });
        }
    });

    let entries = session.history.read().clone();

    rsx! {
        div { class: "history", role: "log",
            if entries.is_empty() {
                p { class: "history-empty",
                    "Type an expression, then press =."
                    br {}
                    "Swipe the keypad to change mode."
                }
            }
            for (index, entry) in entries.iter().enumerate() {
                HistoryRow { key: "{index}", index, entry: entry.clone() }
            }
            div {
                class: "history-anchor",
                onmounted: move |event| anchor.set(Some(event.data())),
            }
        }
    }
}

#[component]
fn HistoryRow(index: usize, entry: HistoryEntry) -> Element {
    let session = use_context::<SessionState>();
    let tokens = calc_application::display_tokens(&entry.input);
    let outcome_class = if entry.outcome.is_error() {
        "is-error"
    } else {
        "is-value"
    };
    let outcome_text = entry.outcome.text().to_string();
    let prefix = match &entry.outcome {
        Outcome::Value(_) => "=",
        Outcome::Error(_) => "!",
    };

    rsx! {
        article { class: "history-row",
            button {
                class: "history-recall",
                title: "Load this expression for editing",
                onclick: move |_| session.recall(index),
                ExpressionDisplay { tokens }
            }
            div { class: "history-outcome {outcome_class}",
                span { class: "outcome-mark", "{prefix}" }
                span { class: "outcome-text", "{outcome_text}" }
            }
        }
    }
}
