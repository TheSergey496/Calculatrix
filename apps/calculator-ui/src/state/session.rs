//! Current expression, calculation history and evaluation status, kept in separate signals.

use crate::platform::HAS_PHYSICAL_KEYBOARD;
use calc_application::{HistoryEntry, InputBuffer, Precision};
use dioxus::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy)]
pub struct SessionState {
    pub buffer: Signal<InputBuffer>,
    pub history: Signal<Vec<HistoryEntry>>,
    pub error: Signal<Option<String>>,
    pub input_node: Signal<Option<Rc<MountedData>>>,
    pub history_limit: usize,
    pub precision: Precision,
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

    pub fn clear(mut self) {
        self.error.set(None);
        self.buffer.write().clear();
    }

    pub fn toggle_sign(mut self) {
        self.error.set(None);
        self.buffer.write().toggle_sign();
    }

    pub fn set_cursor(mut self, position: usize) {
        self.buffer.write().set_cursor(position);
        self.focus_input();
    }

    pub fn set_caret(mut self, caret: calc_application::Cursor) {
        self.buffer.write().set_caret(caret);
        self.focus_input();
    }

    pub fn at_start(self) -> bool {
        self.buffer.read().at_start()
    }

    pub fn at_end(self) -> bool {
        self.buffer.read().at_end()
    }

    pub fn move_left(mut self) {
        self.buffer.write().move_left();
        self.focus_input();
    }

    pub fn move_right(mut self) {
        self.buffer.write().move_right();
        self.focus_input();
    }

    pub fn home(mut self) {
        self.buffer.write().home();
        self.focus_input();
    }

    pub fn end(mut self) {
        self.buffer.write().end();
        self.focus_input();
    }

    pub fn evaluate(mut self) {
        let message = {
            let mut buffer = self.buffer.write();
            let mut history = self.history.write();
            calc_application::submit(
                &mut buffer,
                &mut history,
                self.history_limit,
                self.precision,
            )
        };
        self.error.set(message);
    }

    pub fn recall(mut self, index: usize) {
        self.error.set(None);
        {
            let history = self.history.read();
            let mut buffer = self.buffer.write();
            calc_application::recall(&history, index, &mut buffer);
        }
        self.focus_input();
    }

    /// Copies the visible, rounded answer.
    pub fn recall_result(mut self, index: usize) {
        self.error.set(None);
        {
            let history = self.history.read();
            let mut buffer = self.buffer.write();
            calc_application::recall_result(&history, index, &mut buffer);
        }
        self.focus_input();
    }

    pub fn clear_history(mut self) {
        self.history.write().clear();
        self.error.set(None);
    }

    fn focus_input(self) {
        if !HAS_PHYSICAL_KEYBOARD {
            return;
        }
        if let Some(node) = (self.input_node)() {
            spawn(async move {
                let _ = node.set_focus(true).await;
            });
        }
    }
}
