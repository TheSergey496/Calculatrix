//! Renders a `Notation` tree as a thin SVG projection of the shared mathematical layout
//! (`crate::math_layout`). The engine owns every position: glyph baselines, fraction bars,
//! slot outlines and the caret rectangle all come from one geometry.
//!
//! SVG is used because `<text y>` places the alphabetic baseline exactly at the computed
//! coordinate on every platform and font, and the whole canvas scales with CSS `font-size`
//! (the existing 22px editor / 18px history / small-screen rules keep working unchanged).
//!
//! When `max_width_em` is provided (the editable line), the layout is measured against that
//! available width and wraps onto additional visual lines instead of overflowing horizontally;
//! the canvas width never exceeds the container. Passive history renders pass no width and keep
//! the natural single-canvas layout.
//!
//! Taps are identity-based, like the original working editor: every *painted* symbol that
//! carries a source span is its own tap target (`pointer-events: all` + its own `onclick`),
//! so tapping a glyph selects exactly that glyph's span — no coordinate measurement or
//! conversion, and no dependence on a separate overlay aligning with the painted text.
//! `AfterSymbol` goes through the application layer's `cursor_after_symbol` (the documented
//! tap-after-target rule, including structure edges). This works identically on every wrapped
//! line because each line's glyphs and hit regions come from the same layout.
//!
//! Underneath the glyphs, the shared hit-region tree is rendered as transparent fallback
//! rects (parents first, children last, full-canvas fallback first) for areas with no painted
//! spanned glyph: empty slots, slot backgrounds, fraction bars, big-operator bands and
//! synthetic delimiters. Those carry `Offset` / structure `AfterSymbol` actions. Because the
//! painted glyphs are on top, a tap on a symbol always hits the symbol itself.
//!
//! Every handler stops propagation, so the line's fallback (caret to end) only fires on truly
//! empty line area outside the canvas. Passive history renders emit no handlers and no tap
//! rects, so taps bubble to the recall button. The caret keeps `pointer-events: none`.
//!
//! The caret is a rect from `layout.caret`; an effect keeps it scrolled into view *vertically*
//! with `Nearest` (no movement when already visible). Horizontal `Nearest` can never move the
//! editor: the bounded canvas fits the container, so the caret is always horizontally visible
//! and there is no horizontal overflow to scroll. Caret movement never changes any layout
//! measurement or line break.
//!
//! The empty-editor placeholder is rendered through the same engine (`placeholder_layout`) so
//! its height and top gap are identical to a real expression's.

use crate::math_layout::{self, Draw, HitAction, HitRegion, MathLayout, Rect};
use crate::state::SessionState;
use calc_application::{Notation, TokenClass};
use dioxus::prelude::*;
use std::rc::Rc;

fn class_name(class: Option<TokenClass>) -> &'static str {
    match class {
        Some(TokenClass::Number) => "tok-number",
        Some(TokenClass::Operator) => "tok-operator",
        Some(TokenClass::Paren) => "tok-paren",
        Some(TokenClass::Whitespace) => "tok-space",
        Some(TokenClass::Invalid) => "tok-invalid",
        Some(TokenClass::Constant) => "tok-constant",
        Some(TokenClass::Function) => "tok-function",
        Some(TokenClass::Variable) => "tok-variable",
        None => "",
    }
}

/// Stable, rounded attribute values: identical geometry always produces identical strings,
/// so caret movement never even touches unrelated DOM attributes.
fn fmt(value: f64) -> String {
    let value = if value.abs() < 0.0005 { 0.0 } else { value };
    format!("{value:.3}")
}

/// Append a hit region and then its descendants in paint order (parents first, children
/// last). Used only for the fallback layer beneath the painted glyphs.
fn collect_tap_targets(region: &HitRegion, out: &mut Vec<(Rect, HitAction)>) {
    out.push((region.rect, region.action));
    for child in &region.children {
        collect_tap_targets(child, out);
    }
}

/// Fallback tap regions in paint order, preceded by a full-canvas fallback carrying the root
/// action (so padding-margin taps resolve like `hit_test`'s fallback).
fn tap_targets(layout: &MathLayout) -> Vec<(Rect, HitAction)> {
    let mut out = vec![(
        Rect::at(0.0, 0.0, layout.width, layout.height()),
        layout.hit.action,
    )];
    collect_tap_targets(&layout.hit, &mut out);
    out
}

