//! The active input line: renders the editable notation and accepts physical-keyboard input.
//! Desktop `Delete` is forward delete; `Escape` clears; letters insert variables/constants.
//! `e`/`E` use the contextual insert (exponent marker after a number, Euler elsewhere).
//! Arrow up/down move the caret between the visual lines of the wrapped expression.
//!
//! The line never scrolls horizontally. Two invisible probes measure the line's content width
//! and the math font's em in pixels; the shared layout engine wraps the expression to that
//! width (`layout_notation_within`). The probes re-measure on every resize (window resize,
//! orientation change, keyboard/media-query font changes), so wrapping follows the viewport
//! and the line's height grows naturally with the number of lines.

use crate::components::expression_display::ExpressionDisplay;
use crate::math_layout::{self, HitAction, VerticalDirection};
use crate::platform::HAS_PHYSICAL_KEYBOARD;
use crate::state::SessionState;
use calc_application::Notation;
use dioxus::prelude::*;

#[component]
pub fn CurrentInput() -> Element {
    let mut session = use_context::<SessionState>();
    let node = session.notation();
    let empty = session.is_empty();

    // Viewport measurement: the line's content width and the math font's pixels-per-em.
    let mut line_px = use_signal(|| None::<f64>);
    let mut em_px = use_signal(|| None::<f64>);
    let max_width_em = match (line_px(), em_px()) {
        (Some(line), Some(em)) if line > 0.0 && em > 0.0 => Some(line / em),
        _ => None,
    };

    rsx! {
        div {
            class: "current-input",
            tabindex: 0,
            onmounted: move |event| {
                let data = event.data();
                session.set_input_node(data.clone());
                if HAS_PHYSICAL_KEYBOARD {
                    spawn(async move {
                        let _ = data.set_focus(true).await;
                    });
                }
            },
            onkeydown: move |event| handle_key(event, session, max_width_em),
            div { class: "current-label",
                span { "Expression" }
            }
            div {
                class: "current-line",
                // Only fires when the tap lands on empty line area: the expression canvas
                // stops propagation, so symbol taps keep their structural caret position.
                onclick: move |_| session.end(),
                // Invisible measurement probes (zero height, no pointer events). The block
                // probe spans the line's content width (excluding any vertical scrollbar);
                // the 1em probe reports the math font's pixel size at the current UI scale.
                div {
                    class: "line-measure",
                    onmounted: move |event| {
                        let data = event.data();
                        spawn(async move {
                            if let Ok(rect) = data.get_client_rect().await {
                                set_measure(&mut line_px, rect.width());
                            }
                        });
                    },
                    onresize: move |event| {
                        if let Ok(size) = event.data().get_content_box_size() {
                            set_measure(&mut line_px, size.width);
                        }
                    },
                }
                span {
                    class: "em-measure",
                    onmounted: move |event| {
                        let data = event.data();
                        spawn(async move {
                            if let Ok(rect) = data.get_client_rect().await {
                                set_measure(&mut em_px, rect.width());
                            }
                        });
                    },
                    onresize: move |event| {
                        if let Ok(size) = event.data().get_content_box_size() {
                            set_measure(&mut em_px, size.width);
                        }
                    },
                }
                if empty {
                    // The placeholder uses the same layout metrics as a real expression, so
                    // the line's height and top gap do not change on the first keystroke.
                    ExpressionDisplay {
                        node: Notation::Row(vec![]),
                        editable: true,
                        placeholder: Some(true),
                        max_width_em: max_width_em,
                    }
                } else {
                    ExpressionDisplay { node, editable: true, max_width_em: max_width_em }
                }
            }
        }
    }
}

/// Record a measurement, ignoring non-positive/non-finite values and sub-hundredth-em jitter
/// so resize events that do not change the width never trigger a re-render or a reflow loop.
fn set_measure(signal: &mut Signal<Option<f64>>, value: f64) {
    if !value.is_finite() || value <= 0.0 {
        return;
    }
    let changed = signal.peek().is_none_or(|old| (old - value).abs() > 0.01);
    if changed {
        signal.set(Some(value));
    }
}

fn handle_key(event: Event<KeyboardData>, mut session: SessionState, max_width_em: Option<f64>) {
    match event.key() {
        Key::Backspace => {
            event.prevent_default();
            session.backspace();
        }
        Key::Delete => {
            event.prevent_default();
            session.delete_forward();
        }
        Key::Escape => {
            event.prevent_default();
            session.clear();
        }
        Key::Enter => {
            event.prevent_default();
            session.submit();
        }
        Key::ArrowLeft => {
            event.prevent_default();
            session.move_left();
        }
        Key::ArrowRight => {
            event.prevent_default();
            session.move_right();
        }
        Key::ArrowUp => {
            event.prevent_default();
            move_vertically(session, max_width_em, VerticalDirection::Up);
        }
        Key::ArrowDown => {
            event.prevent_default();
            move_vertically(session, max_width_em, VerticalDirection::Down);
        }
        Key::Home => {
            event.prevent_default();
            session.home();
        }
        Key::End => {
            event.prevent_default();
            session.end();
        }
        Key::Character(ch) => {
            if let Some(c) = ch.chars().next() {
                if c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '/' | '(' | ')' | '.') {
                    event.prevent_default();
                    session.insert(&c.to_string());
                } else if c == '^' {
                    event.prevent_default();
                    session.insert("^");
                } else if matches!(c, 'x' | 'y' | 'z' | 'k' | 'n' | 't') {
                    event.prevent_default();
                    session.insert_template(&c.to_string());
                } else if matches!(c, 'e' | 'E') {
                    event.prevent_default();
                    session.insert_e();
                } else if c == 'i' {
                    event.prevent_default();
                    session.insert_template("i");
                }
            }
        }
        _ => {}
    }
}

/// Move the caret to the visually corresponding position on the adjacent wrapped line. The
/// layout is recomputed with the same pure engine the renderer uses, so the target comes from
/// the exact rendered geometry; the resulting action resolves through the same cursor API as a
/// tap, keeping the caret on a canonical insertion position.
fn move_vertically(
    mut session: SessionState,
    max_width_em: Option<f64>,
    direction: VerticalDirection,
) {
    let node = session.notation();
    let layout = match max_width_em {
        Some(width) => math_layout::layout_notation_within(&node, width),
        None => math_layout::layout_notation(&node),
    };
    let Some(action) = math_layout::vertical_step(&layout, direction) else {
        return;
    };
    match action {
        HitAction::AfterSymbol(span) => {
            let caret = session.cursor_after_symbol(span);
            session.set_caret(caret);
        }
        HitAction::Offset(offset) => session.set_cursor(offset),
    }
}
