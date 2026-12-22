//! Renders the notation tree produced by `calc-application`. Presentation only.
//!
//! Every container takes its natural height: nothing scales, clips or fixes a row height, so
//! fractions grow the line instead of being squeezed into it. In editable mode each character
//! is its own tap target that places the caret.

use crate::state::SessionState;
use calc_application::{Notation, TokenClass};
use dioxus::prelude::*;

const fn class_name(class: TokenClass) -> &'static str {
    match class {
        TokenClass::Number => "tok-number",
        TokenClass::Operator => "tok-operator",
        TokenClass::Paren => "tok-paren",
        TokenClass::Whitespace => "tok-space",
        TokenClass::Invalid => "tok-invalid",
    }
}

#[component]
pub fn ExpressionDisplay(notation: Notation, #[props(default)] editable: bool) -> Element {
    rsx! {
        span { class: "math-row",
            LayoutNode { node: notation, editable }
        }
    }
}

#[component]
fn LayoutNode(node: Notation, editable: bool) -> Element {
    let session = use_context::<SessionState>();
    match node {
        Notation::Caret => rsx! { span { class: "caret" } },
        Notation::Text { text, class, span } => {
            let css = class_name(class);
            if editable {
                rsx! {
                    span {
                        class: "math-atom {css} is-tappable",
                        onclick: move |event| {
                            event.stop_propagation();
                            session.set_cursor(span.start);
                        },
                        "{text}"
                    }
                }
            } else {
                rsx! { span { class: "math-atom {css}", "{text}" } }
            }
        }
        Notation::Row(children) => rsx! {
            span { class: "math-group",
                for (index, child) in children.into_iter().enumerate() {
                    LayoutNode { key: "{index}", node: child, editable }
                }
            }
        },
        Notation::Fraction {
            numerator,
            denominator,
        } => rsx! {
            span { class: "math-frac",
                span { class: "math-frac-num",
                    LayoutNode { node: *numerator, editable }
                }
                span { class: "math-frac-bar" }
                span { class: "math-frac-den",
                    LayoutNode { node: *denominator, editable }
                }
            }
        },
    }
}
