//! Keyboard navigation state: active mode, live drag, settle animation, post-swipe click
//! suppression, and the grouped-key long-press overlay. Pure signal state; gesture maths lives
//! in `gesture_handler`, overlay geometry in `overlay`.

use crate::components::key_button::GroupSpec;
use crate::components::virtual_keyboard::gesture_handler::{
    KeyboardMode, SwipeAxis, SwipeConfig, SwipeDirection, detect_swipe, direction_of, lock_axis,
    resolve_swipe,
};
use crate::components::virtual_keyboard::overlay::{Bounds, MOVE_SLOP, OverlayLayout};
use dioxus::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragState {
    pub pointer_id: i32,
    pub start_x: f64,
    pub start_y: f64,
    pub dx: f64,
    pub dy: f64,
    pub axis: Option<SwipeAxis>,
}

impl DragState {
    #[must_use]
    pub fn direction(self) -> Option<SwipeDirection> {
        self.axis
            .and_then(|axis| direction_of(axis, self.dx, self.dy))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettleState {
    pub direction: SwipeDirection,
    pub offset: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveOverlay {
    pub spec: &'static GroupSpec,
    pub layout: OverlayLayout,
    pub selected: Option<usize>,
    pub pointer_id: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub spec: &'static GroupSpec,
    pub pointer_id: i32,
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub moved: bool,
}

#[derive(Clone, Copy)]
pub struct KeyboardState {
    pub mode: Signal<KeyboardMode>,
    pub drag: Signal<Option<DragState>>,
    pub settle: Signal<Option<SettleState>>,
    pub suppress_click: Signal<bool>,
    pub overlay: Signal<Option<ActiveOverlay>>,
    pub hold: Signal<Option<Hold>>,
    pub surface: Signal<Option<Bounds>>,
}

impl KeyboardState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: use_signal(|| KeyboardMode::Basic),
            drag: use_signal(|| None),
            settle: use_signal(|| None),
            suppress_click: use_signal(|| false),
            overlay: use_signal(|| None),
            hold: use_signal(|| None),
            surface: use_signal(|| None),
        }
    }

    pub fn begin(&mut self, pointer_id: i32, x: f64, y: f64) {
        if (self.overlay)().is_some() {
            return;
        }
        self.settle.set(None);
        self.drag.set(Some(DragState {
            pointer_id,
            start_x: x,
            start_y: y,
            dx: 0.0,
            dy: 0.0,
            axis: None,
        }));
    }

    pub fn update(&mut self, pointer_id: i32, x: f64, y: f64) {
        if (self.overlay)().is_some() {
            return;
        }
        // A pending hold that travels beyond jitter is a swipe, not a long-press.
        if let Some(hold) = (self.hold)() {
            if hold.pointer_id == pointer_id {
                let surface = (self.surface)().unwrap_or(Bounds {
                    x: 0.0,
                    y: 0.0,
                    w: 0.0,
                    h: 0.0,
                });
                let dx = x - (surface.x + hold.anchor_x);
                let dy = y - (surface.y + hold.anchor_y);
                if dx.hypot(dy) > MOVE_SLOP {
                    self.hold.set(None);
                }
            }
        }
        let Some(mut drag) = (self.drag)() else {
            return;
        };
        if drag.pointer_id != pointer_id {
            return;
        }
        drag.dx = x - drag.start_x;
        drag.dy = y - drag.start_y;
        if drag.axis.is_none() {
            drag.axis = lock_axis(drag.dx, drag.dy);
        }
        self.drag.set(Some(drag));
    }

    pub fn end(&mut self, pointer_id: i32, x: f64, y: f64) {
        self.hold.set(None);
        if (self.overlay)().is_some() {
            return;
        }
        let Some(drag) = (self.drag)() else { return };
        if drag.pointer_id != pointer_id {
            return;
        }
        let dx = x - drag.start_x;
        let dy = y - drag.start_y;
        self.drag.set(None);
        if let Some(direction) = detect_swipe(dx, dy, SwipeConfig::default()) {
            let current = (self.mode)();
            if let Some(destination) = resolve_swipe(current, direction) {
                self.mode.set(destination);
                self.settle.set(Some(SettleState {
                    direction,
                    offset: 0.0,
                }));
                self.suppress_click.set(true);
            }
        }
    }

    pub fn cancel(&mut self) {
        self.drag.set(None);
    }

    /// Consume the post-swipe suppression flag (returns whether this click should be ignored).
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
