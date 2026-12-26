//! The active input line: renders the editable notation and accepts physical-keyboard input.
//! Desktop `Delete` is forward delete; `Escape` clears; letters insert variables/constants.

use crate::components::expression_display::ExpressionDisplay;
use crate::state::SessionState;
use dioxus::prelude::*;

#[component]
pub fn CurrentInput() -> Element {
    let session = use_context::<SessionState>();
    let node = session.notation();
    let empty = session.is_empty();

    rsx! {
        div {
            class: "current-input",
            tabindex: 0,
            onkeydown: move |event| handle_key(event, session),
            if empty {
                span { class: "current-input-placeholder", "0" }
            }
            ExpressionDisplay { node, editable: true }
        }
    }
}

fn handle_key(event: Event<KeyboardData>, mut session: SessionState) {
    match event.key() {
        Key::Backspace => { event.prevent_default(); session.backspace(); }
        Key::Delete => { event.prevent_default(); session.delete_forward(); }
        Key::Escape => { event.prevent_default(); session.clear(); }
        Key::Enter => { event.prevent_default(); session.submit(); }
        Key::ArrowLeft => { event.prevent_default(); session.move_left(); }
        Key::ArrowRight => { event.prevent_default(); session.move_right(); }
        Key::Home => { event.prevent_default(); session.home(); }
        Key::End => { event.prevent_default(); session.end(); }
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
                } else if c == 'e' {
                    event.prevent_default();
                    session.insert_template("e");
                } else if c == 'i' {
                    event.prevent_default();
                    session.insert_template("i");
                }
            }
        }
        _ => {}
    }
}