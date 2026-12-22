use crate::components::expression_display::ExpressionDisplay;
use crate::platform::HAS_PHYSICAL_KEYBOARD;
use crate::state::SessionState;
use dioxus::prelude::*;

#[component]
pub fn CurrentInput() -> Element {
    let session = use_context::<SessionState>();
    let text = session.buffer.read().text().to_string();
    let error_text = (session.error)().unwrap_or_default();
    let has_error = !error_text.is_empty();
    let is_empty = text.is_empty();
    let tokens = calc_application::display_tokens(&text);

    rsx! {
        div {
            class: "current-input",
            tabindex: 0,
            onmounted: move |event| {
                if HAS_PHYSICAL_KEYBOARD {
                    let node = event.data();
                    spawn(async move {
                        let _ = node.set_focus(true).await;
                    });
                }
            },
            onkeydown: move |event| handle_key(&event, session),
            div { class: "current-label", "Expression" }
            div { class: "current-line",
                if is_empty {
                    span { class: "current-placeholder", "0" }
                } else {
                    ExpressionDisplay { tokens }
                }
                span { class: "caret" }
            }
            if has_error {
                div { class: "current-error", role: "alert", "{error_text}" }
            }
        }
    }
}

/// Physical keyboard support. `prevent_default` on handled keys also stops Enter from
/// re-activating whichever virtual button last had focus.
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
        _ => handled = false,
    }
    if handled {
        event.prevent_default();
    }
}
