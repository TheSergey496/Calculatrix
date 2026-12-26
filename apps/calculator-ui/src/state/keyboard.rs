//! Keyboard navigation state: active mode, the per-pointer gesture state machine, the settle
//! animation, per-gesture click suppression, and the grouped-key long-press overlay. Pure
//! signal state; gesture maths lives in `gesture_handler`, overlay geometry in `overlay`.
//!
//! One coherent interaction model owns each pointer:
//!
//! * `Idle` — no gesture in flight.
//! * `Pending` — a press that has not yet moved enough to be a swipe; may still become a tap
//!   or a long-press.
//! * `Locked` — movement crossed the axis-lock threshold; the direction is frozen and the
//!   underlying press is cancelled. The destination badge is shown.
//! * `Consumed` — a deliberate swipe committed one mode transition (or an overlay opened);
//!   all further movement is ignored until the pointer finishes.
//!
//! Click suppression is reset on every pointer down, so a swipe whose click never fires (the
//! panel remounted, or the release landed elsewhere) can never swallow the *next* tap.

use crate::components::key_button::GroupSpec;
use crate::components::virtual_keyboard::gesture_handler::{
    KeyboardMode, SwipeConfig, SwipeDirection, deliberate_swipe, detect_swipe, direction_of,
    lock_axis, resolve_swipe,
};
use crate::components::virtual_keyboard::overlay::{Bounds, MOVE_SLOP, OverlayLayout};
use dioxus::prelude::*;
use std::rc::Rc;

/// The lifecycle of a single pointer on the keyboard surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    Idle,
    Pending {
        pointer_id: i32,
        start_x: f64,
        start_y: f64,
    },
    Locked {
        pointer_id: i32,
        start_x: f64,
        start_y: f64,
        direction: SwipeDirection,
    },
    Consumed {
        pointer_id: i32,
    },
}

/// A grouped key awaiting the long-press timer. Movement beyond jitter or an axis lock cancels
/// it (the gesture becomes a swipe instead).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub spec: &'static GroupSpec,
    pub pointer_id: i32,
}

/// An open long-press option overlay. `layout` is in viewport (client) coordinates so the
/// overlay can be positioned with `position: fixed` and hit-tested directly against pointer
/// client coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveOverlay {
    pub spec: &'static GroupSpec,
    pub layout: OverlayLayout,
    pub selected: Option<usize>,
    pub pointer_id: i32,
}

#[derive(Clone, Copy)]
pub struct KeyboardState {
    pub mode: Signal<KeyboardMode>,
    pub gesture: Signal<Gesture>,
    pub settle: Signal<Option<SwipeDirection>>,
    pub suppress_click: Signal<bool>,
    pub overlay: Signal<Option<ActiveOverlay>>,
    pub hold: Signal<Option<Hold>>,
    /// The app-root element, measured fresh when an overlay opens to clamp it to the viewport.
    pub root_node: Signal<Option<Rc<MountedData>>>,
    /// Last known viewport rectangle (client coordinates); refreshed on mount and on open.
    pub viewport: Signal<Bounds>,
}

