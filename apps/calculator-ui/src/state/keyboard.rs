//! Keyboard navigation state: active mode, the per-pointer controlled-drag state machine, the
//! settle animation, per-gesture click suppression, and the grouped-key long-press overlay.
//! Pure signal state; gesture maths lives in `gesture_handler`, overlay geometry in `overlay`.
//!
//! One coherent interaction model owns each pointer:
//!
//! * `Idle` — no gesture in flight.
//! * `Pending` — a press that has not yet moved enough to lock an axis; may become a tap or hold.
//! * `Dragging` — the axis is locked; the live displacement translates the panel track. The
//!   direction follows the sign of the displacement, so reversing the finger reverses the panel.
//! * `Consumed` — an overlay owns the pointer; movement is routed to option selection.
//!
//! On release the drag either commits (a `Settle` animates the remaining distance, then swaps
//! mode) or cancels (a `Settle` animates back to the exact origin). A generation counter
//! invalidates stale settle timers when a new press interrupts.

use crate::components::key_button::GroupSpec;
use crate::components::virtual_keyboard::gesture_handler::{
    KeyboardMode, SwipeAxis, SwipeConfig, SwipeDirection, adjacent_class, detect_swipe,
    direction_of, drag_commit, drag_translation, lock_axis, resolve_swipe, settle_translation,
};
use crate::components::virtual_keyboard::overlay::{Bounds, MOVE_SLOP, OverlayLayout};
use dioxus::prelude::*;
use std::rc::Rc;
use std::time::Duration;

/// The settle animation duration (matches the CSS transition).
const SETTLE_MS: u64 = 220;

/// The lifecycle of a single pointer on the keyboard surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    Idle,
    Pending { pointer_id: i32, start_x: f64, start_y: f64 },
    Dragging {
        pointer_id: i32,
        start_x: f64,
        start_y: f64,
        axis: SwipeAxis,
        direction: SwipeDirection,
        dx: f64,
        dy: f64,
    },
    Consumed { pointer_id: i32 },
}

/// A grouped key awaiting the long-press timer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub spec: &'static GroupSpec,
    pub pointer_id: i32,
}

/// What selecting an overlay option does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayPurpose {
    /// Insert the option's template into the expression.
    InsertTemplate,
    /// Change the bound index letter to the option's letter.
    IndexLetter,
}

/// An open long-press option overlay, positioned in client coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveOverlay {
    pub spec: &'static GroupSpec,
    pub layout: OverlayLayout,
    pub selected: Option<usize>,
    pub pointer_id: i32,
    pub purpose: OverlayPurpose,
}

/// A release settle: animate the track to `target`, then (on commit) swap mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settle {
    pub direction: SwipeDirection,
    pub adjacent: KeyboardMode,
    pub commit: bool,
    pub target_x: f64,
    pub target_y: f64,
    pub generation: u64,
}

