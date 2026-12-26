//! Cursor controls, living in the strip above the keyboard. Outside the swipe surface, so
//! pressing them can never be mistaken for a gesture. No label or position counter.
//!
//! When the caret is inside a summation/product body, a contextual key offers that structure's
//! bound index variable for insertion into the body. It appears only while relevant, so it
//! costs no permanent keyboard space, and it inserts a reference to the existing bound index
//! (the innermost scope), not an unrelated variable.

use crate::state::SessionState;
use dioxus::prelude::*;

#[component]
pub fn CursorBar() -> Element {
    let mut session = use_context::<SessionState>();
    let at_start = session.at_start();
    let at_end = session.at_end();
    let index = session.bound_index();

    rsx! {
        div { class: "cursor-bar",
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
            if let Some(name) = index {
                button {
                    class: "cursor-key cursor-index-key",
                    title: "Insert the summation/product index into the body",
                    onclick: move |_| session.insert_bound_index(),
                    "{name}"
                }
            }
        }
    }
}