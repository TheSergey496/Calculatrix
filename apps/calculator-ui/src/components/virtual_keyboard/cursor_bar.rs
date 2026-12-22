//! Cursor controls, living in the strip above the keyboard. Outside the swipe surface, so
//! pressing them can never be mistaken for a gesture.

use crate::state::SessionState;
use dioxus::prelude::*;

#[component]
pub fn CursorBar() -> Element {
    let session = use_context::<SessionState>();
    let (cursor, length) = {
        let buffer = session.buffer.read();
        (buffer.cursor(), buffer.text().len())
    };
    let at_start = cursor == 0;
    let at_end = cursor >= length;

    rsx! {
        div { class: "cursor-bar",
            span { class: "cursor-bar-label", "Cursor" }
            div { class: "cursor-keys",
                button {
                    class: "cursor-key",
                    disabled: at_start,
                    title: "Start of expression",
                    onclick: move |_| session.home(),
                    "\u{21e4}"
                }
                button {
                    class: "cursor-key",
                    disabled: at_start,
                    title: "Move cursor left",
                    onclick: move |_| session.move_left(),
                    "\u{25c0}"
                }
                button {
                    class: "cursor-key",
                    disabled: at_end,
                    title: "Move cursor right",
                    onclick: move |_| session.move_right(),
                    "\u{25b6}"
                }
                button {
                    class: "cursor-key",
                    disabled: at_end,
                    title: "End of expression",
                    onclick: move |_| session.end(),
                    "\u{21e5}"
                }
            }
            span { class: "cursor-pos", "{cursor}\u{2009}/\u{2009}{length}" }
            span { class: "cursor-hint", "drag the keypad to change mode" }
        }
    }
}
