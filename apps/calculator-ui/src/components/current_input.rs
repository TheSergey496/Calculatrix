//! The active input line: renders the editable notation and accepts physical-keyboard input.
//! Desktop `Delete` is forward delete; `Escape` clears; letters insert variables/constants.
//! `e`/`E` use the contextual insert (exponent marker after a number, Euler elsewhere).

use crate::components::expression_display::ExpressionDisplay;
use crate::platform::HAS_PHYSICAL_KEYBOARD;
use crate::state::SessionState;
use calc_application::Notation;
use dioxus::prelude::*;

#[component]
pub fn CurrentInput() -> Element {
    let mut session = use_context::<SessionState>();
    let node = session.notation();
    let empty = session.is_empty();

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
            onkeydown: move |event| handle_key(event, session),
            div { class: "current-label",
                span { "Expression" }
            }
            div {
                class: "current-line",
                // Only fires when the tap lands on empty line area: the expression canvas
                // stops propagation, so symbol taps keep their structural caret position.
                onclick: move |_| session.end(),
                if empty {
                    // The placeholder uses the same layout metrics as a real expression, so
                    // the line's height and top gap do not change on the first keystroke.
                    ExpressionDisplay {
                        node: Notation::Row(vec![]),
                        editable: true,
                        placeholder: Some(true),
                    }
                } else {
                    ExpressionDisplay { node, editable: true }
                }
            }
        }
    }
}

fn handle_key(event: Event<KeyboardData>, mut session: SessionState) {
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