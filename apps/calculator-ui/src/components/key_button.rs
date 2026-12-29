//! Key specs and the key button. Plain keys dispatch an action on click; grouped keys add a
//! long-press overlay (anchored to the measured button rectangle) plus keyboard accessibility.
//! A subtle `+` marks grouped keys. All clicks respect the per-gesture suppression flag.

use crate::components::virtual_keyboard::overlay::{self, Bounds};
use crate::state::keyboard::{ActiveOverlay, Gesture, Hold, OverlayPurpose};
use crate::state::{KeyboardState, SessionState};
use dioxus::prelude::*;
use std::rc::Rc;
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
    InsertE,
    Grouped(&'static GroupSpec),
    /// The dedicated bound-index key (rendered by `calculus::IndexKey`).
    Index,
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
        KeyAction::InsertE => session.insert_e(),
        KeyAction::Backspace => session.backspace(),
        KeyAction::Clear => session.clear(),
        KeyAction::ToggleSign => session.toggle_sign(),
        KeyAction::Evaluate => session.submit(),
        KeyAction::DeleteForward => session.delete_forward(),
        KeyAction::Grouped(_) | KeyAction::Index | KeyAction::Future => {}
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
    if spec.action == KeyAction::Index {
        return rsx! { crate::components::virtual_keyboard::calculus::IndexKey {} };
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
    let mut node = use_signal(|| None::<Rc<MountedData>>);
    let class = key_class(spec.kind);

    rsx! {
        button {
            class: "{class} is-grouped",
            onmounted: move |event| {
                node.set(Some(event.data()));
            },
            onpointerdown: move |event| {
                let pid = event.pointer_id();
                keyboard.hold.set(Some(Hold { spec: group, pointer_id: pid }));
                spawn(async move {
                    tokio::time::sleep(Duration::from_millis(overlay::HOLD_MS)).await;
                    let Some(hold) = (keyboard.hold)() else { return };
                    if hold.pointer_id != pid {
                        return;
                    }
                    if !matches!(
                        (keyboard.gesture)(),
                        Gesture::Pending { pointer_id, .. } if pointer_id == pid
                    ) {
                        return;
                    }
                    open_overlay_measured(
                        keyboard,
                        group,
                        (node)(),
                        pid,
                        OverlayPurpose::InsertTemplate,
                    )
                    .await;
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
                grouped_keydown(event, keyboard, session, group, node);
            },
            span { class: "key-group-indicator", "+" }
            "{spec.label}"
        }
    }
}

/// Measure the viewport fresh (falling back to the last known rectangle).
async fn measure_viewport(mut keyboard: KeyboardState) -> Bounds {
    if let Some(root) = (keyboard.root_node)()
        && let Ok(rect) = root.get_client_rect().await
    {
        let viewport = Bounds {
            x: rect.origin.x,
            y: rect.origin.y,
            w: rect.size.width,
            h: rect.size.height,
        };
        keyboard.viewport.set(viewport);
        return viewport;
    }
    (keyboard.viewport)()
}

/// A conservative anchor used only if the button rectangle cannot be measured.
fn fallback_button(viewport: Bounds) -> Bounds {
    Bounds {
        x: viewport.x + viewport.w / 2.0 - overlay::CELL / 2.0,
        y: viewport.y + viewport.h * 0.7,
        w: overlay::CELL,
        h: overlay::CELL,
    }
}

/// Measure the button and viewport, then open the overlay anchored to the button. Shared by the
/// grouped keys and the dedicated index key.
pub(crate) async fn open_overlay_measured(
    mut keyboard: KeyboardState,
    group: &'static GroupSpec,
    node: Option<Rc<MountedData>>,
    pointer_id: i32,
    purpose: OverlayPurpose,
) {
    let viewport = measure_viewport(keyboard).await;
    let button = if let Some(data) = node
        && let Ok(rect) = data.get_client_rect().await
    {
        Bounds {
            x: rect.origin.x,
            y: rect.origin.y,
            w: rect.size.width,
            h: rect.size.height,
        }
    } else {
        fallback_button(viewport)
    };
    let layout = overlay::layout(button, viewport, group.options.len());
    keyboard.open_overlay(ActiveOverlay {
        spec: group,
        layout,
        selected: Some(0),
        pointer_id,
        purpose,
    });
}

/// Keyboard accessibility for grouped keys.
fn grouped_keydown(
    event: Event<KeyboardData>,
    mut keyboard: KeyboardState,
    mut session: SessionState,
    group: &'static GroupSpec,
    node: Signal<Option<Rc<MountedData>>>,
) {
    let key = event.key();
    let count = group.options.len();

    if key == Key::Enter || key == Key::Character(" ".to_string()) {
        event.prevent_default();
        if let Some(active) = (keyboard.overlay)() {
            if let Some(index) = active.selected {
                session.insert_template(group.options[index].template);
            }
            keyboard.finish_overlay();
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
                spawn(open_overlay_measured(
                    keyboard,
                    group,
                    (node)(),
                    -1,
                    OverlayPurpose::InsertTemplate,
                ));
            }
        }
        Key::Escape => {
            if (keyboard.overlay)().is_some() {
                event.prevent_default();
                keyboard.finish_overlay();
            }
        }
        _ => {}
    }
}
