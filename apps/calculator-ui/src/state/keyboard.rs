//! Keyboard navigation state: active mode, the per-pointer controlled-drag state machine, the
//! settle animation, per-gesture click suppression, and the grouped-key long-press overlay.
//! Pure signal state; gesture maths lives in `gesture_handler`, overlay geometry in `overlay`.
//!
//! One coherent interaction model owns each pointer:
//!
//! * `Idle` — no gesture in flight.
//! * `Pending` — a press that has not yet moved enough to lock an axis; may become a tap or hold.
//! * `Dragging` — the axis is locked; progress follows the finger across the whole extent.
//! * `Consumed` — an overlay owns the pointer; movement is routed to option selection.
//!
//! The move/up/cancel handlers live on the full-viewport app root (see `App`), so a drag keeps
//! receiving events while the finger crosses the keyboard boundary; leaving the surface never
//! cancels an active drag. The panel extent is re-measured on every press so finger pixels map
//! 1:1 onto progress even if the mount-time measurement was early or the viewport later resized.
//!
//! A release settles from the *current* progress to `1` (commit) or `0` (cancel). The settle is
//! completed by the track's own `transitionend`, not by a timer racing the animation: a timer
//! started in the event handler fires before the transition (which only begins on the next
//! paint) has landed, which used to snap the track a few pixels early. A fallback timer still
//! guarantees completion when no transition runs (reduced motion, or already at the target).

use crate::components::key_button::GroupSpec;
use crate::components::virtual_keyboard::gesture_handler::{
    KeyboardMode, SwipeAxis, SwipeConfig, SwipeDirection, adjacent_class, detect_swipe,
    direction_of, drag_commit, drag_progress, lock_axis, resolve_swipe, settle_progress,
    track_percent,
};
use crate::components::virtual_keyboard::overlay::{Bounds, MOVE_SLOP, OverlayLayout};
use dioxus::prelude::*;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The settle animation duration (matches the CSS transition emitted by the container).
pub const SETTLE_MS: u64 = 220;

/// Slack added to the fallback completion timer so it can never beat the real transition.
const SETTLE_FALLBACK_SLACK_MS: u64 = 160;

/// A child key's own transition must not be mistaken for the track's settle finishing.
const SETTLE_MIN_ELAPSED_MS: u64 = SETTLE_MS - 60;

/// The lifecycle of a single pointer on the keyboard surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    Idle,
    Pending {
        pointer_id: i32,
        start_x: f64,
        start_y: f64,
    },
    Dragging {
        pointer_id: i32,
        start_x: f64,
        start_y: f64,
        axis: SwipeAxis,
        direction: SwipeDirection,
        dx: f64,
        dy: f64,
    },
    Consumed {
        pointer_id: i32,
    },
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

