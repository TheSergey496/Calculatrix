//! Renders a `Notation` tree. Editing taps map to cursor positions through the session; history
//! rows render passively. Structured operators are laid out from their `StructKind`; their
//! editable slots reuse the same notation renderer, so arguments are full expressions.
//!
//! Every tap handler stops propagation: without this, the ancestor slot/structure/line handlers
//! would run after the leaf and overwrite the caret, sending taps inside nested structures to the
//! wrong (outer) position. The leaf's source span is the geometry-independent hit target; the
//! application layer maps it to the structural cursor position immediately after the symbol.
//!
//! Empty structural slots (an empty fraction part, function argument, bound, or summation/product
//! body) are still editable locations: they render a stable, layout-derived insertion box whose
//! tap places the caret at the slot's insertion offset, so an empty body can be selected and
//! remains selectable after its contents are deleted.

use crate::state::SessionState;
use calc_application::{Notation, StructKind, TokenClass, span_of};
use dioxus::prelude::*;

fn class_name(class: TokenClass) -> &'static str {
    match class {
        TokenClass::Number => "tok-number",
        TokenClass::Operator => "tok-operator",
        TokenClass::Paren => "tok-paren",
        TokenClass::Whitespace => "tok-space",
        TokenClass::Invalid => "tok-invalid",
        TokenClass::Constant => "tok-constant",
        TokenClass::Function => "tok-function",
        TokenClass::Variable => "tok-variable",
    }
}

/// Whether a notation subtree has no visible symbols (an empty editable slot). Such slots still
/// expose insertion geometry so they can be tapped.
fn is_empty_notation(node: &Notation) -> bool {
    match node {
        Notation::Text { text, .. } => text.is_empty(),
        Notation::Row(parts) => parts.iter().all(is_empty_notation),
        Notation::Caret => true,
        _ => false,
    }
}

/// Top-level display entry. `editable` enables tap-to-place-caret.
#[component]
pub fn ExpressionDisplay(node: Notation, editable: bool) -> Element {
    rsx! {
        span { class: "math-row",
            NotationNode { node, editable }
        }
    }
}

#[component]
fn NotationNode(node: Notation, editable: bool) -> Element {
    let mut session = use_context::<SessionState>();
    match node {
        Notation::Text { text, class, span, .. } => {
            let cls = class_name(class);
            if text.is_empty() {
                rsx! {
                    span {
                        class: "math-slot is-empty {cls}",
                        onclick: move |event| {
                            event.stop_propagation();
                            if editable {
                                session.set_cursor(span.start);
                            }
                        },
                    }
                }
            } else {
                rsx! {
                    span {
                        class: "tok {cls}",
                        onclick: move |event| {
                            event.stop_propagation();
                            if editable {
                                let caret = session.cursor_after_symbol(span);
                                session.set_caret(caret);
                            }
                        },
                        "{text}"
                    }
                }
            }
        }
        Notation::Row(parts) => rsx! {
            for (index , child) in parts.into_iter().enumerate() {
                NotationNode { key: "{index}", node: child, editable }
            }
        },
        Notation::Fraction { numerator, denominator, span, .. } => {
            let num_end = span_of(&numerator).map_or(span.end, |s| s.end);
            let den_end = span_of(&denominator).map_or(span.end, |s| s.end);
            rsx! {
                span {
                    class: "math-frac",
                    onclick: move |event| {
                        event.stop_propagation();
                        if editable {
                            let caret = session.cursor_after_symbol(span);
                            session.set_caret(caret);
                        }
                    },
                    span {
                        class: "math-frac-num",
                        onclick: move |event| {
                            event.stop_propagation();
                            if editable {
                                session.set_cursor(num_end);
                            }
                        },
                        NotationNode { node: *numerator, editable }
                    }
                    span { class: "math-frac-bar" }
                    span {
                        class: "math-frac-den",
                        onclick: move |event| {
                            event.stop_propagation();
                            if editable {
                                session.set_cursor(den_end);
                            }
                        },
                        NotationNode { node: *denominator, editable }
                    }
                }
            }
        }
        Notation::Structured { kind, slots, span } => rsx! {
            StructuredNode { kind, slots, span, editable }
        },
        Notation::Caret => rsx! { span { class: "caret" } },
    }
}

