//! Current expression, calculation history and evaluation status, kept in three signals.

use calc_application::{HistoryEntry, InputBuffer};
use dioxus::prelude::*;

#[derive(Clone, Copy)]
pub struct SessionState {
    pub buffer: Signal<InputBuffer>,
    pub history: Signal<Vec<HistoryEntry>>,
    pub error: Signal<Option<String>>,
}

impl SessionState {
    pub fn insert(mut self, text: &str) {
        self.error.set(None);
        self.buffer.write().insert(text);
    }

    pub fn backspace(mut self) {
        self.error.set(None);
        self.buffer.write().backspace();
    }

    /// Clears the current expression only. History is cleared separately.
    pub fn clear(mut self) {
        self.error.set(None);
        self.buffer.write().clear();
    }

    pub fn toggle_sign(mut self) {
        self.error.set(None);
        self.buffer.write().toggle_sign();
    }

    pub fn evaluate(mut self) {
        let message = {
            let mut buffer = self.buffer.write();
            let mut history = self.history.write();
            calc_application::submit(&mut buffer, &mut history)
        };
        self.error.set(message);
    }

    pub fn recall(mut self, index: usize) {
        self.error.set(None);
        let history = self.history.read();
        let mut buffer = self.buffer.write();
        calc_application::recall(&history, index, &mut buffer);
    }

    pub fn clear_history(mut self) {
        self.history.write().clear();
        self.error.set(None);
    }
}
