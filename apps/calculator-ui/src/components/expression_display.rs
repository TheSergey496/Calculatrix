//! Renders a `Notation` tree as a thin SVG projection of the shared mathematical layout
//! (`crate::math_layout`). The engine owns every position: glyph baselines, fraction bars,
//! slot outlines, the caret rectangle and the hit-region tree all come from one geometry, so
//! rendering, cursor placement and touch hit-testing cannot disagree.
//!
//! SVG is used because `<text y>` places the alphabetic baseline exactly at the computed
//! coordinate on every platform and font, and the whole canvas scales with CSS `font-size`
//! (the existing 22px editor / 18px history / small-screen rules keep working unchanged).
//!
//! Taps: all children are `pointer-events: none`; a single handler on the canvas converts the
//! client point into layout units through the measured element rect and hit-tests the shared
//! region tree. `AfterSymbol` goes through the application layer's `cursor_after_symbol` (the
//! documented tap-after-target rule, including structure edges); empty slots and slot
//! backgrounds map to plain insertion offsets. The handler stops propagation so the line's
//! fallback (caret to end) only fires on truly empty line area. Passive history renders have
//! no handlers at all, so taps bubble to the recall button.
//!
//! The caret is a rect from `layout.caret`; an effect keeps it scrolled into view with the
//! same `scroll_to_with_options` pattern the history uses (Nearest = no movement when already
//! visible). Caret movement never changes any layout measurement.
//!
//! The empty-editor placeholder is rendered through the same engine (`placeholder_layout`) so
//! its height and top gap are identical to a real expression's — typing the first character
//! never shifts the line vertically.

use crate::math_layout::{self, Draw, HitAction};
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

/// Top-level display entry. `editable` enables tap-to-place-caret and caret scrolling.
/// `placeholder` renders the dim empty-editor "0" through the same layout metrics.
#[component]
pub fn ExpressionDisplay(node: Notation, editable: bool, placeholder: Option<bool>) -> Element {
    let mut session = use_context::<SessionState>();
    let is_placeholder = placeholder.unwrap_or(false);
    let layout = if is_placeholder {
        math_layout::placeholder_layout()
    } else {
        math_layout::layout_notation(&node)
    };
    let mut surface = use_signal(|| None::<Rc<MountedData>>);
    let mut caret_node = use_signal(|| None::<Rc<MountedData>>);

    // Keep the caret visible while navigating tall/wide structures. Subscribes to the buffer
    // (via session.caret()) and to the caret's mount; `Nearest` scrolls only when needed.
    use_effect(move || {
        if !editable {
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
    let tap_layout = layout.clone();

    let key = "caret";
    rsx! {
        svg {
            class: "math-row math-canvas",
            "viewBox": "{view_box}",
            style: "{style}",
            onmounted: move |event| surface.set(Some(event.data())),
            onclick: move |event| {
                if !editable {
                    return;
                }
                event.stop_propagation();
                let point = event.client_coordinates();
                let mounted = (*surface.peek()).clone();
                let Some(mounted) = mounted else { return };
                let layout = tap_layout.clone();
                spawn(async move {
                    let Ok(rect) = mounted.get_client_rect().await else { return };
                    if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
                        return;
                    }
                    let x = (point.x - rect.origin.x) * layout.width / rect.size.width;
                    let y = (point.y - rect.origin.y) * layout.height() / rect.size.height;
                    match layout.hit_test(x, y) {
                        HitAction::AfterSymbol(span) => {
                            let caret = session.cursor_after_symbol(span);
                            session.set_caret(caret);
                        }
                        HitAction::Offset(offset) => session.set_cursor(offset),
                    }
                });
            },
            for (index, draw) in layout.draws.iter().enumerate() {
                DrawNode { key: "{index}", draw: draw.clone(), dim: is_placeholder }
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

/// One display-list item. The engine has already resolved every coordinate; this component
/// only projects it onto SVG. `dim` recolours glyphs for the empty-editor placeholder.
#[component]
fn DrawNode(draw: Draw, dim: bool) -> Element {
    match draw {
        Draw::Glyph(glyph) => {
            let class = if dim { "math-placeholder" } else { class_name(glyph.class) };
            let transform = format!(
                "translate({} {}) scale(1 {})",
                fmt(glyph.x_center),
                fmt(glyph.baseline),
                fmt(glyph.stretch)
            );
            rsx! {
                text {
                    class: "{class}",
                    "font-size": "{fmt(glyph.size)}",
                    "text-anchor": "middle",
                    "transform": "{transform}",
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