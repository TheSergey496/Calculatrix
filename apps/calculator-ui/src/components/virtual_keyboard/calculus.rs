//! Calculus mode: structure insertion. Live keys cover derivatives, differentials, summations,
//! products, trig (forward + inverse), powers, constants and infinity, plus a dedicated bound
//! index key. Related variants live behind long-press overlays. Five honest `Future` placeholders
//! mark clearly-later operations. Numeric entry and arithmetic use Basic (swipe down).
//!
//! Ordinary variable keys (`x`, `y`, `z`, …) are intentionally absent. The bound summation/product
//! index has its own key: a tap inserts/restores the index reference in the current context, and a
//! long-press opens a compact letter picker that renames the binder (scope-aware).
//!
//! The shared editing row is rendered by the keyboard container, not here.

use crate::components::key_button::{
    GroupOption, GroupSpec, KeyAction, KeyGrid, KeyKind, KeySpec, open_overlay_measured,
};
use crate::components::virtual_keyboard::overlay;
use crate::state::keyboard::{Gesture, Hold, OverlayPurpose};
use crate::state::{KeyboardState, SessionState};
use dioxus::prelude::*;
use std::rc::Rc;
use std::time::Duration;

const DERIVATIVES: &[GroupOption] = &[
    GroupOption::new("d/dx", "diff(x,)"),
    GroupOption::new("d\u{00b2}/dx\u{00b2}", "diff(x,2,)"),
    GroupOption::new("\u{2202}/\u{2202}x", "pdiff(x,)"),
    GroupOption::new("\u{2202}\u{00b2}/\u{2202}x\u{00b2}", "pdiff(x,2,)"),
];

const DIFFERENTIALS: &[GroupOption] = &[
    GroupOption::new("dx", "d(x)"),
    GroupOption::new("dy", "d(y)"),
    GroupOption::new("dz", "d(z)"),
    GroupOption::new("dy/dx", "d(y)/d(x)"),
];

const SUMS: &[GroupOption] = &[
    GroupOption::new("\u{2211}", "sum(k,1,,)"),
    GroupOption::new("\u{2211}\u{221e}", "sum(k,1,inf,)"),
];

const PRODUCTS: &[GroupOption] = &[
    GroupOption::new("\u{220f}", "prod(k,1,,)"),
    GroupOption::new("\u{220f}\u{221e}", "prod(k,1,inf,)"),
];

const TRIG: &[GroupOption] = &[
    GroupOption::new("sin", "sin()"),
    GroupOption::new("cos", "cos()"),
    GroupOption::new("tan", "tan()"),
    GroupOption::new("cot", "cot()"),
    GroupOption::new("sec", "sec()"),
    GroupOption::new("csc", "csc()"),
];

const INV_TRIG: &[GroupOption] = &[
    GroupOption::new("sin\u{207b}\u{00b9}", "asin()"),
    GroupOption::new("cos\u{207b}\u{00b9}", "acos()"),
    GroupOption::new("tan\u{207b}\u{00b9}", "atan()"),
    GroupOption::new("cot\u{207b}\u{00b9}", "acot()"),
    GroupOption::new("sec\u{207b}\u{00b9}", "asec()"),
    GroupOption::new("csc\u{207b}\u{00b9}", "acsc()"),
];

const POWERS: &[GroupOption] = &[
    GroupOption::new("x\u{00b2}", "^2"),
    GroupOption::new("x\u{00b3}", "^3"),
    GroupOption::new("x\u{02b8}", "^"),
];

const CONSTANTS: &[GroupOption] = &[
    GroupOption::new("\u{03c0}", "pi"),
    GroupOption::new("e", "e"),
    GroupOption::new("i", "i"),
];

/// Sensible bound-index letters. `e`, `i` and `d` are reserved (Euler, imaginary unit,
/// differential) and deliberately excluded; the rest are free variable letters.
const INDEX_LETTERS: &[GroupOption] = &[
    GroupOption::new("k", "k"),
    GroupOption::new("n", "n"),
    GroupOption::new("j", "j"),
    GroupOption::new("m", "m"),
    GroupOption::new("s", "s"),
    GroupOption::new("t", "t"),
    GroupOption::new("p", "p"),
    GroupOption::new("q", "q"),
    GroupOption::new("r", "r"),
    GroupOption::new("x", "x"),
    GroupOption::new("y", "y"),
    GroupOption::new("z", "z"),
];

