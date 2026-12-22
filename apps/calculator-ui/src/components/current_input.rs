use crate::components::expression_display::ExpressionDisplay;
use crate::platform::HAS_PHYSICAL_KEYBOARD;
use crate::state::SessionState;
use dioxus::prelude::*;

#[component]
pub fn CurrentInput() -> Element {
    let mut session = use_context::<SessionState>();
    let (text, cursor) = {
        let buffer = session.buffer.read();
        (buffer.text().to_string(), buffer.cursor())
    };
    let error_text = (session.error)().unwrap_or_default();
    let has_error = !error_text.is_empty();
    let is_empty = text.is_empty();
    let notation = calc_application::editable_notation(&text, cursor);
    let length = text.len();

    rsx! {
        div {
            class: "current-input",
            tabindex: 0,
            onmounted: move |event| {
                let node = event.data();
                session.input_node.set(Some(node.clone()));
                if HAS_PHYSICAL_KEYBOARD {
                    spawn(async move {
                        let _ = node.set_focus(true).await;
                    });
                }
            },
            onkeydown: move |event| handle_key(&event, session),
            div { class: "current-label",
                span { "Expression" }
                span { class: "current-precision", "round to {session.precision.decimals()} dp" }
            }
            div {
                class: "current-line",
                onclick: move |_| session.set_cursor(length),
                if is_empty {
                    span { class: "current-placeholder", "0" }
                    span { class: "caret" }
                } else {
                    ExpressionDisplay { notation, editable: true }
                }
            }
            if has_error {
                div { class: "current-error", role: "alert", "{error_text}" }
            }
        }
    }
}

/// Physical keyboard. Arrow keys move the caret; mode switching is by dragging the keypad.
fn handle_key(event: &Event<KeyboardData>, session: SessionState) {
    let mut handled = true;
    match event.key() {
        Key::Character(text) => match text.as_str() {
            "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "+" | "-" | "*" | "/"
            | "(" | ")" => session.insert(&text),
            "." | "," => session.insert("."),
            "=" => session.evaluate(),
            _ => handled = false,
        },
        Key::Enter => session.evaluate(),
        Key::Backspace => session.backspace(),
        Key::Delete | Key::Escape => session.clear(),
        Key::ArrowLeft => session.move_left(),
        Key::ArrowRight => session.move_right(),
        Key::Home => session.home(),
        Key::End => session.end(),
        _ => handled = false,
    }
    if handled {
        event.prevent_default();
    }
}
