use crate::components::virtual_keyboard::basic::BasicKeys;
use crate::components::virtual_keyboard::calculus::CalculusKeys;
use crate::components::virtual_keyboard::cursor_bar::CursorBar;
use crate::components::virtual_keyboard::equations::EquationsKeys;
use crate::components::virtual_keyboard::gesture_handler::{KeyboardMode, mode_for_swipe};
use crate::components::virtual_keyboard::matrices::MatricesKeys;
use crate::components::virtual_keyboard::overlay::{self, Bounds};
use crate::components::virtual_keyboard::shared_row::SharedRow;
use crate::state::KeyboardState;
use crate::state::keyboard::{ActiveOverlay, SETTLE_MS};
use dioxus::prelude::*;

/// The keyboard is a physically draggable panel. While a drag is active the track translates by
/// the finger's progress and the adjacent panel is revealed progressively; on release the track
/// settles to a full extent (then swaps mode) or back to the origin. The shared editing row sits
/// outside the animated viewport, so it stays put in every mode.
///
/// The transform is expressed in **percent of the track's own box**, and the adjacent panel is
/// parked exactly one extent off-screen, so full progress lands it pixel-exactly on the current
/// panel's resting rect at any viewport size — the mode swap is then visually a no-op.
///
/// The track always declares a transform transition: `0ms` while dragging/idle (instant finger
/// tracking) and `SETTLE_MS` while settling. Keeping the property present means the settle
/// animates from the exact painted position, and its own `transitionend` completes the swap.
///
/// The drag's move/up/cancel handlers are mounted on the full-viewport app root (see `App`), so a
/// gesture keeps receiving events while the finger crosses the keyboard boundary. This surface
/// only starts the gesture. Grouped-key overlays take priority over swipe.
#[component]
pub fn VirtualKeyboard() -> Element {
    let mut keyboard = use_context::<KeyboardState>();
    let mode = (keyboard.mode)();
    let active_overlay = (keyboard.overlay)();
    let preview = keyboard.preview_direction();
    let (tx, ty, animating, adjacent, adjacent_class) = keyboard.track_view();

    let viewport_class = if preview.is_some() {
        "keyboard-viewport is-dragging"
    } else {
        "keyboard-viewport"
    };
    let settle_ms = if animating { SETTLE_MS } else { 0 };
    let track_style = format!(
        "transform: translate({tx}%, {ty}%); transition: transform {settle_ms}ms cubic-bezier(0.2, 0.8, 0.2, 1);"
    );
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
                div { class: "keyboard-body",
                    div {
                        class: "{viewport_class}",
                        onmounted: move |event| {
                            let data = event.data();
                            keyboard.set_panel_node(data.clone());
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
                        div {
                            class: "keyboard-track",
                            style: "{track_style}",
                            ontransitionend: move |_| {
                                keyboard.settle_transition_end();
                            },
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
        layout.left,
        layout.top,
        content_width,
        layout.cols,
        overlay::CELL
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
