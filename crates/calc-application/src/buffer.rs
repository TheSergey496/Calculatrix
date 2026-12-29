//! The editable input buffer: source text plus a canonical nested caret.
//!
//! Invariant: after every mutation the caret is a member of `insertion_positions(text)` —
//! mutations canonicalize it (`snap_offset` after text edits, `land_after_move` after structural
//! moves), so navigation is pure index movement over the canonical sequence and cannot cycle.
//!
//! `settled` marks a buffer showing a finished result: typing a digit or inserting a template
//! starts a fresh expression, while operators chain onto the shown value.

use crate::bound_index::{IndexContext, index_context, rename_bound_index, restore_index};
use crate::cursor::{Cursor, EdgeSide, StructureEdge};
use crate::delete::{DeleteAction, delete_action};
use crate::insert::{first_hole_in, splice};
use crate::notation::{edge_exists, notation};
use crate::positions::insertion_positions;
use calc_parser::TokenKind;

/// The editable expression and its caret.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputBuffer {
    text: String,
    cursor: usize,
    edge: Option<StructureEdge>,
    settled: bool,
}

impl InputBuffer {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            edge: None,
            settled: false,
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// The full nested caret position (offset plus optional structure edge).
    #[must_use]
    pub fn caret(&self) -> Cursor {
        Cursor {
            offset: self.cursor,
            edge: self.edge.clone(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn set_cursor(&mut self, position: usize) {
        self.set_caret(Cursor::at(position));
    }

    /// Place the caret at an explicit nested position, clamping the offset to a character
    /// boundary. A stale edge (its node no longer exists) is dropped and the offset snapped.
    pub fn set_caret(&mut self, caret: Cursor) {
        let mut offset = caret.offset.min(self.text.len());
        while offset > 0 && !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        self.cursor = offset;
        self.edge = caret.edge;
        if let Some(edge) = &self.edge
            && !edge_exists(&notation(&self.text), edge)
        {
            self.edge = None;
        }
        if self.edge.is_none() {
            self.snap_offset();
        }
    }

    pub fn move_left(&mut self) {
        self.step(-1);
    }

    pub fn move_right(&mut self) {
        self.step(1);
    }

    pub fn home(&mut self) {
        if let Some(first) = insertion_positions(&self.text).first() {
            self.cursor = first.offset;
            self.edge.clone_from(&first.edge);
        } else {
            self.cursor = 0;
            self.edge = None;
        }
        self.settled = false;
    }

    pub fn end(&mut self) {
        if let Some(last) = insertion_positions(&self.text).last() {
            self.cursor = last.offset;
            self.edge.clone_from(&last.edge);
        } else {
            self.cursor = self.text.len();
            self.edge = None;
        }
        self.settled = false;
    }

    #[must_use]
    pub fn at_start(&self) -> bool {
        insertion_positions(&self.text)
            .first()
            .is_none_or(|first| self.caret() == *first)
    }

    #[must_use]
    pub fn at_end(&self) -> bool {
        insertion_positions(&self.text)
            .last()
            .is_none_or(|last| self.caret() == *last)
    }

    /// Step through the canonical, unique insertion positions. The caret is always a member of
    /// the sequence (every mutation canonicalizes it), so the exact-identity lookup is total and
    /// each step is `index ± 1` clamped: deterministic forward/backward progress, exact inverses,
    /// no dependence on how the caret arrived. The offset fallback only recovers externally-set
    /// stale carets and is monotone, so it cannot introduce a cycle.
    fn step(&mut self, direction: i32) {
        let positions = insertion_positions(&self.text);
        if positions.is_empty() {
            return;
        }
        let current = self.caret();
        let next = match positions.iter().position(|p| *p == current) {
            Some(i) => i
                .saturating_add_signed(direction as isize)
                .clamp(0, positions.len() - 1),
            None => {
                if direction > 0 {
                    positions
                        .iter()
                        .position(|p| p.offset > self.cursor)
                        .unwrap_or(positions.len() - 1)
                } else {
                    positions
                        .iter()
                        .rposition(|p| p.offset < self.cursor)
                        .unwrap_or(0)
                }
            }
        };
        self.cursor = positions[next].offset;
        self.edge.clone_from(&positions[next].edge);
        self.settled = false;
    }

    /// Snap the interior offset to the nearest valid interior insertion offset (prefer the left
    /// one on a tie) and drop any stale edge. Called after every text mutation.
    fn snap_offset(&mut self) {
        self.edge = None;
        let positions = insertion_positions(&self.text);
        if positions.is_empty() {
            return;
        }
        if positions
            .iter()
            .any(|p| p.edge.is_none() && p.offset == self.cursor)
        {
            return;
        }
        let mut best = positions[0].offset;
        let mut best_dist = usize::MAX;
        for p in &positions {
            if p.edge.is_some() {
                continue;
            }
            let dist = p.offset.abs_diff(self.cursor);
            if dist < best_dist || (dist == best_dist && p.offset < best) {
                best = p.offset;
                best_dist = dist;
            }
        }
        self.cursor = best;
    }

    /// Land on the insertion position at `pos` after a structural move (backspace/delete stepping
    /// over a skeleton or exiting a slot). Prefer an explicit before-edge at `pos` — that is what
    /// "exit to the left of this structure" means, and it must not be snapped back into the slot
    /// we just left. Otherwise take an interior stop at `pos`; only fall back to snapping when
    /// `pos` is not itself a valid position.
    fn land_after_move(&mut self, pos: usize) {
        let positions = insertion_positions(&self.text);
        if let Some(p) = positions.iter().find(|p| {
            p.offset == pos && p.edge.as_ref().is_some_and(|e| e.side == EdgeSide::Before)
        }) {
            self.cursor = p.offset;
            self.edge.clone_from(&p.edge);
            return;
        }
        if let Some(p) = positions
            .iter()
            .find(|p| p.offset == pos && p.edge.is_none())
        {
            self.cursor = p.offset;
            self.edge = None;
            return;
        }
        self.cursor = pos;
        self.snap_offset();
    }

    pub fn insert(&mut self, text: &str) {
        let starts_number =
            !text.is_empty() && (text == "." || text.chars().all(|c| c.is_ascii_digit()));
        if self.settled && starts_number {
            self.text.clear();
            self.cursor = 0;
            self.edge = None;
        }
        let (next, cursor, _) = splice(&self.text, &self.caret(), text, false);
        self.text = next;
        self.cursor = cursor;
        self.settled = false;
        self.snap_offset();
    }

    /// Insert a structured template. A `*` is inserted automatically when the template follows a
    /// completed operand; the caret lands in the first empty slot. Templates that begin with an
    /// infix operator route through [`Self::insert`] so they never auto-multiply.
    pub fn insert_template(&mut self, template: &str) {
        if template.starts_with(['+', '-', '*', '/', '^']) {
            self.insert(template);
            return;
        }
        if self.settled {
            self.text.clear();
            self.cursor = 0;
            self.edge = None;
        }
        let (next, end, inserted) = splice(&self.text, &self.caret(), template, true);
        let start = end.saturating_sub(inserted);
        self.text = next;
        self.cursor =
            first_hole_in(&calc_parser::parse_editing(&self.text), start, end).unwrap_or(end);
        self.settled = false;
        self.snap_offset();
    }

    /// The `e` key is contextual: exponent marker after a numeric literal, Euler elsewhere.
    pub fn insert_e(&mut self) {
        if continues_number_literal(&self.text, self.cursor) {
            self.insert("e");
        } else {
            self.insert_template("e");
        }
    }

    /// The index context at the caret (for the dedicated Calculus index key).
    #[must_use]
    pub fn index_context(&self) -> IndexContext {
        index_context(&self.text, self.cursor)
    }

    /// Insert a reference to the current bound index, or restore a deleted index slot.
    pub fn insert_bound_index(&mut self) {
        match self.index_context() {
            IndexContext::Body { name: Some(n), .. }
            | IndexContext::Limit { name: Some(n), .. } => {
                self.insert_template(&n.to_string());
            }
            IndexContext::Body { name: None, .. } | IndexContext::IndexSlot { name: None, .. } => {
                self.set_index_letter('k');
            }
            _ => {}
        }
    }

    /// Change the bound index letter at the caret (scope-aware rename), or fill a deleted index
    /// slot. Returns whether anything changed.
    pub fn set_index_letter(&mut self, new: char) -> bool {
        if let Some(next) = rename_bound_index(&self.text, self.cursor, new) {
            self.text = next;
            self.settled = false;
            self.snap_offset();
            return true;
        }
        if let Some((next, at)) = restore_index(&self.text, self.cursor, new) {
            self.text = next;
            if at <= self.cursor {
                self.cursor += new.len_utf8();
            }
            self.settled = false;
            self.snap_offset();
            return true;
        }
        false
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 && self.edge.is_none() {
            return;
        }
        match delete_action(
            &calc_parser::parse_editing(&self.text),
            &self.caret(),
            false,
        ) {
            DeleteAction::Range(a, b) => {
                self.text.replace_range(a..b, "");
                self.cursor = a;
            }
            DeleteAction::Move(pos) => {
                self.settled = false;
                self.land_after_move(pos);
                return;
            }
            DeleteAction::Char => {
                if self.cursor == 0 {
                    return;
                }
                let previous = self.previous_boundary();
                self.text.replace_range(previous..self.cursor, "");
                self.cursor = previous;
            }
        }
        self.settled = false;
        self.snap_offset();
    }

    /// Forward delete (desktop `Delete`). Mirrors backspace.
    pub fn delete_forward(&mut self) {
        if self.cursor >= self.text.len() && self.edge.is_none() {
            return;
        }
        match delete_action(&calc_parser::parse_editing(&self.text), &self.caret(), true) {
            DeleteAction::Range(a, b) => {
                self.text.replace_range(a..b, "");
                self.cursor = a;
            }
            DeleteAction::Move(pos) => {
                self.settled = false;
                self.land_after_move(pos);
                return;
            }
            DeleteAction::Char => {
                let next = self.next_boundary();
                self.text.replace_range(self.cursor..next, "");
            }
        }
        self.settled = false;
        self.snap_offset();
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.edge = None;
        self.settled = false;
    }

    pub fn replace(&mut self, text: &str) {
        self.text = text.to_string();
        self.settled = false;
        self.end();
    }

    /// Settle the buffer on a shown result so the next digit starts fresh while operators chain.
    /// Used by submission and result recall.
    pub(crate) fn set_result(&mut self, text: &str) {
        self.replace(text);
        self.settled = true;
    }

    fn previous_boundary(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn next_boundary(&self) -> usize {
        self.text[self.cursor..]
            .chars()
            .next()
            .map_or(self.text.len(), |c| self.cursor + c.len_utf8())
    }

    /// Negates the whole expression. Applying it twice restores the original text.
    pub fn toggle_sign(&mut self) {
        let text = self.text.as_str();
        let replacement = if text.is_empty() {
            "-".to_string()
        } else if text == "-" {
            String::new()
        } else if let Some(inner) = text.strip_prefix("-(").and_then(|t| t.strip_suffix(')')) {
            inner.to_string()
        } else if let Some(inner) = text.strip_prefix('-') {
            if is_plain_number(inner) {
                inner.to_string()
            } else {
                format!("-({text})")
            }
        } else if is_plain_number(text) {
            format!("-{text}")
        } else {
            format!("-({text})")
        };
        self.replace(&replacement);
    }
}

/// Whether the caret sits at the end of a complete numeric literal that could take an exponent.
fn continues_number_literal(text: &str, cursor: usize) -> bool {
    for token in calc_parser::lex(text) {
        if token.span.end == cursor && token.kind == TokenKind::Number {
            let literal = &text[token.span.start..token.span.end];
            return !literal.contains(['e', 'E']);
        }
    }
    false
}

/// A plain decimal or scientific-notation number (no operators, no grouping).
fn is_plain_number(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let (mantissa, exponent) = match text.find(['e', 'E']) {
        Some(at) => (&text[..at], Some(&text[at + 1..])),
        None => (text, None),
    };
    let mantissa_ok = !mantissa.is_empty()
        && mantissa != "."
        && mantissa.chars().all(|c| c.is_ascii_digit() || c == '.')
        && mantissa.chars().filter(|&c| c == '.').count() <= 1;
    let exponent_ok = match exponent {
        None => true,
        Some(exp) => {
            let digits = exp.strip_prefix(['+', '-']).unwrap_or(exp);
            !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
        }
    };
    mantissa_ok && exponent_ok
}