/// Top-level display entry. `editable` enables tap-to-place-caret and caret scrolling.
/// `placeholder` renders the dim empty-editor "0" through the same layout metrics.
/// `max_width_em` constrains the layout to the available width (in root em) and enables
/// structural line wrapping; without it the natural single-canvas layout is used.
#[component]
pub fn ExpressionDisplay(
    node: Notation,
    editable: bool,
    placeholder: Option<bool>,
    max_width_em: Option<f64>,
) -> Element {
    let mut session = use_context::<SessionState>();
    let is_placeholder = placeholder.unwrap_or(false);
    let layout = if is_placeholder {
        math_layout::placeholder_layout()
    } else if let Some(width) = max_width_em {
        math_layout::layout_notation_within(&node, width)
    } else {
        math_layout::layout_notation(&node)
    };
    let mut caret_node = use_signal(|| None::<Rc<MountedData>>);

    // Keep the caret visible while navigating tall structures. Subscribes to the buffer
    // (via session.caret()) and to the caret's mount; `Nearest` scrolls only when needed.
    // Only the bounded (editable) line scrolls, and only vertically: the canvas fits the
    // container width, so horizontal `Nearest` is always a no-op — there is no horizontal
    // overflow and the caret never auto-scrolls sideways.
    use_effect(move || {
        if !editable || max_width_em.is_none() {
            return;
        }
        let _ = session.caret();
        if let Some(node) = caret_node() {
            spawn(async move {
                let _ = node
                    .scroll_to_with_options(ScrollToOptions {
                        behavior: ScrollBehavior::Smooth,
                        vertical: ScrollLogicalPosition::Nearest,
                        horizontal: ScrollLogicalPosition::Nearest,
                    })
                    .await;
            });
        }
    });

    let width = fmt(layout.width);
    let height = fmt(layout.height());
    let view_box = format!("0 0 {width} {height}");
    let style = format!("width: {width}em; height: {height}em;");
    // Fallback layer exists only for the editable line; passive history renders stay inert.
    let targets = if editable {
        tap_targets(&layout)
    } else {
        Vec::new()
    };

    let key = "caret";
    rsx! {
        svg {
            class: "math-row math-canvas",
            "viewBox": "{view_box}",
            style: "{style}",
            // Fallback rects UNDER the painted glyphs: slots, bars, big-operator bands,
            // synthetic delimiters, backgrounds. Inline pointer-events outranks the
            // stylesheet's `.math-canvas rect { pointer-events: none }`.
            for (index, (region, action)) in targets.into_iter().enumerate() {
                rect {
                    key: "hit{index}",
                    class: "math-hit",
                    "x": "{fmt(region.x)}",
                    "y": "{fmt(region.y)}",
                    "width": "{fmt(region.width)}",
                    "height": "{fmt(region.height)}",
                    style: "pointer-events: all; fill: transparent;",
                    onclick: move |event| {
                        event.stop_propagation();
                        match action {
                            HitAction::AfterSymbol(span) => {
                                let caret = session.cursor_after_symbol(span);
                                session.set_caret(caret);
                            }
                            HitAction::Offset(offset) => session.set_cursor(offset),
                        }
                    },
                }
            }
            // Painted symbols ON TOP. Spanned glyphs are their own tap targets.
            for (index, draw) in layout.draws.iter().enumerate() {
                DrawNode { key: "{index}", draw: draw.clone(), dim: is_placeholder, editable }
            }
            if let Some(caret) = layout.caret {
                rect {
                    key: "{key}",
                    class: "math-caret",
                    "x": "{fmt(caret.x)}",
                    "y": "{fmt(caret.y)}",
                    "width": "{fmt(caret.width)}",
                    "height": "{fmt(caret.height)}",
                    "rx": "0.04",
                    onmounted: move |event| caret_node.set(Some(event.data())),
                }
            }
        }
    }
}

/// One display-list item. Spanned glyphs become identity-based tap targets when editable;
/// everything else is inert (the fallback layer beneath handles non-glyph areas).
#[component]
fn DrawNode(draw: Draw, dim: bool, editable: bool) -> Element {
    let mut session = use_context::<SessionState>();
    match draw {
        Draw::Glyph(glyph) => {
            let class = if dim {
                "math-placeholder"
            } else {
                class_name(glyph.class)
            };
            let transform = format!(
                "translate({} {}) scale(1 {})",
                fmt(glyph.x_center),
                fmt(glyph.baseline),
                fmt(glyph.stretch)
            );
            let span = glyph.span;
            let tappable = editable && span.is_some();
            let style = if tappable {
                "pointer-events: all; cursor: text;"
            } else {
                ""
            };
            rsx! {
                text {
                    class: "{class}",
                    "font-size": "{fmt(glyph.size)}",
                    "text-anchor": "middle",
                    "transform": "{transform}",
                    style: "{style}",
                    onclick: move |event| {
                        if !tappable {
                            return;
                        }
                        event.stop_propagation();
                        if let Some(span) = span {
                            let caret = session.cursor_after_symbol(span);
                            session.set_caret(caret);
                        }
                    },
                    "{glyph.text}"
                }
            }
        }
        Draw::Bar(rect) => rsx! {
            rect {
                class: "math-bar",
                "x": "{fmt(rect.x)}",
                "y": "{fmt(rect.y)}",
                "width": "{fmt(rect.width)}",
                "height": "{fmt(rect.height)}",
            }
        },
        Draw::SlotOutline(rect) => rsx! {
            rect {
                class: "math-slot-outline",
                "x": "{fmt(rect.x)}",
                "y": "{fmt(rect.y)}",
                "width": "{fmt(rect.width)}",
                "height": "{fmt(rect.height)}",
                "rx": "0.1",
            }
        },
    }
}
