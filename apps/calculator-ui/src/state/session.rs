//! The editing session: the input buffer, calculation history and rounding precision. All
//! mutation goes through `calc-application`; this type only adapts it to Dioxus signals.

use crate::platform::HAS_PHYSICAL_KEYBOARD;
use crate::settings::AppSettings;
use calc_application::{
    Cursor, HistoryEntry, IndexContext, InputBuffer, Notation, Precision, Span,
    editable_notation_at,
};
use dioxus::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy)]
pub struct SessionState {
    buffer: Signal<InputBuffer>,
    history: Signal<Vec<HistoryEntry>>,
    precision: Signal<Precision>,
    history_limit: usize,
    input_node: Signal<Option<Rc<MountedData>>>,
}

impl SessionState {
    #[must_use]
    pub fn new(settings: &AppSettings) -> Self {
        Self {
            buffer: use_signal(InputBuffer::new),
            history: use_signal(Vec::new),
            precision: use_signal(|| settings.precision),
            history_limit: settings.history_limit,
            input_node: use_signal(|| None),
        }
    }

    #[must_use]
    pub fn text(&self) -> String {
        (self.buffer)().text().to_string()
    }

    #[must_use]
    pub fn caret(&self) -> Cursor {
        (self.buffer)().caret()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        (self.buffer)().is_empty()
    }

    #[must_use]
    pub fn at_start(&self) -> bool {
        (self.buffer)().at_start()
    }

    #[must_use]
    pub fn at_end(&self) -> bool {
        (self.buffer)().at_end()
    }

    pub fn set_input_node(&mut self, node: Rc<MountedData>) {
        self.input_node.set(Some(node));
    }

    pub fn home(&mut self) {
        self.buffer.write().home();
        self.focus_input();
    }

    pub fn end(&mut self) {
        self.buffer.write().end();
        self.focus_input();
    }

    pub fn move_left(&mut self) {
        self.buffer.write().move_left();
        self.focus_input();
    }

    pub fn move_right(&mut self) {
        self.buffer.write().move_right();
        self.focus_input();
    }

    pub fn insert(&mut self, text: &str) {
        self.buffer.write().insert(text);
    }

    pub fn insert_template(&mut self, template: &str) {
        self.buffer.write().insert_template(template);
    }

    /// Contextual `e`: exponent marker after a numeric literal, Euler's constant elsewhere.
    pub fn insert_e(&mut self) {
        self.buffer.write().insert_e();
    }

    /// The index context at the caret (for the dedicated Calculus index key).
    #[must_use]
    pub fn index_context(&self) -> IndexContext {
        (self.buffer)().index_context()
    }

    /// Insert a reference to the current bound index, or restore a deleted index slot.
    pub fn insert_bound_index(&mut self) {
        self.buffer.write().insert_bound_index();
    }

    /// Change the bound index letter at the caret (scope-aware rename / restore).
    pub fn set_index_letter(&mut self, letter: char) {
        self.buffer.write().set_index_letter(letter);
    }

    pub fn backspace(&mut self) {
        self.buffer.write().backspace();
    }

    pub fn delete_forward(&mut self) {
        self.buffer.write().delete_forward();
    }

    pub fn clear(&mut self) {
        self.buffer.write().clear();
    }

    pub fn toggle_sign(&mut self) {
        self.buffer.write().toggle_sign();
    }

    pub fn submit(&mut self) {
        let precision = (self.precision)();
        let mut buffer = self.buffer.write();
        let mut history = self.history.write();
        calc_application::submit(&mut buffer, &mut history, self.history_limit, precision);
    }

    pub fn set_cursor(&mut self, position: usize) {
        self.buffer.write().set_cursor(position);
        self.focus_input();
    }

    pub fn set_caret(&mut self, caret: Cursor) {
        self.buffer.write().set_caret(caret);
        self.focus_input();
    }

    #[must_use]
    pub fn cursor_after_symbol(&self, span: Span) -> Cursor {
        calc_application::cursor_after_symbol(&self.text(), span)
    }

    #[must_use]
    pub fn fraction_after(&self, offset: usize) -> Option<Cursor> {
        calc_application::fraction_after(&self.text(), offset)
    }

    #[must_use]
    pub fn notation(&self) -> Notation {
        editable_notation_at(&self.text(), &self.caret())
    }

    #[must_use]
    pub fn history(&self) -> Vec<HistoryEntry> {
        (self.history)()
    }

    pub fn clear_history(&mut self) {
        self.history.write().clear();
    }

    pub fn recall(&mut self, index: usize) {
        let history = (self.history)();
        calc_application::recall(&mut self.buffer.write(), &history, index);
        self.focus_input();
    }

    /// Copies the visible, rounded answer into the buffer, ready to chain.
    pub fn recall_result(&mut self, index: usize) {
        let history = (self.history)();
        calc_application::recall_result(&mut self.buffer.write(), &history, index);
        self.focus_input();
    }

    #[must_use]
    pub fn precision(&self) -> Precision {
        (self.precision)()
    }

    pub fn set_precision(&mut self, precision: Precision) {
        self.precision.set(precision);
    }

    fn focus_input(&self) {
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

impl Default for SessionState {
    fn default() -> Self {
        Self::new(&AppSettings::default())
    }
}