const DERIVATIVE_GROUP: GroupSpec = GroupSpec::new("d/dx", KeyKind::Action, DERIVATIVES);
const DIFFERENTIAL_GROUP: GroupSpec = GroupSpec::new("dx", KeyKind::Action, DIFFERENTIALS);
const SUM_GROUP: GroupSpec = GroupSpec::new("\u{2211}", KeyKind::Action, SUMS);
const PROD_GROUP: GroupSpec = GroupSpec::new("\u{220f}", KeyKind::Action, PRODUCTS);
const TRIG_GROUP: GroupSpec = GroupSpec::new("sin", KeyKind::Action, TRIG);
const INV_TRIG_GROUP: GroupSpec = GroupSpec::new("sin\u{207b}\u{00b9}", KeyKind::Action, INV_TRIG);
const POWER_GROUP: GroupSpec = GroupSpec::new("x\u{00b2}", KeyKind::Action, POWERS);
const CONSTANT_GROUP: GroupSpec = GroupSpec::new("\u{03c0}", KeyKind::Action, CONSTANTS);
pub(crate) const INDEX_GROUP: GroupSpec = GroupSpec::new("k", KeyKind::Action, INDEX_LETTERS);

pub(crate) const KEYS: &[KeySpec] = &[
    KeySpec::grouped(&DERIVATIVE_GROUP),
    KeySpec::grouped(&DIFFERENTIAL_GROUP),
    KeySpec::grouped(&SUM_GROUP),
    KeySpec::grouped(&PROD_GROUP),
    KeySpec::new("k", KeyKind::Action, KeyAction::Index),
    KeySpec::new("\u{221e}", KeyKind::Action, KeyAction::InsertMath("inf")),
    KeySpec::grouped(&TRIG_GROUP),
    KeySpec::grouped(&INV_TRIG_GROUP),
    KeySpec::grouped(&POWER_GROUP),
    KeySpec::grouped(&CONSTANT_GROUP),
    KeySpec::future("lim"),
    KeySpec::future("\u{222b}"),
    KeySpec::future("\u{222c}"),
    KeySpec::future("\u{222e}"),
    KeySpec::future("\u{2207}"),
];

#[component]
pub fn CalculusKeys() -> Element {
    rsx! {
        div { class: "advanced-panel calculus-panel",
            KeyGrid { specs: KEYS }
        }
    }
}

/// The dedicated bound-index key. Its label is the current context's index letter. A tap inserts
/// the index reference (or restores a deleted index); a long-press opens the letter picker, which
/// renames the targeted binder. Disabled outside any summation/product context, so it never acts
/// as an ordinary variable key.
#[component]
pub(crate) fn IndexKey() -> Element {
    let mut keyboard = use_context::<KeyboardState>();
    let mut session = use_context::<SessionState>();
    let context = session.index_context();
    let letter = context.letter();
    let active = context.is_active();
    let mut node = use_signal(|| None::<Rc<MountedData>>);
    let class = if active {
        "key key-action is-grouped index-key"
    } else {
        "key key-action is-grouped index-key is-inactive"
    };

    rsx! {
        button {
            class: "{class}",
            disabled: !active,
            title: "Insert or rename the summation/product index",
            onmounted: move |event| {
                node.set(Some(event.data()));
            },
            onpointerdown: move |event| {
                if !active {
                    return;
                }
                let pid = event.pointer_id();
                keyboard.hold.set(Some(Hold { spec: &INDEX_GROUP, pointer_id: pid }));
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
                        &INDEX_GROUP,
                        (node)(),
                        pid,
                        OverlayPurpose::IndexLetter,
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
                session.insert_bound_index();
            },
            onkeydown: move |event| {
                index_keydown(event, keyboard, session, node);
            },
            span { class: "key-group-indicator", "+" }
            "{letter}"
        }
    }
}

/// Keyboard accessibility for the index key, mirroring grouped keys but committing a rename.
fn index_keydown(
    event: Event<KeyboardData>,
    mut keyboard: KeyboardState,
    mut session: SessionState,
    node: Signal<Option<Rc<MountedData>>>,
) {
    let key = event.key();
    let count = INDEX_GROUP.options.len();

    if key == Key::Enter || key == Key::Character(" ".to_string()) {
        event.prevent_default();
        if let Some(active) = (keyboard.overlay)() {
            if let Some(index) = active.selected
                && let Some(letter) = INDEX_GROUP.options[index].template.chars().next()
            {
                session.set_index_letter(letter);
            }
            keyboard.finish_overlay();
        } else {
            session.insert_bound_index();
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
                    &INDEX_GROUP,
                    (node)(),
                    -1,
                    OverlayPurpose::IndexLetter,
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
