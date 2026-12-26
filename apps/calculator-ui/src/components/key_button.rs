//! Key specs and the key button. Plain keys dispatch an action on click; grouped keys add a
//! long-press overlay (handled with the keyboard surface) plus keyboard accessibility. A subtle
//! `+` marks grouped keys. All clicks respect the post-swipe suppression flag.

use crate::components::virtual_keyboard::overlay::{self, Bounds};
use crate::state::keyboard::{ActiveOverlay, Hold};
use crate::state::{KeyboardState, SessionState};
use dioxus::prelude::*;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Digit,
    Operator,
    Action,
    Accent,
    Variable,
    Future,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupOption {
    pub label: &'static str,
    pub template: &'static str,
}

impl GroupOption {
    #[must_use]
    pub const fn new(label: &'static str, template: &'static str) -> Self {
        Self { label, template }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupSpec {
    pub label: &'static str,
    pub kind: KeyKind,
    pub options: &'static [GroupOption],
}

impl GroupSpec {
    #[must_use]
    pub const fn new(label: &'static str, kind: KeyKind, options: &'static [GroupOption]) -> Self {
        Self {
            label,
            kind,
            options,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Insert(&'static str),
    InsertMath(&'static str),
    Grouped(&'static GroupSpec),
    Backspace,
    Clear,
    ToggleSign,
    Evaluate,
    DeleteForward,
    Future,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySpec {
    pub label: &'static str,
    pub kind: KeyKind,
    pub action: KeyAction,
}

impl KeySpec {
    #[must_use]
    pub const fn new(label: &'static str, kind: KeyKind, action: KeyAction) -> Self {
        Self {
            label,
            kind,
            action,
        }
    }

    #[must_use]
    pub const fn future(label: &'static str) -> Self {
        Self {
            label,
            kind: KeyKind::Future,
            action: KeyAction::Future,
        }
    }

    #[must_use]
    pub const fn grouped(spec: &'static GroupSpec) -> Self {
        Self {
            label: spec.label,
            kind: spec.kind,
            action: KeyAction::Grouped(spec),
        }
    }
}

fn key_class(kind: KeyKind) -> &'static str {
    match kind {
        KeyKind::Digit => "key key-digit",
        KeyKind::Operator => "key key-operator",
        KeyKind::Action => "key key-action",
        KeyKind::Accent => "key key-accent",
        KeyKind::Variable => "key key-variable",
        KeyKind::Future => "key key-future",
    }
}

fn dispatch(mut session: SessionState, action: KeyAction) {
    match action {
        KeyAction::Insert(text) => session.insert(text),
        KeyAction::InsertMath(text) => session.insert_template(text),
        KeyAction::Backspace => session.backspace(),
        KeyAction::Clear => session.clear(),
        KeyAction::ToggleSign => session.toggle_sign(),
        KeyAction::Evaluate => session.submit(),
        KeyAction::DeleteForward => session.delete_forward(),
        KeyAction::Grouped(_) | KeyAction::Future => {}
    }
}

#[component]
pub fn KeyGrid(specs: &'static [KeySpec]) -> Element {
    rsx! {
        div { class: "key-grid",
            for (index, spec) in specs.iter().enumerate() {
                KeyButton { key: "{index}", spec: *spec }
            }
        }
    }
}

#[component]
pub fn KeyButton(spec: KeySpec) -> Element {
    let mut keyboard = use_context::<KeyboardState>();
    let session = use_context::<SessionState>();
    let disabled = spec.action == KeyAction::Future;
    let class = key_class(spec.kind);

    if let KeyAction::Grouped(group) = spec.action {
        return rsx! { GroupedKey { spec, group } };
    }

    rsx! {
        button {
            class: "{class}",
            disabled,
            onclick: move |_| {
                if keyboard.take_suppression() {
                    return;
                }
                dispatch(session, spec.action);
            },
            "{spec.label}"
        }
    }
}

#[component]
fn GroupedKey(spec: KeySpec, group: &'static GroupSpec) -> Element {
    let mut keyboard = use_context::<KeyboardState>();
    let mut session = use_context::<SessionState>();
    let class = key_class(spec.kind);

    rsx! {
        button {
            class: "{class} is-grouped",
            onpointerdown: move |event| {
                let point = event.client_coordinates();
                let pid = event.pointer_id();
                let surface = (keyboard.surface)().unwrap_or(Bounds { x: 0.0, y: 0.0, w: 0.0, h: 0.0 });
                let anchor_x = point.x - surface.x;
                let anchor_y = point.y - surface.y;
                keyboard.hold.set(Some(Hold {
                    spec: group,
                    pointer_id: pid,
                    anchor_x,
                    anchor_y,
                    moved: false,
                }));
                spawn(async move {
                    tokio::time::sleep(Duration::from_millis(overlay::HOLD_MS)).await;
                    let Some(hold) = (keyboard.hold)() else { return };
                    if hold.pointer_id != pid || hold.moved {
                        return;
                    }
                    let surface = (keyboard.surface)()
                        .unwrap_or(Bounds { x: 0.0, y: 0.0, w: 400.0, h: 320.0 });
                    let layout = overlay::layout(hold.anchor_x, hold.anchor_y, surface, group.options.len());
                    keyboard.cancel();
                    keyboard.hold.set(None);
                    keyboard.overlay.set(Some(ActiveOverlay {
                        spec: group,
                        layout,
                        selected: Some(0),
                        pointer_id: pid,
                    }));
                });
            },
            onclick: move |_| {
                if keyboard.take_suppression() {
                    return;
                }
                if (keyboard.overlay)().is_some() {
                    return;
                }
                session.insert_template(group.options[0].template);
            },
            onkeydown: move |event| {
                grouped_keydown(event, keyboard, session, group);
            },
            span { class: "key-group-indicator", "+" }
            "{spec.label}"
        }
    }
}

/// Keyboard accessibility for grouped keys: Enter/Space inserts the primary (or commits the
/// highlighted option), Arrow keys open/cycle the overlay, Escape closes it.
fn grouped_keydown(
    event: Event<KeyboardData>,
    mut keyboard: KeyboardState,
    mut session: SessionState,
    group: &'static GroupSpec,
) {
    let key = event.key();
    let count = group.options.len();

    if key == Key::Enter || key == Key::Character(" ".to_string()) {
        event.prevent_default();
        if let Some(active) = (keyboard.overlay)() {
            if let Some(index) = active.selected {
                session.insert_template(group.options[index].template);
            }
            keyboard.overlay.set(None);
        } else {
            session.insert_template(group.options[0].template);
        }
        return;
    }

    match key {
        Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight => {
            event.prevent_default();
            let delta = if key == Key::ArrowUp || key == Key::ArrowLeft {
                -1
            } else {
                1
            };
            if let Some(mut active) = (keyboard.overlay)() {
                let current = active.selected.unwrap_or(0) as isize;
                let next = (current + delta).rem_euclid(count as isize) as usize;
                active.selected = Some(next);
                keyboard.overlay.set(Some(active));
            } else {
                let surface = (keyboard.surface)().unwrap_or(Bounds {
                    x: 0.0,
                    y: 0.0,
                    w: 400.0,
                    h: 320.0,
                });
                let layout = overlay::layout(surface.w / 2.0, surface.h / 2.0, surface, count);
                keyboard.overlay.set(Some(ActiveOverlay {
                    spec: group,
                    layout,
                    selected: Some(0),
                    pointer_id: -1,
                }));
            }
        }
        Key::Escape => {
            if (keyboard.overlay)().is_some() {
                event.prevent_default();
                keyboard.overlay.set(None);
            }
        }
        _ => {}
    }
}
