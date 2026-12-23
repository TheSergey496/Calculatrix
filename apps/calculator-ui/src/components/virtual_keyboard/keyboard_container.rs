use crate::components::virtual_keyboard::basic::BasicKeys;
use crate::components::virtual_keyboard::calculus::CalculusKeys;
use crate::components::virtual_keyboard::cursor_bar::CursorBar;
use crate::components::virtual_keyboard::equations::EquationsKeys;
use crate::components::virtual_keyboard::gesture_handler::{
    KeyboardMode, incoming_offset, mode_for_swipe, resolve_swipe, settle_class,
};
use crate::components::virtual_keyboard::matrices::MatricesKeys;
use crate::components::virtual_keyboard::shared_row::SharedRow;
use crate::state::KeyboardState;
use dioxus::prelude::*;

/// The keyboard follows the finger. While dragging, the active panel translates with the
/// pointer and the destination panel is rendered alongside it, entering from the edge that
/// swipe pulls from. The shared editing row sits outside the animated viewport, so it stays
/// put in every mode and never duplicates during a transition. A swipe toward the active mode
/// is ignored (no movement, no incoming panel).
#[component]
pub fn VirtualKeyboard() -> Element {
    let keyboard = use_context::<KeyboardState>();
    let mode = (keyboard.mode)();
    let drag = (keyboard.drag)();
    let settle = (keyboard.settle)();

    let active_direction = drag
        .and_then(crate::state::keyboard::DragState::direction)
        .filter(|&direction| resolve_swipe(mode, direction).is_some());
    let dragging = active_direction.is_some();
    let destination = active_direction.map_or(mode, mode_for_swipe);
    let (dx, dy) = if dragging {
        drag.map_or((0.0, 0.0), |state| (state.dx, state.dy))
    } else {
        (0.0, 0.0)
    };
    let (in_x, in_y) = active_direction.map_or(("0%", "0%"), incoming_offset);
    let landing = settle.map_or("", |state| settle_class(state.direction));
    let landing_offset = settle.map_or(0.0, |state| state.offset);
    let badge = format!("{} {}", destination.glyph(), destination.label());

    let surface_style = format!("--drag-x: {dx}px; --drag-y: {dy}px;");
    let incoming_style = format!("--in-x: {in_x}; --in-y: {in_y};");
    let landing_style = format!("--settle-x: {landing_offset}px; --settle-y: {landing_offset}px;");
    let viewport_class = if dragging {
        "keyboard-viewport is-dragging"
    } else {
        "keyboard-viewport"
    };

    rsx! {
        section { class: "keyboard",
            CursorBar {}
            div {
                class: "keyboard-surface",
                style: "{surface_style}",
                onpointerdown: move |event| {
                    let point = event.client_coordinates();
                    keyboard.begin(event.pointer_id(), point.x, point.y);
                },
                onpointermove: move |event| {
                    let point = event.client_coordinates();
                    keyboard.update(event.pointer_id(), point.x, point.y);
                },
                onpointerup: move |event| {
                    let point = event.client_coordinates();
                    keyboard.end(event.pointer_id(), point.x, point.y);
                },
                onpointerleave: move |event| {
                    let point = event.client_coordinates();
                    keyboard.end(event.pointer_id(), point.x, point.y);
                },
                onpointercancel: move |_| keyboard.cancel(),
                div { class: "keyboard-body",
                    div { class: "{viewport_class}",
                        div {
                            key: "{mode.slug()}",
                            class: "keyboard-panel is-current {landing}",
                            style: "{landing_style}",
                            ModePanel { mode }
                        }
                        if dragging {
                            div {
                                key: "incoming-{destination.slug()}",
                                class: "keyboard-panel is-incoming",
                                style: "{incoming_style}",
                                ModePanel { mode: destination }
                            }
                        }
                    }
                    SharedRow {}
                }
                if dragging {
                    div { class: "drag-badge", "{badge}" }
                }
            }
        }
    }
}

#[component]
fn ModePanel(mode: KeyboardMode) -> Element {
    rsx! {
        if mode == KeyboardMode::Basic { BasicKeys {} }
        if mode == KeyboardMode::Equations { EquationsKeys {} }
        if mode == KeyboardMode::Calculus { CalculusKeys {} }
        if mode == KeyboardMode::Matrices { MatricesKeys {} }
    }
}