/// A release settle: animate the track from its painted progress to `progress`, then (on commit)
/// swap mode. `started` guards against unrelated bubbling `transitionend` events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settle {
    pub direction: SwipeDirection,
    pub adjacent: KeyboardMode,
    pub commit: bool,
    pub progress: f64,
    pub started: Instant,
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
    /// The mode viewport element; re-measured on every press so the drag extent is authoritative.
    pub panel_node: Signal<Option<Rc<MountedData>>>,
    pub viewport: Signal<Bounds>,
    /// Measured mode-viewport rectangle; normalises finger pixels into drag progress.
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
            panel_node: use_signal(|| None),
            viewport: use_signal(|| Bounds {
                x: 0.0,
                y: 0.0,
                w: 360.0,
                h: 720.0,
            }),
            panel: use_signal(|| Bounds {
                x: 0.0,
                y: 0.0,
                w: 360.0,
                h: 280.0,
            }),
            generation: use_signal(|| 0u64),
        }
    }

    pub fn set_root(&mut self, node: Rc<MountedData>) {
        self.root_node.set(Some(node));
    }

    pub fn set_panel_node(&mut self, node: Rc<MountedData>) {
        self.panel_node.set(Some(node));
    }

    pub fn set_panel(&mut self, bounds: Bounds) {
        if bounds.w > 0.0 && bounds.h > 0.0 {
            self.panel.set(bounds);
        }
    }

    /// Re-measure the viewport. Called on mount and on every press: the mount-time rectangle can
    /// precede final layout (grid rows, `dvh`, safe-area insets), and a stale extent is what made
    /// vertical drags stop short of a full panel while horizontal ones looked nearly right.
    pub fn remeasure_panel(&mut self) {
        let Some(node) = (self.panel_node)() else {
            return;
        };
        let mut keyboard = *self;
        spawn(async move {
            if let Ok(rect) = node.get_client_rect().await {
                keyboard.set_panel(Bounds {
                    x: rect.origin.x,
                    y: rect.origin.y,
                    w: rect.size.width,
                    h: rect.size.height,
                });
            }
        });
    }

    fn panel_size(&self) -> (f64, f64) {
        let p = (self.panel)();
        (p.w.max(1.0), p.h.max(1.0))
    }

    /// The progress the finger currently holds the track at.
    fn live_progress(&self) -> f64 {
        let (w, h) = self.panel_size();
        match (self.gesture)() {
            Gesture::Dragging {
                axis,
                direction,
                dx,
                dy,
                ..
            } => drag_progress(axis, direction, dx, dy, (self.mode)(), w, h),
            _ => 0.0,
        }
    }

    /// A new press owns the gesture. Any in-flight settle is finalized immediately so progress
    /// never accumulates across transitions; a second finger is ignored while one is active.
    pub fn pointer_down(&mut self, pointer_id: i32, x: f64, y: f64) {
        if (self.overlay)().is_some() {
            return;
        }
        self.finalize_settle();
        if let Gesture::Pending {
            pointer_id: pid, ..
        }
        | Gesture::Dragging {
            pointer_id: pid, ..
        } = (self.gesture)()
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
        self.gesture.set(Gesture::Pending {
            pointer_id,
            start_x: x,
            start_y: y,
        });
        self.remeasure_panel();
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
                    self.gesture.set(Gesture::Dragging {
                        pointer_id,
                        start_x,
                        start_y,
                        axis,
                        direction,
                        dx,
                        dy,
                    });
                }
            }
            Gesture::Dragging {
                pointer_id: pid,
                start_x,
                start_y,
                axis,
                direction,
                ..
            } if pid == pointer_id => {
                let dx = x - start_x;
                let dy = y - start_y;
                let live = direction_of(axis, dx, dy).unwrap_or(direction);
                self.gesture.set(Gesture::Dragging {
                    pointer_id,
                    start_x,
                    start_y,
                    axis,
                    direction: live,
                    dx,
                    dy,
                });
            }
            _ => {}
        }
    }

    pub fn pointer_up(&mut self, pointer_id: i32, x: f64, y: f64) {
        self.hold.set(None);
        let config = SwipeConfig::default();
        let current = (self.mode)();
        match (self.gesture)() {
            Gesture::Pending {
                pointer_id: pid,
                start_x,
                start_y,
            } if pid == pointer_id => {
                let dx = x - start_x;
                let dy = y - start_y;
                // A fast flick may produce no intermediate move events: recognise on release.
                if let Some(direction) = detect_swipe(dx, dy, config) {
                    if let Some(destination) = resolve_swipe(current, direction) {
                        self.begin_settle(direction, destination, true, 0.0);
                    }
                    self.suppress_click.set(true);
                } else {
                    self.suppress_click.set(false);
                }
                self.gesture.set(Gesture::Idle);
            }
            Gesture::Dragging {
                pointer_id: pid,
                start_x,
                start_y,
                axis,
                direction,
                dx,
                dy,
            } if pid == pointer_id => {
                let dx = if x.is_finite() { x - start_x } else { dx };
                let dy = if y.is_finite() { y - start_y } else { dy };
                let (w, h) = self.panel_size();
                let from = drag_progress(axis, direction, dx, dy, current, w, h);
                if let Some(destination) = drag_commit(direction, dx, dy, current, config) {
                    self.begin_settle(direction, destination, true, from);
                } else if from > 0.0 {
                    if let Some(adjacent) = resolve_swipe(current, direction) {
                        self.begin_settle(direction, adjacent, false, from);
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

    /// The pointer left the app window. A pending tap is dismissed; an active drag is *kept* —
    /// the gesture still owns the pointer and cancelling here is what used to freeze a vertical
    /// swipe part-way through its travel. Release or an explicit cancel finalizes it.
    pub fn pointer_leave(&mut self, pointer_id: i32) {
        match (self.gesture)() {
            Gesture::Pending {
                pointer_id: pid, ..
            } if pid == pointer_id => {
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
        if let Gesture::Dragging { direction, .. } = (self.gesture)() {
            let from = self.live_progress();
            if from > 0.0
                && let Some(adjacent) = resolve_swipe((self.mode)(), direction)
            {
                self.begin_settle(direction, adjacent, false, from);
            }
        }
        self.gesture.set(Gesture::Idle);
        self.hold.set(None);
        self.overlay.set(None);
        self.suppress_click.set(true);
    }

    /// Animate from the painted `from` progress to the commit extent or the origin. When no
    /// distance remains the result is applied immediately — there is no zero-length transition
    /// to wait for, so the swap can never land a frame late.
    fn begin_settle(
        &mut self,
        direction: SwipeDirection,
        adjacent: KeyboardMode,
        commit: bool,
        from: f64,
    ) {
        let target = settle_progress(commit);
        if (target - from).abs() < 0.0005 {
            self.generation.set((self.generation)() + 1);
            if commit {
                self.mode.set(adjacent);
            }
            self.settle.set(None);
            return;
        }
        self.generation.set((self.generation)() + 1);
        let generation = (self.generation)();
        self.settle.set(Some(Settle {
            direction,
            adjacent,
            commit,
            progress: target,
            started: Instant::now(),
            generation,
        }));
        let mut keyboard = *self;
        spawn(async move {
            tokio::time::sleep(Duration::from_millis(SETTLE_MS + SETTLE_FALLBACK_SLACK_MS)).await;
            if (keyboard.generation)() == generation {
                keyboard.finish_settle();
            }
        });
    }

    /// The track's transform transition landed. Child keys also emit `transitionend` (background
    /// and press-scale), which bubbles through the track, so only accept it once the settle has
    /// been running for essentially its full duration.
    pub fn settle_transition_end(&mut self) {
        let Some(settle) = (self.settle)() else {
            return;
        };
        if settle.started.elapsed() >= Duration::from_millis(SETTLE_MIN_ELAPSED_MS) {
            self.finish_settle();
        }
    }

    /// Apply a finished settle: swap mode on commit, then clear the track. At full progress the
    /// adjacent panel occupies exactly the new current panel's resting rect, so resetting the
    /// transform in the same update is visually a no-op.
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
            Gesture::Dragging {
                direction,
                dx,
                dy,
                axis,
                ..
            } => {
                let (w, h) = self.panel_size();
                if drag_progress(axis, direction, dx, dy, (self.mode)(), w, h) > 0.0 {
                    resolve_swipe((self.mode)(), direction).map(|_| direction)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// The track view: `(translate_x_percent, translate_y_percent, animating, adjacent, class)`.
    /// Dragging and settling both return percentages of the track's own box, so they share one
    /// coordinate system and the handoff is continuous by construction.
    #[must_use]
    pub fn track_view(&self) -> (f64, f64, bool, Option<KeyboardMode>, Option<&'static str>) {
        if let Some(settle) = (self.settle)() {
            let (x, y) = track_percent(settle.direction, settle.progress);
            return (
                x,
                y,
                true,
                Some(settle.adjacent),
                Some(adjacent_class(settle.direction)),
            );
        }
        if let Gesture::Dragging {
            axis,
            direction,
            dx,
            dy,
            ..
        } = (self.gesture)()
        {
            let current = (self.mode)();
            let (w, h) = self.panel_size();
            let progress = drag_progress(axis, direction, dx, dy, current, w, h);
            let adjacent = resolve_swipe(current, direction);
            if adjacent.is_some() && progress > 0.0 {
                let (x, y) = track_percent(direction, progress);
                return (x, y, false, adjacent, Some(adjacent_class(direction)));
            }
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
