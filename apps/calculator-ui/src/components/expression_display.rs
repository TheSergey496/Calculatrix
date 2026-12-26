//! Renders the notation tree produced by `calc-application`. Presentation only.
//!
//! Every container takes its natural height: nothing scales, clips or fixes a row height, so
//! fractions grow the line instead of being squeezed into it. In editable mode each character
//! is its own tap target, the numerator/denominator regions are tap targets, and a caret beside
//! a fraction stretches to the fraction's full height.
//!
//! Tapping a symbol places the caret immediately *after* that symbol, in its own logical region
//! (inside a numerator/denominator when the symbol is inside one). The mapping lives in
//! `calc-application::cursor_after_symbol`; this component only forwards the tapped span.

use crate::state::SessionState;
use calc_application::{Notation, TokenClass, cursor_after_symbol, edge_after, span_of};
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
                            let source = session.buffer.read().text().to_string();
                            session.set_caret(cursor_after_symbol(&source, span));
                        },
                        "{text}"
                    }
                }
            } else {
                rsx! { span { class: "math-atom {css}", "{text}" } }
            }
        }
        Notation::Row(children) => {
            // Rows are presentation-only groupings; flatten one level so an edge caret that
            // `explode` wrapped beside a fraction becomes a sibling we can anchor.
            let mut flat: Vec<Notation> = Vec::new();
            for child in children {
                match child {
                    Notation::Row(inner) => flat.extend(inner),
                    other => flat.push(other),
                }
            }
            let segments = anchor_segments(flat);
            rsx! {
                span { class: "math-group",
                    for (si, (anchored, nodes)) in segments.into_iter().enumerate() {
                        if anchored {
                            span { class: "math-frac-anchor", key: "a{si}",
                                for (ni, node) in nodes.into_iter().enumerate() {
                                    LayoutNode { key: "{si}-{ni}", node, editable }
                                }
                            }
                        } else {
                            for (ni, node) in nodes.into_iter().enumerate() {
                                LayoutNode { key: "p{si}-{ni}", node, editable }
                            }
                        }
                    }
                }
            }
        }
        Notation::Fraction {
            numerator,
            denominator,
            span,
            ..
        } => {
            let num_end = span_of(&numerator).map_or(span.start, |s| s.end);
            let den_end = span_of(&denominator).map_or(span.start, |s| s.end);
            let frac_end = span.end;
            let body = rsx! {
                FracRegion { class: "math-frac-num", editable, end: num_end, node: *numerator }
                span { class: "math-frac-bar" }
                FracRegion { class: "math-frac-den", editable, end: den_end, node: *denominator }
            };
            if editable {
                rsx! {
                    span {
                        class: "math-frac",
                        onclick: move |event| {
                            event.stop_propagation();
                            let text = session.buffer.read().text().to_string();
                            session.set_caret(edge_after(&text, frac_end));
                        },
                        {body}
                    }
                }
            } else {
                rsx! { span { class: "math-frac", {body} } }
            }
        }
    }
}

/// A numerator or denominator region. Tapping its padding / empty space places the caret at the
/// region's end; tapping a character inside is handled by that character's own tap target,
/// which places the caret after the character within the region.
#[component]
fn FracRegion(class: &'static str, editable: bool, end: usize, node: Notation) -> Element {
    let session = use_context::<SessionState>();
    if editable {
        rsx! {
            span {
                class: "{class}",
                onclick: move |event| {
                    event.stop_propagation();
                    session.set_cursor(end);
                },
                LayoutNode { node, editable }
            }
        }
    } else {
        rsx! { span { class: "{class}", LayoutNode { node, editable } } }
    }
}

/// Group a fraction with any immediately adjacent caret(s) so the outside caret can stretch to
/// the fraction's height; everything else stays inline and wraps naturally.
fn anchor_segments(children: Vec<Notation>) -> Vec<(bool, Vec<Notation>)> {
    let mut out: Vec<(bool, Vec<Notation>)> = Vec::new();
    let mut plain: Vec<Notation> = Vec::new();
    let mut iter = children.into_iter().peekable();
    while let Some(node) = iter.next() {
        if matches!(node, Notation::Fraction { .. }) {
            let mut anchored = Vec::new();
            if matches!(plain.last(), Some(Notation::Caret)) {
                anchored.push(plain.pop().unwrap());
            }
            anchored.push(node);
            if matches!(iter.peek(), Some(Notation::Caret)) {
                anchored.push(iter.next().unwrap());
            }
            if !plain.is_empty() {
                out.push((false, std::mem::take(&mut plain)));
            }
            out.push((true, anchored));
        } else {
            plain.push(node);
        }
    }
    if !plain.is_empty() {
        out.push((false, plain));
    }
    out
}
