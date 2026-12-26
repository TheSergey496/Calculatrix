use crate::components::virtual_keyboard::basic::BasicKeys;
use crate::components::virtual_keyboard::calculus::CalculusKeys;
use crate::components::virtual_keyboard::cursor_bar::CursorBar;
use crate::components::virtual_keyboard::equations::EquationsKeys;
use crate::components::virtual_keyboard::gesture_handler::{KeyboardMode, mode_for_swipe};
use crate::components::virtual_keyboard::matrices::MatricesKeys;
use crate::components::virtual_keyboard::overlay::{self, Bounds};
use crate::components::virtual_keyboard::shared_row::SharedRow;
use crate::state::keyboard::{ActiveOverlay, OverlayPurpose};
use crate::state::{KeyboardState, SessionState};
use dioxus::prelude::*;

/// The keyboard is a physically draggable panel. While a drag is active the track translates by
/// the actual finger displacement and the adjacent panel is revealed progressively; on release
/// the track settles to the commit extent (then swaps mode) or back to the origin. The shared
/// editing row sits outside the animated viewport, so it stays put in every mode.
///
/// Grouped-key overlays take priority over swipe: while an overlay is open the surface routes
/// pointer move/up to option selection instead of mode navigation.
#[component]
pub fn VirtualKeyboard() -> Element {
    let mut keyboard = use_context::<KeyboardState>();
    let mut session = use_context::<SessionState>();
    let mode = (keyboard.mode)();
    let active_overlay = (keyboard.overlay)();
    let preview = keyboard.preview_direction();
    let (tx, ty, animating, adjacent, adjacent_class) = keyboard.track_view();

    let viewport_class = if preview.is_some() {
        "keyboard-viewport is-dragging"
    } else {
        "keyboard-viewport"
    };
    let transition = if animating {
        " transition: transform 220ms cubic-bezier(0.2, 0.8, 0.2, 1);"
    } else {
        ""
    };
    let track_style = format!("transform: translate({tx}px, {ty}px);{transition}");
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
                                let option = active.spec.options[index];
                                match active.purpose {
                                    OverlayPurpose::InsertTemplate => {
                                        session.insert_template(option.template);
                                    }
                                    OverlayPurpose::IndexLetter => {
                                        if let Some(letter) = option.template.chars().next() {
                                            session.set_index_letter(letter);
                                        }
                                    }
                                }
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
                    div {
                        class: "{viewport_class}",
                        onmounted: move |event| {
                            let data = event.data();
                            spawn(async move {
                                if let Ok(rect) = data.get_client_rect().await {
                                    keyboard.set_panel(Bounds {
                                        x: rect.origin.x,
                                        y: rect.origin.y,
                                        w: rect.size.width,
                                        h: rect.size.height,
                                    });
                                }
                            });
                        },
                        div { class: "keyboard-track", style: "{track_style}",
                            div { class: "keyboard-panel is-current",
                                ModePanel { mode }
                            }
                            if let Some(adjacent) = adjacent {
                                div {
                                    class: "keyboard-panel is-adjacent {adjacent_class.unwrap_or(\"\")}",
                                    ModePanel { mode: adjacent }
                                }
                            }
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

/// The long-press option overlay, positioned in client coordinates with `position: fixed`.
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