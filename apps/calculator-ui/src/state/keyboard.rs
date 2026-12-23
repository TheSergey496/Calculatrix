//! Active mode, the live drag, and the continuation animation for the panel that lands.

use crate::components::virtual_keyboard::gesture_handler::{
    KeyboardMode, SwipeAxis, SwipeConfig, SwipeDirection, detect_swipe, direction_of, lock_axis,
    mode_for_swipe, resolve_swipe,
};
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

/// The delta at the moment of commitment, so the landing panel starts its animation exactly
/// where the dragged-in panel was, with no visual jump.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settle {
    pub direction: SwipeDirection,
    pub offset: f64,
}

#[derive(Clone, Copy)]
pub struct KeyboardState {
    pub mode: Signal<KeyboardMode>,
    pub drag: Signal<Option<DragState>>,
    pub settle: Signal<Option<Settle>>,
    pub suppress_click: Signal<bool>,
}

impl KeyboardState {
    #[allow(dead_code)]
    pub fn set_mode(mut self, mode: KeyboardMode) {
        self.settle.set(None);
        self.mode.set(mode);
    }

    pub fn begin(mut self, pointer_id: i32, x: f64, y: f64) {
        self.suppress_click.set(false);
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

    pub fn update(mut self, pointer_id: i32, x: f64, y: f64) {
        let Some(mut drag) = (self.drag)() else {
            return;
        };
        if drag.pointer_id != pointer_id {
            return;
        }
        let raw_x = x - drag.start_x;
        let raw_y = y - drag.start_y;
        if drag.axis.is_none() {
            drag.axis = lock_axis(raw_x, raw_y);
        }
        match drag.axis {
            Some(SwipeAxis::Horizontal) => {
                drag.dx = raw_x;
                drag.dy = 0.0;
            }
            Some(SwipeAxis::Vertical) => {
                drag.dx = 0.0;
                drag.dy = raw_y;
            }
            None => {
                drag.dx = 0.0;
                drag.dy = 0.0;
            }
        }
        // A drag toward the already-active mode must not move the panel or preview a duplicate.
        if let Some(direction) = drag.direction()
            && resolve_swipe((self.mode)(), direction).is_none()
        {
            drag.dx = 0.0;
            drag.dy = 0.0;
        }
        self.drag.set(Some(drag));
    }

    pub fn cancel(mut self) {
        self.drag.set(None);
    }

    pub fn end(mut self, pointer_id: i32, x: f64, y: f64) {
        let Some(drag) = (self.drag)() else {
            return;
        };
        if drag.pointer_id != pointer_id {
            return;
        }
        self.drag.set(None);
        let (dx, dy) = match drag.axis {
            Some(SwipeAxis::Horizontal) => (x - drag.start_x, 0.0),
            Some(SwipeAxis::Vertical) => (0.0, y - drag.start_y),
            None => (x - drag.start_x, y - drag.start_y),
        };
        if let Some(direction) = detect_swipe(dx, dy, SwipeConfig::default()) {
            // Ignore a swipe whose destination is the active mode: no settle, no mode change.
            if resolve_swipe((self.mode)(), direction).is_none() {
                return;
            }
            self.suppress_click.set(true);
            self.settle.set(Some(Settle {
                direction,
                offset: if matches!(direction, SwipeDirection::Left | SwipeDirection::Right) {
                    dx
                } else {
                    dy
                },
            }));
            self.mode.set(mode_for_swipe(direction));
        }
    }

    pub fn take_suppression(mut self) -> bool {
        let suppressed = (self.suppress_click)();
        if suppressed {
            self.suppress_click.set(false);
        }
        suppressed
    }
}