#[component]
fn SlotRegion(slot: Notation, editable: bool) -> Element {
    let mut session = use_context::<SessionState>();
    let empty = is_empty_notation(&slot);
    let region = span_of(&slot);
    let start = region.map_or(0, |s| s.start);
    let end = region.map_or(0, |s| s.end);
    let class = if empty { "math-slot is-empty" } else { "math-slot" };
    rsx! {
        span {
            class: "{class}",
            onclick: move |event| {
                event.stop_propagation();
                if editable {
                    // An empty slot is entered at its insertion point; a filled slot places the
                    // caret at its end (the leaf handlers refine this for symbol taps).
                    session.set_cursor(if empty { start } else { end });
                }
            },
            NotationNode { node: slot, editable }
        }
    }
}

#[component]
fn StructuredNode(
    kind: StructKind,
    slots: Vec<Notation>,
    span: calc_application::Span,
    editable: bool,
) -> Element {
    let mut session = use_context::<SessionState>();
    let slot = |i: usize| slots.get(i).cloned().unwrap_or(Notation::Caret);
    let has_order = slots.len() >= 3;
    let container_tap = move |event: Event<MouseData>| {
        event.stop_propagation();
        if editable {
            let caret = session.cursor_after_symbol(span);
            session.set_caret(caret);
        }
    };

    match kind {
        StructKind::Call(function) => {
            let arg = slot(0);
            rsx! {
                span { class: "math-call", onclick: container_tap,
                    span { class: "tok tok-function", "{function.glyph()}" }
                    span { class: "tok tok-paren", "(" }
                    SlotRegion { slot: arg, editable }
                    span { class: "tok tok-paren", ")" }
                }
            }
        }
        StructKind::Power => {
            let base = slot(0);
            let exponent = slot(1);
            rsx! {
                span { class: "math-power", onclick: container_tap,
                    SlotRegion { slot: base, editable }
                    span { class: "math-sup", SlotRegion { slot: exponent, editable } }
                }
            }
        }
        StructKind::Sum | StructKind::Prod => {
            let index = slot(0);
            let lower = slot(1);
            let upper = slot(2);
            let body = slot(3);
            let symbol = if kind == StructKind::Sum { "\u{2211}" } else { "\u{220f}" };
            rsx! {
                span { class: "math-bigop", onclick: container_tap,
                    span { class: "math-bigop-scripts",
                        span { class: "math-bigop-upper", SlotRegion { slot: upper, editable } }
                        span { class: "math-bigop-sym", "{symbol}" }
                        span { class: "math-bigop-lower",
                            SlotRegion { slot: index, editable }
                            span { class: "tok tok-operator", "=" }
                            SlotRegion { slot: lower, editable }
                        }
                    }
                    span { class: "math-bigop-body", SlotRegion { slot: body, editable } }
                }
            }
        }
        StructKind::Derivative { partial } => {
            let variable = slot(0);
            let (order, operand) = if has_order { (Some(slot(1)), slot(2)) } else { (None, slot(1)) };
            let d = if partial { "\u{2202}" } else { "d" };
            rsx! {
                span { class: "math-deriv", onclick: container_tap,
                    span { class: "math-frac",
                        span { class: "math-frac-num",
                            span { class: "tok tok-function", "{d}" }
                            if let Some(order) = order.clone() {
                                span { class: "math-sup", SlotRegion { slot: order, editable } }
                            }
                        }
                        span { class: "math-frac-bar" }
                        span { class: "math-frac-den",
                            span { class: "tok tok-function", "{d}" }
                            SlotRegion { slot: variable, editable }
                            if let Some(order) = order {
                                span { class: "math-sup", SlotRegion { slot: order, editable } }
                            }
                        }
                    }
                    span { class: "tok tok-paren", "(" }
                    SlotRegion { slot: operand, editable }
                    span { class: "tok tok-paren", ")" }
                }
            }
        }
        StructKind::Differential => {
            let variable = slot(0);
            rsx! {
                span { class: "math-diff", onclick: container_tap,
                    span { class: "tok tok-function", "d" }
                    SlotRegion { slot: variable, editable }
                }
            }
        }
    }
}