#[derive(Clone, Copy)]
pub struct KeyboardState {
    pub mode: Signal<KeyboardMode>,
    pub gesture: Signal<Gesture>,
    pub settle: Signal<Option<Settle>>,
    pub suppress_click: Signal<bool>,
    pub overlay: Signal<Option<ActiveOverlay>>,
    pub hold: Signal<Option<Hold>>,
    pub root_node: Signal<Option<Rc<MountedData>>>,
    pub viewport: Signal<Bounds>,
    /// Measured mode-viewport rectangle; the drag extent and settle targets use its size.
    pub panel: Signal<Bounds>,
    generation: Signal<u64>,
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
            viewport: use_signal(|| Bounds { x: 0.0, y: 0.0, w: 360.0, h: 720.0 }),
            panel: use_signal(|| Bounds { x: 0.0, y: 0.0, w: 360.0, h: 280.0 }),
            generation: use_signal(|| 0u64),
        }
    }

    pub fn set_root(&mut self, node: Rc<MountedData>) {
        self.root_node.set(Some(node));
    }

    pub fn set_panel(&mut self, bounds: Bounds) {
        self.panel.set(bounds);
    }

    fn panel_size(&self) -> (f64, f64) {
        let p = (self.panel)();
        (p.w.max(1.0), p.h.max(1.0))
    }

    /// A new press owns the gesture. Any in-flight settle is finalized immediately so offsets
    /// never accumulate across transitions; a second finger is ignored while one is active.
    pub fn pointer_down(&mut self, pointer_id: i32, x: f64, y: f64) {
        if (self.overlay)().is_some() {
            return;
        }
        self.finalize_settle();
        if let Gesture::Pending { pointer_id: pid, .. } | Gesture::Dragging { pointer_id: pid, .. } = (self.gesture)()
            && pid != pointer_id
        {
            return;
        }
        if let Some(hold) = (self.hold)()
            && hold.pointer_id != pointer_id
        {
            self.hold.set(None);
        }
        self.suppress_click.set(false);
        self.gesture.set(Gesture::Pending { pointer_id, start_x: x, start_y: y });
    }

    pub fn pointer_move(&mut self, pointer_id: i32, x: f64, y: f64) {
        match (self.gesture)() {
            Gesture::Pending { pointer_id: pid, start_x, start_y } if pid == pointer_id => {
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
                    self.gesture.set(Gesture::Dragging {
                        pointer_id, start_x, start_y, axis, direction, dx, dy,
                    });
                }
            }
            Gesture::Dragging { pointer_id: pid, start_x, start_y, axis, direction, .. }
            if pid == pointer_id =>
                {
                    let dx = x - start_x;
                    let dy = y - start_y;
                    let live = direction_of(axis, dx, dy).unwrap_or(direction);
                    self.gesture.set(Gesture::Dragging {
                        pointer_id, start_x, start_y, axis, direction: live, dx, dy,
                    });
                }
            _ => {}
        }
    }

    pub fn pointer_up(&mut self, pointer_id: i32, x: f64, y: f64) {
        self.hold.set(None);
        let config = SwipeConfig::default();
        let current = (self.mode)();
        let (w, h) = self.panel_size();
        match (self.gesture)() {
            Gesture::Pending { pointer_id: pid, start_x, start_y } if pid == pointer_id => {
                let dx = x - start_x;
                let dy = y - start_y;
                // A fast flick may produce no intermediate move events: recognise on release.
                if let Some(direction) = detect_swipe(dx, dy, config) {
                    if let Some(destination) = resolve_swipe(current, direction) {
                        self.begin_settle(direction, destination, true);
                    }
                    self.suppress_click.set(true);
                } else {
                    self.suppress_click.set(false);
                }
                self.gesture.set(Gesture::Idle);
            }
            Gesture::Dragging { pointer_id: pid, start_x, start_y, axis, direction, dx, dy }
            if pid == pointer_id =>
                {
                    let dx = if x.is_finite() { x - start_x } else { dx };
                    let dy = if y.is_finite() { y - start_y } else { dy };
                    let (from_x, from_y) = drag_translation(axis, direction, dx, dy, current, w, h);
                    if let Some(destination) = drag_commit(direction, dx, dy, current, config) {
                        self.begin_settle(direction, destination, true);
                    } else if from_x != 0.0 || from_y != 0.0 {
                        if let Some(adjacent) = resolve_swipe(current, direction) {
                            self.begin_settle(direction, adjacent, false);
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

    /// A mouse leaving the surface (or lost capture) cancels the drag back to the origin.
    pub fn pointer_leave(&mut self, pointer_id: i32) {
        match (self.gesture)() {
            Gesture::Pending { pointer_id: pid, .. } if pid == pointer_id => {
                self.hold.set(None);
                self.suppress_click.set(true);
                self.gesture.set(Gesture::Idle);
            }
            Gesture::Dragging { pointer_id: pid, axis, direction, dx, dy, .. } if pid == pointer_id => {
                self.hold.set(None);
                let current = (self.mode)();
                let (w, h) = self.panel_size();
                let (from_x, from_y) = drag_translation(axis, direction, dx, dy, current, w, h);
                if (from_x != 0.0 || from_y != 0.0)
                    && let Some(adjacent) = resolve_swipe(current, direction)
                {
                    self.begin_settle(direction, adjacent, false);
                }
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
        if let Gesture::Dragging { axis, direction, dx, dy, .. } = (self.gesture)() {
            let current = (self.mode)();
            let (w, h) = self.panel_size();
            let (from_x, from_y) = drag_translation(axis, direction, dx, dy, current, w, h);
            if (from_x != 0.0 || from_y != 0.0)
                && let Some(adjacent) = resolve_swipe(current, direction)
            {
                self.begin_settle(direction, adjacent, false);
            }
        }
        self.gesture.set(Gesture::Idle);
        self.hold.set(None);
        self.overlay.set(None);
        self.suppress_click.set(true);
    }

    /// Start a settle animation toward the commit extent (or back to the origin).
    fn begin_settle(&mut self, direction: SwipeDirection, adjacent: KeyboardMode, commit: bool) {
        let (w, h) = self.panel_size();
        let (target_x, target_y) = settle_translation(direction, w, h, commit);
        self.generation.set((self.generation)() + 1);
        let generation = (self.generation)();
        self.settle.set(Some(Settle { direction, adjacent, commit, target_x, target_y, generation }));
        let mut keyboard = *self;
        spawn(async move {
            tokio::time::sleep(Duration::from_millis(SETTLE_MS)).await;
            if (keyboard.generation)() == generation {
                keyboard.finish_settle();
            }
        });
    }

    /// Apply a finished settle: swap mode on commit, then clear the track.
    fn finish_settle(&mut self) {
        if let Some(settle) = (self.settle)() {
            if settle.commit {
                self.mode.set(settle.adjacent);
            }
            self.settle.set(None);
        }
    }

    /// Immediately finalize an in-flight settle (a new press interrupted it).
    fn finalize_settle(&mut self) {
        if (self.settle)().is_some() {
            self.generation.set((self.generation)() + 1);
            self.finish_settle();
        }
    }

    /// Open the long-press overlay; the pointer is consumed so it can never also swipe.
    pub fn open_overlay(&mut self, active: ActiveOverlay) {
        let pointer_id = active.pointer_id;
        self.hold.set(None);
        self.overlay.set(Some(active));
        self.gesture.set(Gesture::Consumed { pointer_id });
        self.settle.set(None);
    }

    /// Close the overlay after a selection (or cancellation).
    pub fn finish_overlay(&mut self) {
        self.overlay.set(None);
        self.hold.set(None);
        self.gesture.set(Gesture::Idle);
        self.suppress_click.set(true);
    }

    /// The destination to preview while dragging (badge), if the drag is effective.
    #[must_use]
    pub fn preview_direction(&self) -> Option<SwipeDirection> {
        match (self.gesture)() {
            Gesture::Dragging { direction, .. } => {
                resolve_swipe((self.mode)(), direction).map(|_| direction)
            }
            _ => None,
        }
    }

    /// The track view: `(translate_x, translate_y, animating, adjacent_mode, adjacent_class)`.
    #[must_use]
    pub fn track_view(&self) -> (f64, f64, bool, Option<KeyboardMode>, Option<&'static str>) {
        let current = (self.mode)();
        let (w, h) = self.panel_size();
        if let Some(settle) = (self.settle)() {
            return (
                settle.target_x,
                settle.target_y,
                true,
                Some(settle.adjacent),
                Some(adjacent_class(settle.direction)),
            );
        }
        if let Gesture::Dragging { axis, direction, dx, dy, .. } = (self.gesture)() {
            let (tx, ty) = drag_translation(axis, direction, dx, dy, current, w, h);
            let adjacent = resolve_swipe(current, direction);
            let class = adjacent.map(|_| adjacent_class(direction));
            return (tx, ty, false, adjacent, class);
        }
        (0.0, 0.0, false, None, None)
    }

    /// Consume the post-gesture suppression flag.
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