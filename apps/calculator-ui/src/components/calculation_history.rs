use crate::components::expression_display::ExpressionDisplay;
use crate::components::virtual_keyboard::gesture_handler::KeyboardMode;
use crate::state::SessionState;
use calc_application::HistoryEntry;
use dioxus::prelude::*;
use std::rc::Rc;

#[component]
pub fn CalculationHistory() -> Element {
    let session = use_context::<SessionState>();
    let mut anchor = use_signal(|| None::<Rc<MountedData>>);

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
    let hint = format!(
        "Drag {} Basic \u{00b7} {} Equations \u{00b7} {} Calculus \u{00b7} {} Matrices",
        KeyboardMode::Basic.glyph(),
        KeyboardMode::Equations.glyph(),
        KeyboardMode::Calculus.glyph(),
        KeyboardMode::Matrices.glyph()
    );

    rsx! {
        div { class: "history", role: "log",
            if entries.is_empty() {
                div { class: "history-empty",
                    p { "Type an expression, then press =." }
                    p { "Tap a past expression to edit it, or its answer to continue from it." }
                    p { "Tap any character to move the cursor; drag the keypad to switch mode." }
                    p { class: "swipe-hint", "{hint}" }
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
    let expression = calc_application::notation(&entry.input);
    let is_error = entry.outcome.is_error();
    let outcome_class = if is_error { "is-error" } else { "is-value" };
    let outcome_text = entry.outcome.text().to_string();
    let prefix = if is_error { "!" } else { "=" };

    rsx! {
        article { class: "history-row",
            button {
                class: "history-recall",
                title: "Load this expression for editing",
                onclick: move |_| session.recall(index),
                ExpressionDisplay { notation: expression }
            }
            div { class: "history-outcome {outcome_class}",
                span { class: "outcome-mark", "{prefix}" }
                if is_error {
                    span { class: "outcome-text", "{outcome_text}" }
                } else {
                    button {
                        class: "outcome-text outcome-recall",
                        title: "Copy this answer into the expression",
                        onclick: move |_| session.recall_result(index),
                        "{outcome_text}"
                    }
                }
            }
        }
    }
}
