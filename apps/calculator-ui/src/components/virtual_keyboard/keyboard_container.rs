use crate::components::virtual_keyboard::basic::BasicKeys;
use crate::components::virtual_keyboard::calculus::CalculusKeys;
use crate::components::virtual_keyboard::cursor_bar::CursorBar;
use crate::components::virtual_keyboard::equations::EquationsKeys;
use crate::components::virtual_keyboard::gesture_handler::{
    KeyboardMode, mode_for_swipe, settle_class,
};
use crate::components::virtual_keyboard::matrices::MatricesKeys;
use crate::components::virtual_keyboard::overlay;
use crate::components::virtual_keyboard::shared_row::SharedRow;
use crate::state::keyboard::ActiveOverlay;
use crate::state::{KeyboardState, SessionState};
use dioxus::prelude::*;

/// The keyboard recognises four deliberate directional gestures and performs a single discrete
/// mode transition; it is not a freely draggable surface. While a direction is locked the
/// destination badge previews the target, and on commit the new panel slides in with the settle
/// animation. The shared editing row sits outside the animated viewport, so it stays put in
/// every mode and never duplicates during a transition.
///
/// Grouped-key overlays take priority over swipe: while an overlay is open the surface routes
/// pointer move/up to option selection instead of mode navigation, so a long-press can never
/// trigger a mode change.
#[component]
pub fn VirtualKeyboard() -> Element {
    let mut keyboard = use_context::<KeyboardState>();
    let mut session = use_context::<SessionState>();
    let mode = (keyboard.mode)();
    let settle = (keyboard.settle)();
    let active_overlay = (keyboard.overlay)();
    let preview = keyboard.preview_direction();

    let landing = settle.map_or("", settle_class);
    let viewport_class = if preview.is_some() {
        "keyboard-viewport is-dragging"
    } else {
        "keyboard-viewport"
    };
    let badge = preview.map(|direction| {
        let destination = mode_for_swipe(direction);
        format!("{} {}", destination.glyph(), destination.label())
    });

    rsx! {
        section { class: "keyboard",
            CursorBar {}
            div {
                class: "keyboard-surface",
                onpointerdown: move |event| {
                    if (keyboard.overlay)().is_some() {
                        return;
                    }
                    let point = event.client_coordinates();
                    keyboard.pointer_down(event.pointer_id(), point.x, point.y);
                },
                onpointermove: move |event| {
                    let point = event.client_coordinates();
                    let pid = event.pointer_id();
                    if let Some(mut active) = (keyboard.overlay)() {
                        if active.pointer_id == pid {
                            active.selected = overlay::hit_test(active.layout, point.x, point.y);
                            keyboard.overlay.set(Some(active));
                        }
                        return;
                    }
                    keyboard.pointer_move(pid, point.x, point.y);
                },
                onpointerup: move |event| {
                    let point = event.client_coordinates();
                    let pid = event.pointer_id();
                    if let Some(active) = (keyboard.overlay)() {
                        if active.pointer_id == pid {
                            if let Some(index) = active.selected {
                                session.insert_template(active.spec.options[index].template);
                            }
                            keyboard.finish_overlay();
                        }
                        return;
                    }
                    keyboard.pointer_up(pid, point.x, point.y);
                },
                onpointerleave: move |event| {
                    keyboard.pointer_leave(event.pointer_id());
                },
                onpointercancel: move |_| {
                    keyboard.pointer_cancel();
                },
                div { class: "keyboard-body",
                    div { class: "{viewport_class}",
                        div {
                            key: "{mode.slug()}",
                            class: "keyboard-panel is-current {landing}",
                            ModePanel { mode }
                        }
                    }
                    SharedRow {}
                }
                if let Some(text) = badge {
                    div { class: "drag-badge", "{text}" }
                }
                if let Some(active) = active_overlay {
                    KeyOverlay { active }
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

/// The long-press option overlay, positioned in client coordinates with `position: fixed` so it
/// is anchored to the button, clamped to the viewport and never clipped by the keyboard.
/// Selection is driven by the surface pointer handlers; the cells are passive highlights.
#[component]
fn KeyOverlay(active: ActiveOverlay) -> Element {
    let layout = active.layout;
    let content_width = layout.cols as f64 * overlay::CELL;
    let style = format!(
        "left: {}px; top: {}px; width: {}px; grid-template-columns: repeat({}, {}px);",
        layout.left, layout.top, content_width, layout.cols, overlay::CELL
    );
    rsx! {
        div { class: "key-overlay", style: "{style}",
            for (index , option) in active.spec.options.iter().enumerate() {
                div {
                    key: "{index}",
                    class: if active.selected == Some(index) {
                        "key-overlay-option is-selected"
                    } else {
                        "key-overlay-option"
                    },
                    "{option.label}"
                }
            }
        }
    }
}