impl KeyboardState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: use_signal(|| KeyboardMode::Basic),
            gesture: use_signal(|| Gesture::Idle),
            settle: use_signal(|| None),
            suppress_click: use_signal(|| false),
            overlay: use_signal(|| None),
            hold: use_signal(|| None),
            root_node: use_signal(|| None),
            viewport: use_signal(|| Bounds {
                x: 0.0,
                y: 0.0,
                w: 360.0,
                h: 720.0,
            }),
        }
    }

    pub fn set_root(&mut self, node: Rc<MountedData>) {
        self.root_node.set(Some(node));
    }

    /// A new press owns the gesture. A stale hold from a different pointer is invalidated so a
    /// late timer cannot open an overlay for an old press. Suppression is cleared so this
    /// press's click is never swallowed by a previous gesture.
    pub fn pointer_down(&mut self, pointer_id: i32, x: f64, y: f64) {
        if (self.overlay)().is_some() {
            return;
        }
        if let Some(hold) = (self.hold)()
            && hold.pointer_id != pointer_id
        {
            self.hold.set(None);
        }
        self.settle.set(None);
        self.suppress_click.set(false);
        self.gesture.set(Gesture::Pending {
            pointer_id,
            start_x: x,
            start_y: y,
        });
    }

    pub fn pointer_move(&mut self, pointer_id: i32, x: f64, y: f64) {
        match (self.gesture)() {
            Gesture::Pending {
                pointer_id: pid,
                start_x,
                start_y,
            } if pid == pointer_id => {
                let dx = x - start_x;
                let dy = y - start_y;
                if let Some(hold) = (self.hold)()
                    && hold.pointer_id == pointer_id
                    && dx.hypot(dy) > MOVE_SLOP
                {
                    self.hold.set(None);
                }
                if let Some(axis) = lock_axis(dx, dy)
                    && let Some(direction) = direction_of(axis, dx, dy)
                {
                    self.gesture.set(Gesture::Locked {
                        pointer_id,
                        start_x,
                        start_y,
                        direction,
                    });
                    self.try_commit(pointer_id, direction, dx, dy);
                }
            }
            Gesture::Locked {
                pointer_id: pid,
                start_x,
                start_y,
                direction,
            } if pid == pointer_id => {
                self.try_commit(pointer_id, direction, x - start_x, y - start_y);
            }
            _ => {}
        }
    }

    /// Commit at most one discrete transition once the locked direction is deliberate. After
    /// committing, the gesture is `Consumed` and ignores the rest of the movement.
    fn try_commit(&mut self, pointer_id: i32, direction: SwipeDirection, dx: f64, dy: f64) {
        if deliberate_swipe(direction, dx, dy, SwipeConfig::default()) {
            let current = (self.mode)();
            if let Some(destination) = resolve_swipe(current, direction) {
                self.mode.set(destination);
                self.settle.set(Some(direction));
            }
            self.gesture.set(Gesture::Consumed { pointer_id });
        }
    }

    pub fn pointer_up(&mut self, pointer_id: i32, x: f64, y: f64) {
        self.hold.set(None);
        match (self.gesture)() {
            Gesture::Pending {
                pointer_id: pid,
                start_x,
                start_y,
            } if pid == pointer_id => {
                let dx = x - start_x;
                let dy = y - start_y;
                // A fast flick may produce no intermediate move events: recognise on release.
                if let Some(direction) = detect_swipe(dx, dy, SwipeConfig::default()) {
                    let current = (self.mode)();
                    if let Some(destination) = resolve_swipe(current, direction) {
                        self.mode.set(destination);
                        self.settle.set(Some(direction));
                    }
                    self.suppress_click.set(true);
                } else {
                    self.suppress_click.set(false); // a genuine tap
                }
                self.gesture.set(Gesture::Idle);
            }
            Gesture::Locked {
                pointer_id: pid,
                start_x,
                start_y,
                direction,
            } if pid == pointer_id => {
                let dx = x - start_x;
                let dy = y - start_y;
                if deliberate_swipe(direction, dx, dy, SwipeConfig::default()) {
                    let current = (self.mode)();
                    if let Some(destination) = resolve_swipe(current, direction) {
                        self.mode.set(destination);
                        self.settle.set(Some(direction));
                    }
                }
                self.suppress_click.set(true);
                self.gesture.set(Gesture::Idle);
            }
            Gesture::Consumed { pointer_id: pid } if pid == pointer_id => {
                self.suppress_click.set(true);
                self.gesture.set(Gesture::Idle);
            }
            _ => {}
        }
    }

    /// A mouse leaving the surface ends its gesture (touch uses implicit pointer capture, so
    /// this does not fire mid-touch). A committed gesture simply finishes; an uncommitted one
    /// is cancelled and its press suppressed.
    pub fn pointer_leave(&mut self, pointer_id: i32) {
        match (self.gesture)() {
            Gesture::Pending { pointer_id: pid, .. } | Gesture::Locked { pointer_id: pid, .. }
            if pid == pointer_id =>
                {
                    self.hold.set(None);
                    self.suppress_click.set(true);
                    self.gesture.set(Gesture::Idle);
                }
            Gesture::Consumed { pointer_id: pid } if pid == pointer_id => {
                self.gesture.set(Gesture::Idle);
            }
            _ => {}
        }
    }

    pub fn pointer_cancel(&mut self) {
        self.gesture.set(Gesture::Idle);
        self.hold.set(None);
        self.overlay.set(None);
        self.suppress_click.set(true);
    }

    /// Open the long-press overlay; the pointer is consumed so it can never also swipe.
    pub fn open_overlay(&mut self, active: ActiveOverlay) {
        let pointer_id = active.pointer_id;
        self.hold.set(None);
        self.overlay.set(Some(active));
        self.gesture.set(Gesture::Consumed { pointer_id });
        self.settle.set(None);
    }

    /// Close the overlay after a selection (or cancellation). The grouped key's click must not
    /// also insert its default, so suppression is armed.
    pub fn finish_overlay(&mut self) {
        self.overlay.set(None);
        self.hold.set(None);
        self.gesture.set(Gesture::Idle);
        self.suppress_click.set(true);
    }

    /// The destination to preview while a direction is locked but not yet committed.
    #[must_use]
    pub fn preview_direction(&self) -> Option<SwipeDirection> {
        match (self.gesture)() {
            Gesture::Locked { direction, .. } => Some(direction),
            _ => None,
        }
    }

    /// Consume the post-gesture suppression flag (returns whether this click should be ignored).
    pub fn take_suppression(&mut self) -> bool {
        let value = (self.suppress_click)();
        self.suppress_click.set(false);
        value
    }
}

impl Default for KeyboardState {
    fn default() -> Self {
        Self::new()
    }
}