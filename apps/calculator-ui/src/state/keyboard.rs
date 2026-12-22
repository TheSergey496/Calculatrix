//! Active keyboard mode plus in-flight gesture tracking.
//!
//! The direction-to-mode mapping itself lives in
//! `components::virtual_keyboard::gesture_handler` and is a pure function.

use crate::components::virtual_keyboard::gesture_handler::{
    KeyboardMode, SwipeConfig, detect_swipe, mode_for_swipe,
};
use dioxus::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GestureTrack {
    pub pointer_id: i32,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy)]
pub struct KeyboardState {
    pub mode: Signal<KeyboardMode>,
    pub track: Signal<Option<GestureTrack>>,
    /// Set when a pointer sequence was recognised as a swipe, so the `click` that the
    /// `WebView` synthesises afterwards does not also press a key.
    pub suppress_click: Signal<bool>,
}

impl KeyboardState {
    pub fn set_mode(mut self, mode: KeyboardMode) {
        self.mode.set(mode);
    }

    pub fn begin(mut self, pointer_id: i32, x: f64, y: f64) {
        self.suppress_click.set(false);
        self.track.set(Some(GestureTrack { pointer_id, x, y }));
    }

    pub fn cancel(mut self) {
        self.track.set(None);
    }

    pub fn end(mut self, pointer_id: i32, x: f64, y: f64) {
        let Some(start) = (self.track)() else {
            return;
        };
        self.track.set(None);
        if start.pointer_id != pointer_id {
            return;
        }
        if let Some(direction) = detect_swipe(x - start.x, y - start.y, SwipeConfig::default()) {
            self.suppress_click.set(true);
            self.mode.set(mode_for_swipe(direction));
        }
    }

    /// Consumes the suppression flag. Returns true when the click should be ignored.
    pub fn take_suppression(mut self) -> bool {
        let suppressed = (self.suppress_click)();
        if suppressed {
            self.suppress_click.set(false);
        }
        suppressed
    }
}
