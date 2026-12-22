//! Presentation-only layout tree for mathematical notation.
//!
//! Rows take their natural height: nothing here scales, clips or fixes a row height, so
//! fractions, scripts and matrices can be added later without reworking the container.
//! Phase One produces `Row` of `Atom` only. `Fraction`, `Script` and `Matrix` variants will
//! be introduced together with the AST-to-layout lowering in the application layer.

use calc_application::{DisplayToken, TokenClass};
use dioxus::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub enum MathLayout {
    Row(Vec<MathLayout>),
    Atom { text: String, class: &'static str },
}

const fn class_name(class: TokenClass) -> &'static str {
    match class {
        TokenClass::Number => "tok-number",
        TokenClass::Operator => "tok-operator",
        TokenClass::Paren => "tok-paren",
        TokenClass::Whitespace => "tok-space",
        TokenClass::Invalid => "tok-invalid",
    }
}

#[must_use]
pub fn layout_from_tokens(tokens: &[DisplayToken]) -> MathLayout {
    MathLayout::Row(
        tokens
            .iter()
            .map(|token| MathLayout::Atom {
                text: token.text.clone(),
                class: class_name(token.class),
            })
            .collect(),
    )
}

#[component]
pub fn ExpressionDisplay(tokens: Vec<DisplayToken>) -> Element {
    let layout = layout_from_tokens(&tokens);
    rsx! {
        LayoutNode { layout }
    }
}

#[component]
fn LayoutNode(layout: MathLayout) -> Element {
    match layout {
        MathLayout::Row(children) => rsx! {
            span { class: "math-row",
                for (index, child) in children.into_iter().enumerate() {
                    LayoutNode { key: "{index}", layout: child }
                }
            }
        },
        MathLayout::Atom { text, class } => rsx! {
            span { class: "math-atom {class}", "{text}" }
        },
    }
}
