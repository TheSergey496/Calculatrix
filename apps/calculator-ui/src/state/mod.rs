//! Explicit, separated state: session data, keyboard mode and gesture tracking.

pub mod keyboard;
pub mod session;

pub use crate::components::virtual_keyboard::gesture_handler::KeyboardMode;
pub use keyboard::KeyboardState;
pub use session::SessionState;
