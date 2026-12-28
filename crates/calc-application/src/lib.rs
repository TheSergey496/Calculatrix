//! Use-case orchestration: evaluate, edit, recall. Owns the input model, the cursor and the
//! history policy, and re-exports the domain types the UI is allowed to see.
//!
//! Boundary: implements no mathematical algorithms. The only crate the UI may depend on.
//!
//! The editable model is the source text in [`InputBuffer`]; it is also the lossless
//! serialization. Calculus notation is stored as canonical function-like templates and parsed
//! into structural nodes ([`Expr::Call`], [`Expr::BigOp`], [`Expr::Derivative`],
//! [`Expr::Differential`]); the notation layer renders them as two-dimensional mathematics.
//! Function names and operator skeletons are *atomic*: navigation never stops inside them and
//! backspace removes a whole structure rather than corrupting its name character by character.
//!
//! ## Cursor model
//!
//! A [`Cursor`] is a byte `offset` plus an optional [`StructureEdge`]. The edge marks a position
//! on the *outside* of a particular structured node (a fraction, power, call, summation, …),
//! identified by its source `span`. This is what lets "the end of the exponent" and "after the
//! whole power" be two distinct caret positions even when they share a byte offset, and what
//! lets navigation enter and leave every nested subtree without cycling. Redundant grouping
//! parentheses around a structured operand are stripped from the notation (the source keeps
//! them), so invisible syntax never contributes phantom cursor stops.
//!
//! ## Boundary ownership
//!
//! Positions are generated per *editing container*. `Notation::Row` is a transparent
//! presentation grouping: within a container all nested rows are flattened to effective leaves
//! before boundary ownership is decided, so a structure nested at the end of a left-associative
//! chain owns its junction exactly as if it were a direct sibling. At a junction between a
//! structure and adjacent content the structure's edge (before/after) is the single canonical
//! stop; the plain text stop at that offset is suppressed. Slots are independent containers, so
//! the end of a denominator (a plain interior stop) and the position after the whole fraction
//! (its after-edge) remain distinct even when they share an offset. The resulting sequence is
//! unique and document-ordered by construction; navigation is pure index movement over it and
//! cannot cycle.
//!
//! ## Bound indices
//!
//! Summation/product indices are bound by *scope*, not by raw letter: a variable reference in a
//! body resolves to the innermost enclosing binder of the same name, exactly as the evaluator
//! binds it. Renaming an index rewrites precisely the references that resolve to that binder
//! (skipping shadowed inner scopes) and refuses a rename that would capture another binder's
//! references. The source text stays the serialization; binding identity is re-established by
//! scope resolution on every parse.
#![forbid(unsafe_code)]

pub use calc_domain::{CalcError, Constant, Expr, Function, Precision, Span};

use calc_domain::{BigOpKind, BinaryOp, DerivKind};
use calc_parser::TokenKind;

/// Semantic classification for display. The UI maps these to CSS classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenClass {
    Number,
    Operator,
    Paren,
    Whitespace,
    Invalid,
    Constant,
    Function,
    Variable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayToken {
    pub text: String,
    pub class: TokenClass,
}

/// Which side of a structured node an edge cursor sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EdgeSide {
    Before,
    After,
}

/// An explicit cursor on the *outside* edge of a particular structured node (fraction, power,
/// call, summation, product, derivative, differential). `span` is the node's full source span,
/// which uniquely identifies it among its siblings and ancestors, so two nodes that share a
/// boundary offset (a power and its exponent, a fraction and its denominator) are told apart.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StructureEdge {
    pub span: Span,
    pub side: EdgeSide,
}

/// A nested editing position: a byte `offset` plus, on a structure boundary, an explicit choice
/// of outside edge versus interior slot. Interior positions have `edge == None`; an edge
/// position is outside the node identified by `edge.span`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cursor {
    pub offset: usize,
    pub edge: Option<StructureEdge>,
}

impl Cursor {
    #[must_use]
    pub const fn at(offset: usize) -> Self {
        Self { offset, edge: None }
    }

    #[must_use]
    pub const fn edge(span: Span, side: EdgeSide) -> Self {
        Self {
            offset: match side {
                EdgeSide::Before => span.start,
                EdgeSide::After => span.end,
            },
            edge: Some(StructureEdge { span, side }),
        }
    }
}

/// The layout kind of a structured operator. The notation tree carries only the editable
/// `slots` (in source order); the surrounding glyphs are presentation derived by the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructKind {
    /// A named function application; slots: `[argument]`.
    Call(Function),
    /// Exponentiation; slots: `[base, exponent]`.
    Power,
    /// Summation; slots: `[index, lower, upper, body]`.
    Sum,
    /// Product; slots: `[index, lower, upper, body]`.
    Prod,
    /// Differentiation; slots: `[variable, operand]` or `[variable, order, operand]`.
    Derivative { partial: bool },
    /// A differential `dx`; slots: `[variable]`.
    Differential,
}

/// Notation tree. `Text` leaves carry absolute source spans for cursor placement and tap
/// hit-testing. An empty `Text` leaf is an explicit insertion slot. An `atomic` leaf is a single
/// indivisible tap target with no interior cursor positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notation {
    Text {
        text: String,
        class: TokenClass,
        span: Span,
        atomic: bool,
    },
    Row(Vec<Notation>),
    Fraction {
        numerator: Box<Notation>,
        denominator: Box<Notation>,
        /// Full source span of the division, incl. any grouping parens stripped from display.
        span: Span,
        /// Byte offset of the `/`; splits numerator-side from denominator-side offsets.
        slash: usize,
    },
    /// A structured operator with ordered editable slots and a layout kind.
    Structured {
        kind: StructKind,
        slots: Vec<Notation>,
        span: Span,
    },
    Caret,
}

/// The answer is stored exactly as shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Value(String),
    Error(String),
}

impl Outcome {
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Value(text) | Self::Error(text) => text,
        }
    }

    #[must_use]
    pub const fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub input: String,
    pub outcome: Outcome,
}

/// Where the caret sits relative to the summation/product index machinery. Drives the dedicated
/// Calculus index key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexContext {
    /// Inside a body; `name` is the innermost bound index (absent if its index was deleted).
    Body { name: Option<char>, op: Span },
    /// Inside a lower/upper limit; `name` is an enclosing bound index, if any.
    Limit { name: Option<char>, op: Span },
    /// Inside the index slot itself; `name` is the current letter (absent if it is a hole).
    IndexSlot { name: Option<char>, op: Span },
    /// No enclosing summation/product.
    None,
}

impl IndexContext {
    /// The letter the index key should display.
    #[must_use]
    pub fn letter(self) -> char {
        match self {
            Self::Body { name, .. } | Self::Limit { name, .. } | Self::IndexSlot { name, .. } => {
                name.unwrap_or('k')
            }
            Self::None => 'k',
        }
    }

    /// Whether the index key is relevant in this context.
    #[must_use]
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::None)
    }
}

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
        Self { text: String::new(), cursor: 0, edge: None, settled: false }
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
        Cursor { offset: self.cursor, edge: self.edge.clone() }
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
        if positions.iter().any(|p| p.edge.is_none() && p.offset == self.cursor) {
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
        if let Some(p) = positions.iter().find(|p| p.offset == pos && p.edge.is_none()) {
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
            IndexContext::Body { name: Some(n), .. } | IndexContext::Limit { name: Some(n), .. } => {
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
        match delete_action(&calc_parser::parse_editing(&self.text), &self.caret(), false) {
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

    fn set_result(&mut self, text: &str) {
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

// ---------------------------------------------------------------------------
// Evaluation and history
// ---------------------------------------------------------------------------

/// Evaluate the current text under the given precision, returning the rounded numeric value.
pub fn evaluate_value(input: &str, precision: Precision) -> Result<f64, CalcError> {
    let expr = calc_parser::parse(input)?;
    let value = calc_numeric::evaluate(&expr)?;
    Ok(calc_numeric::round_real(value, precision))
}

/// Evaluate the current text under the given precision, producing the shown outcome.
#[must_use]
pub fn evaluate(input: &str, precision: Precision) -> Outcome {
    match evaluate_value(input, precision) {
        Ok(value) => Outcome::Value(calc_numeric::format_real(value, precision)),
        Err(error) => Outcome::Error(error.to_string()),
    }
}

/// Evaluate, record in history and settle the buffer on the shown result.
pub fn submit(
    buffer: &mut InputBuffer,
    history: &mut Vec<HistoryEntry>,
    limit: usize,
    precision: Precision,
) {
    if buffer.is_empty() {
        return;
    }
    let input = buffer.text().to_string();
    let outcome = evaluate(&input, precision);
    if let Outcome::Value(value) = &outcome {
        buffer.set_result(value);
    }
    history.push(HistoryEntry { input, outcome });
    if limit > 0 && history.len() > limit {
        let excess = history.len() - limit;
        history.drain(..excess);
    }
}

/// Recall a previous input into the buffer for editing.
pub fn recall(buffer: &mut InputBuffer, history: &[HistoryEntry], index: usize) {
    if let Some(entry) = history.get(index) {
        buffer.replace(&entry.input);
    }
}

/// Recall a previous result as a settled value (ready to chain).
pub fn recall_result(buffer: &mut InputBuffer, history: &[HistoryEntry], index: usize) {
    if let Some(entry) = history.get(index)
        && let Outcome::Value(value) = &entry.outcome
    {
        buffer.set_result(value);
    }
}

// ---------------------------------------------------------------------------
// Display tokenization (flat, for the raw/accessible view)
// ---------------------------------------------------------------------------

/// Flat semantic tokens for the whole input, preserving whitespace and invalid text.
#[must_use]
pub fn display_tokens(input: &str) -> Vec<DisplayToken> {
    let tokens = calc_parser::lex(input);
    let mut out = Vec::new();
    let mut cursor = 0;
    for token in tokens {
        if cursor < token.span.start {
            out.push(DisplayToken {
                text: input[cursor..token.span.start].to_string(),
                class: TokenClass::Whitespace,
            });
        }
        out.push(DisplayToken {
            text: input[token.span.start..token.span.end].to_string(),
            class: class_of(token.kind),
        });
        cursor = token.span.end;
    }
    if cursor < input.len() {
        out.push(DisplayToken {
            text: input[cursor..].to_string(),
            class: TokenClass::Whitespace,
        });
    }
    out
}

const fn class_of(kind: TokenKind) -> TokenClass {
    match kind {
        TokenKind::Number => TokenClass::Number,
        TokenKind::Plus
        | TokenKind::Minus
        | TokenKind::Star
        | TokenKind::Slash
        | TokenKind::Caret
        | TokenKind::Comma => TokenClass::Operator,
        TokenKind::OpenParen | TokenKind::CloseParen => TokenClass::Paren,
        TokenKind::Constant(_) | TokenKind::Infinity => TokenClass::Constant,
        TokenKind::Function(_) | TokenKind::Template(_) => TokenClass::Function,
        TokenKind::Variable(_) => TokenClass::Variable,
        TokenKind::InvalidNumber | TokenKind::Unknown => TokenClass::Invalid,
    }
}

// ---------------------------------------------------------------------------
// Notation lowering
// ---------------------------------------------------------------------------

/// Notation for history rows and the active line, built from the total editing parser.
#[must_use]
pub fn notation(input: &str) -> Notation {
    lower(&calc_parser::parse_editing(input), input)
}

/// Active-line notation with an interior caret at `cursor` (no structure edge).
#[must_use]
pub fn editable_notation(input: &str, cursor: usize) -> Notation {
    editable_notation_at(input, &Cursor::at(cursor))
}

/// Active-line notation: one leaf per character (tap targets) plus a `Caret` at the nested
/// `caret` position — inside a slot, or on the outside edge of a structured node.
#[must_use]
pub fn editable_notation_at(input: &str, caret: &Cursor) -> Notation {
    let mut placed = false;
    let node = explode(notation(input), caret, &mut placed, false, false);
    if placed {
        node
    } else {
        Notation::Row(vec![node, Notation::Caret])
    }
}

/// The span of a structured leaf (fraction or structured operator), if this node is one.
fn structure_span(node: &Notation) -> Option<Span> {
    match node {
        Notation::Fraction { span, .. } | Notation::Structured { span, .. } => Some(*span),
        _ => None,
    }
}

/// The first effective leaf of a node, descending through transparent rows.
fn first_leaf(node: &Notation) -> Option<&Notation> {
    match node {
        Notation::Row(parts) => parts.iter().find_map(first_leaf),
        Notation::Caret => None,
        _ => Some(node),
    }
}

/// The last effective leaf of a node, descending through transparent rows.
fn last_leaf(node: &Notation) -> Option<&Notation> {
    match node {
        Notation::Row(parts) => parts.iter().rev().find_map(last_leaf),
        Notation::Caret => None,
        _ => Some(node),
    }
}

/// Whether the effective leaf before `children[index]` is a structure ending exactly where this
/// child begins. There the structure's after-edge owns the boundary, so the child must not emit
/// a plain leading stop at the same offset. Rows are transparent: the effective leaf is found by
/// descending through them, which is what makes ownership independent of tree nesting depth.
fn starts_after_structure(children: &[Notation], index: usize) -> bool {
    if index == 0 {
        return false;
    }
    let Some(prev) = last_leaf(&children[index - 1]).and_then(structure_span) else {
        return false;
    };
    notation_span(&children[index]).is_some_and(|span| span.start == prev.end)
}

/// Whether the effective leaf after `children[index]` is a structure beginning exactly where
/// this child ends. There the structure's before-edge owns the boundary, so the child must not
/// emit a plain trailing stop (or, for a structure, an after-edge) at the same offset.
fn ends_at_next_structure(children: &[Notation], index: usize) -> bool {
    let Some(next) = children.get(index + 1).and_then(first_leaf).and_then(structure_span) else {
        return false;
    };
    notation_span(&children[index]).is_some_and(|span| span.end == next.start)
}

/// Flatten transparent rows into the effective leaves of one editing container. Fractions and
/// structured nodes are *not* descended into: their slots are separate containers.
fn flatten_leaves<'a>(node: &'a Notation, out: &mut Vec<&'a Notation>) {
    match node {
        Notation::Row(parts) => {
            for part in parts {
                flatten_leaves(part, out);
            }
        }
        Notation::Caret => {}
        _ => out.push(node),
    }
}

fn explode(
    node: Notation,
    caret: &Cursor,
    placed: &mut bool,
    suppress_start: bool,
    suppress_end: bool,
) -> Notation {
    match node {
        Notation::Text { text, class, span, atomic } => {
            let mut parts = Vec::new();
            if text.is_empty() {
                if !*placed && caret.edge.is_none() && caret.offset <= span.start {
                    parts.push(Notation::Caret);
                    *placed = true;
                }
                return row(parts);
            }
            if atomic {
                if !*placed && !suppress_start && caret.edge.is_none() && caret.offset <= span.start {
                    parts.push(Notation::Caret);
                    *placed = true;
                }
                parts.push(Notation::Text { text, class, span, atomic });
                if !*placed && !suppress_end && caret.edge.is_none() && caret.offset <= span.end {
                    parts.push(Notation::Caret);
                    *placed = true;
                }
                return row(parts);
            }
            let mut offset = span.start;
            let mut first = true;
            for ch in text.chars() {
                let next = offset + ch.len_utf8();
                let skip_leading = first && suppress_start;
                if !*placed && !skip_leading && caret.edge.is_none() && caret.offset <= offset {
                    parts.push(Notation::Caret);
                    *placed = true;
                }
                parts.push(Notation::Text {
                    text: ch.to_string(),
                    class,
                    span: Span::new(offset, next),
                    atomic: false,
                });
                offset = next;
                first = false;
            }
            if !*placed && !suppress_end && caret.edge.is_none() && caret.offset <= offset {
                parts.push(Notation::Caret);
                *placed = true;
            }
            row(parts)
        }
        Notation::Row(children) => {
            let suppress_start_flags: Vec<bool> = children
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    starts_after_structure(&children, index) || (suppress_start && index == 0)
                })
                .collect();
            let suppress_end_flags: Vec<bool> = children
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    ends_at_next_structure(&children, index)
                        || (suppress_end && index + 1 == children.len())
                })
                .collect();
            row(children
                .into_iter()
                .enumerate()
                .map(|(index, child)| {
                    explode(child, caret, placed, suppress_start_flags[index], suppress_end_flags[index])
                })
                .collect())
        }
        Notation::Fraction { numerator, denominator, span, slash } => {
            if !*placed
                && let Some(edge) = &caret.edge
                && edge.span == span
            {
                let fraction = Notation::Fraction {
                    numerator: Box::new(explode(*numerator, caret, placed, false, false)),
                    denominator: Box::new(explode(*denominator, caret, placed, false, false)),
                    span,
                    slash,
                };
                *placed = true;
                return match edge.side {
                    EdgeSide::Before => row(vec![Notation::Caret, fraction]),
                    EdgeSide::After => row(vec![fraction, Notation::Caret]),
                };
            }
            let mut num = explode(*numerator, caret, placed, false, false);
            let mut den = explode(*denominator, caret, placed, false, false);
            if !*placed
                && caret.edge.is_none()
                && caret.offset >= span.start
                && caret.offset <= span.end
            {
                let num_start = notation_span(&num).map_or(slash, |s| s.start);
                let den_end = notation_span(&den).map_or(span.end, |s| s.end);
                if caret.offset <= num_start {
                    num = row(vec![Notation::Caret, num]);
                    *placed = true;
                } else if caret.offset <= slash {
                    num = row(vec![num, Notation::Caret]);
                    *placed = true;
                } else if caret.offset >= den_end {
                    // A plain caret at the denominator end is the denominator's own interior
                    // stop; it renders inside the denominator even when parent content follows.
                    // The parent-level position after the fraction is the explicit after-edge,
                    // a different cursor identity.
                    den = row(vec![den, Notation::Caret]);
                    *placed = true;
                } else {
                    den = row(vec![Notation::Caret, den]);
                    *placed = true;
                }
            }
            Notation::Fraction { numerator: Box::new(num), denominator: Box::new(den), span, slash }
        }
        Notation::Structured { kind, slots, span } => {
            let mut new_slots: Vec<Notation> = slots
                .into_iter()
                .map(|slot| explode(slot, caret, placed, false, false))
                .collect();
            if !*placed
                && let Some(edge) = &caret.edge
                && edge.span == span
            {
                *placed = true;
                let structured = Notation::Structured { kind, slots: new_slots, span };
                return match edge.side {
                    EdgeSide::Before => row(vec![Notation::Caret, structured]),
                    EdgeSide::After => row(vec![structured, Notation::Caret]),
                };
            }
            if !*placed
                && caret.edge.is_none()
                && caret.offset >= span.start
                && caret.offset <= span.end
            {
                let first_start = new_slots
                    .first()
                    .and_then(notation_span)
                    .map_or(span.start, |s| s.start);
                let last_end = new_slots
                    .last()
                    .and_then(notation_span)
                    .map_or(span.end, |s| s.end);
                if caret.offset == span.start && span.start < first_start {
                    *placed = true;
                    return row(vec![
                        Notation::Caret,
                        Notation::Structured { kind, slots: new_slots, span },
                    ]);
                } else if caret.offset == span.end && span.end > last_end {
                    *placed = true;
                    return row(vec![
                        Notation::Structured { kind, slots: new_slots, span },
                        Notation::Caret,
                    ]);
                }
                let mut done = false;
                for slot in &mut new_slots {
                    let s = notation_span(slot);
                    let start = s.map_or(span.start, |s| s.start);
                    let end = s.map_or(span.end, |s| s.end);
                    if caret.offset <= start {
                        let taken = std::mem::replace(slot, Notation::Caret);
                        *slot = row(vec![Notation::Caret, taken]);
                        done = true;
                        break;
                    } else if caret.offset <= end {
                        let taken = std::mem::replace(slot, Notation::Caret);
                        *slot = row(vec![taken, Notation::Caret]);
                        done = true;
                        break;
                    }
                }
                if !done
                    && !suppress_end
                    && let Some(last) = new_slots.last_mut()
                {
                    let taken = std::mem::replace(last, Notation::Caret);
                    *last = row(vec![taken, Notation::Caret]);
                }
                *placed = true;
            }
            Notation::Structured { kind, slots: new_slots, span }
        }
        Notation::Caret => Notation::Caret,
    }
}

fn lower(expr: &Expr, source: &str) -> Notation {
    let span = expr.span();
    match expr {
        Expr::Number { .. } => row(number_nodes(source, span)),
        Expr::Constant { constant, span } => Notation::Text {
            text: constant.glyph().to_string(),
            class: TokenClass::Constant,
            span: *span,
            atomic: true,
        },
        Expr::Infinity { span } => Notation::Text {
            text: "\u{221e}".to_string(),
            class: TokenClass::Constant,
            span: *span,
            atomic: true,
        },
        Expr::Variable { name, span } => Notation::Text {
            text: name.to_string(),
            class: TokenClass::Variable,
            span: *span,
            atomic: true,
        },
        Expr::Hole { span } => Notation::Text {
            text: String::new(),
            class: TokenClass::Number,
            span: *span,
            atomic: false,
        },
        Expr::Invalid { span } => {
            let mut parts = text_nodes(source, *span);
            for part in &mut parts {
                if let Notation::Text { class, .. } = part {
                    *class = TokenClass::Invalid;
                }
            }
            row(parts)
        }
        Expr::Seq { items, span } => {
            let mut parts = Vec::new();
            let mut cursor = span.start;
            for item in items {
                let inner = item.span();
                parts.extend(text_nodes(source, Span::new(cursor, inner.start)));
                parts.push(lower(item, source));
                cursor = inner.end;
            }
            parts.extend(text_nodes(source, Span::new(cursor, span.end)));
            row(parts)
        }
        Expr::Neg { operand, .. } => {
            let inner = operand.span();
            let mut parts = text_nodes(source, Span::new(span.start, inner.start));
            parts.push(lower(operand, source));
            parts.extend(text_nodes(source, Span::new(inner.end, span.end)));
            row(parts)
        }
        Expr::Call { function, arg, span, .. } => Notation::Structured {
            kind: StructKind::Call(*function),
            slots: vec![strip_grouping(lower(arg, source), source)],
            span: *span,
        },
        Expr::BigOp { kind, index, lower: lo, upper, body, span, .. } => Notation::Structured {
            kind: if *kind == BigOpKind::Sum { StructKind::Sum } else { StructKind::Prod },
            slots: vec![
                strip_grouping(lower(index, source), source),
                strip_grouping(lower(lo, source), source),
                strip_grouping(lower(upper, source), source),
                strip_grouping(lower(body, source), source),
            ],
            span: *span,
        },
        Expr::Derivative { kind, variable, order, operand, span, .. } => {
            let mut slots = vec![strip_grouping(lower(variable, source), source)];
            if let Some(order) = order {
                slots.push(strip_grouping(lower(order, source), source));
            }
            slots.push(strip_grouping(lower(operand, source), source));
            Notation::Structured {
                kind: StructKind::Derivative { partial: *kind == DerivKind::Partial },
                slots,
                span: *span,
            }
        }
        Expr::Differential { variable, span, .. } => Notation::Structured {
            kind: StructKind::Differential,
            slots: vec![strip_grouping(lower(variable, source), source)],
            span: *span,
        },
        Expr::Binary { op, lhs, rhs, op_span, .. } => {
            let left = lhs.span();
            let right = rhs.span();
            let mut prefix = Span::new(span.start, left.start);
            let mut suffix = Span::new(right.end, span.end);
            // Redundant grouping parens around a fraction/power are made invisible by the 2-D
            // layout; drop them from display so they contribute no phantom cursor stops. The
            // source keeps them (evaluation/precedence unchanged); the node span still covers
            // them so outside edges sit outside the parens.
            if matches!(op, BinaryOp::Div | BinaryOp::Pow)
                && prefix.start < prefix.end
                && suffix.start < suffix.end
                && outer_parens_match(&source[span.start..span.end])
            {
                prefix.start += 1;
                suffix.end -= 1;
            }
            let mut parts = text_nodes(source, prefix);
            match *op {
                BinaryOp::Div => {
                    parts.push(Notation::Fraction {
                        numerator: Box::new(strip_grouping(lower(lhs, source), source)),
                        denominator: Box::new(strip_grouping(lower(rhs, source), source)),
                        span,
                        slash: op_span.start,
                    });
                }
                BinaryOp::Pow => {
                    parts.push(Notation::Structured {
                        kind: StructKind::Power,
                        slots: vec![
                            strip_grouping(lower(lhs, source), source),
                            strip_grouping(lower(rhs, source), source),
                        ],
                        span,
                    });
                }
                _ => {
                    parts.push(lower(lhs, source));
                    parts.extend(text_nodes(source, Span::new(left.end, right.start)));
                    parts.push(lower(rhs, source));
                }
            }
            parts.extend(text_nodes(source, suffix));
            row(parts)
        }
    }
}

/// Drop parentheses that wrap the *whole* child and are made redundant by the surrounding
/// structure. The source text keeps them; only display leaves are removed.
fn strip_grouping(mut node: Notation, source: &str) -> Notation {
    while let Notation::Row(parts) = &node {
        if parts.len() < 2 {
            break;
        }
        let first_is_open =
            matches!(parts.first(), Some(Notation::Text { text, .. }) if text == "(");
        let last_is_close =
            matches!(parts.last(), Some(Notation::Text { text, .. }) if text == ")");
        if !first_is_open || !last_is_close {
            break;
        }
        let Some(span) = notation_span(&node) else {
            break;
        };
        if span.end <= span.start + 1 {
            break;
        }
        let text = &source[span.start..span.end];
        if !outer_parens_match(text) {
            break;
        }
        let mut stripped = parts.clone();
        stripped.remove(0);
        stripped.pop();
        node = row(stripped);
    }
    node
}

fn outer_parens_match(text: &str) -> bool {
    let total = text.chars().count();
    let mut depth = 0i32;
    for (index, ch) in text.chars().enumerate() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
        if depth == 0 {
            return index == total - 1;
        }
    }
    false
}

/// The source span a node covers (min start / max end over its leaves).
fn notation_span(node: &Notation) -> Option<Span> {
    match node {
        Notation::Text { span, .. }
        | Notation::Fraction { span, .. }
        | Notation::Structured { span, .. } => Some(*span),
        Notation::Row(parts) => {
            let mut iter = parts.iter().filter_map(notation_span);
            let first = iter.next()?;
            let (mut start, mut end) = (first.start, first.end);
            for span in iter {
                start = start.min(span.start);
                end = end.max(span.end);
            }
            Some(Span::new(start, end))
        }
        Notation::Caret => None,
    }
}

/// Public span accessor for UI hit-testing (region boundaries).
#[must_use]
pub fn span_of(node: &Notation) -> Option<Span> {
    notation_span(node)
}

fn text_nodes(source: &str, span: Span) -> Vec<Notation> {
    let mut parts = Vec::new();
    let mut offset = span.start;
    for ch in source[span.start..span.end].chars() {
        let next = offset + ch.len_utf8();
        let class = if ch.is_whitespace() {
            TokenClass::Whitespace
        } else if ch.is_ascii_digit() || ch == '.' {
            TokenClass::Number
        } else if ch == '(' || ch == ')' {
            TokenClass::Paren
        } else if matches!(ch, '+' | '-' | '*' | '/' | '^' | ',') {
            TokenClass::Operator
        } else {
            TokenClass::Invalid
        };
        parts.push(Notation::Text {
            text: ch.to_string(),
            class,
            span: Span::new(offset, next),
            atomic: false,
        });
        offset = next;
    }
    parts
}

fn number_nodes(source: &str, span: Span) -> Vec<Notation> {
    let mut parts = Vec::new();
    let mut offset = span.start;
    for ch in source[span.start..span.end].chars() {
        let next = offset + ch.len_utf8();
        parts.push(Notation::Text {
            text: ch.to_string(),
            class: TokenClass::Number,
            span: Span::new(offset, next),
            atomic: false,
        });
        offset = next;
    }
    parts
}

fn row(parts: Vec<Notation>) -> Notation {
    if parts.len() == 1 {
        parts.into_iter().next().unwrap_or(Notation::Caret)
    } else {
        Notation::Row(parts)
    }
}

/// Whether an edge still refers to a live structured node in the notation.
fn edge_exists(node: &Notation, edge: &StructureEdge) -> bool {
    match node {
        Notation::Fraction { numerator, denominator, span, .. } => {
            *span == edge.span
                || edge_exists(numerator, edge)
                || edge_exists(denominator, edge)
        }
        Notation::Structured { slots, span, .. } => {
            *span == edge.span || slots.iter().any(|slot| edge_exists(slot, edge))
        }
        Notation::Row(parts) => parts.iter().any(|part| edge_exists(part, edge)),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Cursor positions and tap mapping
// ---------------------------------------------------------------------------

/// The canonical, ordered, unique insertion positions for `text`, in document order. Every
/// structured node contributes an outside before-edge, its slot interiors (each slot is an
/// independent container), and an outside after-edge. Boundary ownership is decided between
/// *effective* neighbouring leaves (rows are transparent), so junction offsets are owned by
/// exactly one structure edge and never duplicated by an adjacent plain stop, regardless of how
/// deeply the structure is nested inside sibling rows. Offsets are non-decreasing and identities
/// are unique, so index navigation is monotone, reversible and cycle-free.
#[must_use]
pub fn insertion_positions(text: &str) -> Vec<Cursor> {
    let tree = notation(text);
    let mut out = Vec::new();
    collect_container(&tree, &mut out);
    // Adjacent text leaves share boundary offsets; those are identical identities. Ownership
    // rules guarantee no non-adjacent duplicates exist (asserted by the traversal tests).
    out.dedup();
    out
}

/// Collect the stops of one editing container: flatten transparent rows, then walk the effective
/// leaves in source order applying boundary ownership between neighbours. Slot interiors are
/// collected as fresh containers, so a slot's first and last stops always exist.
fn collect_container(node: &Notation, out: &mut Vec<Cursor>) {
    let mut leaves: Vec<&Notation> = Vec::new();
    flatten_leaves(node, &mut leaves);
    for (index, leaf) in leaves.iter().enumerate() {
        let span = notation_span(leaf);
        let skip_start = index > 0
            && structure_span(leaves[index - 1])
            .zip(span)
            .is_some_and(|(prev, cur)| prev.end == cur.start);
        let skip_end = leaves
            .get(index + 1)
            .and_then(|next| structure_span(next))
            .zip(span)
            .is_some_and(|(next, cur)| next.start == cur.end);
        match leaf {
            Notation::Text { text, span, atomic, .. } => {
                if text.is_empty() {
                    // An empty slot is always an editable location; never suppress its only stop.
                    out.push(Cursor::at(span.start));
                    continue;
                }
                if *atomic {
                    if !skip_start {
                        out.push(Cursor::at(span.start));
                    }
                    if !skip_end {
                        out.push(Cursor::at(span.end));
                    }
                    continue;
                }
                let mut offset = span.start;
                let mut first = true;
                for ch in text.chars() {
                    if !(first && skip_start) {
                        out.push(Cursor::at(offset));
                    }
                    offset += ch.len_utf8();
                    first = false;
                }
                if !skip_end {
                    out.push(Cursor::at(offset));
                }
            }
            Notation::Fraction { numerator, denominator, span, .. } => {
                out.push(Cursor::edge(*span, EdgeSide::Before));
                collect_container(numerator, out);
                collect_container(denominator, out);
                if !skip_end {
                    out.push(Cursor::edge(*span, EdgeSide::After));
                }
            }
            Notation::Structured { slots, span, .. } => {
                out.push(Cursor::edge(*span, EdgeSide::Before));
                for slot in slots {
                    collect_container(slot, out);
                }
                if !skip_end {
                    out.push(Cursor::edge(*span, EdgeSide::After));
                }
            }
            Notation::Row(_) | Notation::Caret => {}
        }
    }
}

/// Tap mapping: place the caret at the first insertion position at or after the tapped symbol's
/// end, in traversal order. Tapping a function name enters its argument; tapping the last symbol
/// of a slot stays inside that slot; tapping a symbol before a structure lands on its before-edge.
#[must_use]
pub fn cursor_after_symbol(text: &str, span: Span) -> Cursor {
    let positions = insertion_positions(text);
    if positions.is_empty() {
        return Cursor::at(span.end.min(text.len()));
    }
    positions
        .iter()
        .find(|p| p.offset >= span.end)
        .cloned()
        .unwrap_or_else(|| positions.last().expect("non-empty").clone())
}

/// The explicit after-edge cursor of the fraction whose span ends at `offset`, if any.
#[must_use]
pub fn fraction_after(text: &str, offset: usize) -> Option<Cursor> {
    find_fraction_edge(&notation(text), offset, EdgeSide::After)
}

/// The explicit before-edge cursor of the fraction whose span starts at `offset`, if any.
#[must_use]
pub fn fraction_before(text: &str, offset: usize) -> Option<Cursor> {
    find_fraction_edge(&notation(text), offset, EdgeSide::Before)
}

fn find_fraction_edge(node: &Notation, offset: usize, side: EdgeSide) -> Option<Cursor> {
    match node {
        Notation::Fraction { numerator, denominator, span, .. } => {
            let boundary = match side {
                EdgeSide::Before => span.start,
                EdgeSide::After => span.end,
            };
            if boundary == offset {
                return Some(Cursor::edge(*span, side));
            }
            find_fraction_edge(numerator, offset, side)
                .or_else(|| find_fraction_edge(denominator, offset, side))
        }
        Notation::Row(parts) => parts.iter().find_map(|child| find_fraction_edge(child, offset, side)),
        Notation::Structured { slots, .. } => {
            slots.iter().find_map(|slot| find_fraction_edge(slot, offset, side))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Bound index variables (summation / product scope)
// ---------------------------------------------------------------------------

/// The index variable bound at `offset` (innermost enclosing body scope), if any.
#[must_use]
pub fn bound_index_at(text: &str, offset: usize) -> Option<char> {
    big_op_index(&calc_parser::parse_editing(text), offset)
}

fn big_op_index(expr: &Expr, offset: usize) -> Option<char> {
    match expr {
        Expr::BigOp { index, lower, upper, body, .. } => {
            if let Some(inner) = big_op_index(body, offset) {
                return Some(inner);
            }
            let body_span = body.span();
            if offset >= body_span.start
                && offset <= body_span.end
                && let Expr::Variable { name, .. } = index.as_ref()
            {
                return Some(*name);
            }
            big_op_index(index, offset)
                .or_else(|| big_op_index(lower, offset))
                .or_else(|| big_op_index(upper, offset))
        }
        Expr::Binary { lhs, rhs, .. } => big_op_index(lhs, offset).or_else(|| big_op_index(rhs, offset)),
        Expr::Neg { operand, .. } => big_op_index(operand, offset),
        Expr::Seq { items, .. } => items.iter().find_map(|item| big_op_index(item, offset)),
        Expr::Call { arg, .. } => big_op_index(arg, offset),
        Expr::Derivative { variable, order, operand, .. } => big_op_index(variable, offset)
            .or_else(|| order.as_deref().and_then(|o| big_op_index(o, offset)))
            .or_else(|| big_op_index(operand, offset)),
        Expr::Differential { variable, .. } => big_op_index(variable, offset),
        _ => None,
    }
}

fn child_exprs(expr: &Expr) -> Vec<&Expr> {
    match expr {
        Expr::Binary { lhs, rhs, .. } => vec![lhs.as_ref(), rhs.as_ref()],
        Expr::Neg { operand, .. } => vec![operand.as_ref()],
        Expr::Call { arg, .. } => vec![arg.as_ref()],
        Expr::BigOp { index, lower, upper, body, .. } => {
            vec![index.as_ref(), lower.as_ref(), upper.as_ref(), body.as_ref()]
        }
        Expr::Derivative { variable, order, operand, .. } => {
            let mut v = vec![variable.as_ref()];
            if let Some(order) = order {
                v.push(order.as_ref());
            }
            v.push(operand.as_ref());
            v
        }
        Expr::Differential { variable, .. } => vec![variable.as_ref()],
        Expr::Seq { items, .. } => items.iter().collect(),
        _ => vec![],
    }
}

fn contains(span: Span, offset: usize) -> bool {
    offset >= span.start && offset <= span.end
}

/// The innermost big operator whose span contains `offset`.
fn innermost_big_op(expr: &Expr, offset: usize) -> Option<&Expr> {
    let mut best: Option<&Expr> = None;
    fn rec<'a>(expr: &'a Expr, offset: usize, best: &mut Option<&'a Expr>) {
        if let Expr::BigOp { span, .. } = expr
            && contains(*span, offset)
        {
            let better = best.is_none_or(|b| span.end - span.start < b.span().end - b.span().start);
            if better {
                *best = Some(expr);
            }
        }
        for child in child_exprs(expr) {
            rec(child, offset, best);
        }
    }
    rec(expr, offset, &mut best);
    best
}

/// The index context at `offset`, for the dedicated index key.
#[must_use]
pub fn index_context(text: &str, offset: usize) -> IndexContext {
    let tree = calc_parser::parse_editing(text);
    let Some(Expr::BigOp { index, body, span, .. }) = innermost_big_op(&tree, offset) else {
        return IndexContext::None;
    };
    let op = *span;
    let name_of = |e: &Expr| match e {
        Expr::Variable { name, .. } => Some(*name),
        _ => None,
    };
    if contains(index.span(), offset) {
        IndexContext::IndexSlot { name: name_of(index), op }
    } else if contains(body.span(), offset) {
        IndexContext::Body { name: big_op_index(&tree, offset), op }
    } else {
        IndexContext::Limit { name: big_op_index(&tree, offset), op }
    }
}

/// The binder a rename/restore at `offset` targets: the big op whose index slot contains the
/// offset (editing the declaration), else the innermost big op whose body contains it.
fn target_binder(expr: &Expr, offset: usize) -> Option<&Expr> {
    let mut idx: Option<&Expr> = None;
    let mut body: Option<&Expr> = None;
    fn rec<'a>(expr: &'a Expr, offset: usize, idx: &mut Option<&'a Expr>, body: &mut Option<&'a Expr>) {
        if let Expr::BigOp { index, body: b, span, .. } = expr {
            let width = span.end - span.start;
            if contains(index.span(), offset)
                && idx.is_none_or(|c| width < c.span().end - c.span().start)
            {
                *idx = Some(expr);
            }
            if contains(b.span(), offset)
                && body.is_none_or(|c| width < c.span().end - c.span().start)
            {
                *body = Some(expr);
            }
        }
        for child in child_exprs(expr) {
            rec(child, offset, idx, body);
        }
    }
    rec(expr, offset, &mut idx, &mut body);
    idx.or(body)
}

/// Whether `c` may be used as a bound index letter (not a reserved constant/template).
fn is_index_letter(c: char) -> bool {
    c.is_ascii_alphabetic() && !matches!(c.to_ascii_lowercase(), 'e' | 'i' | 'd')
}

/// Collect the variable spans inside `body` that resolve to the target binder, plus the names of
/// references that resolve elsewhere (used for capture avoidance). Nested index declarations are
/// skipped; nested bodies push their own binder.
fn collect_refs(
    expr: &Expr,
    target_body: Span,
    scope: &mut Vec<(char, Span)>,
    refs: &mut Vec<Span>,
    others: &mut Vec<char>,
) {
    match expr {
        Expr::Variable { name, span } => {
            let resolved = scope.iter().rev().find(|(n, _)| n == name);
            match resolved {
                Some((_, body)) if *body == target_body => refs.push(*span),
                _ => others.push(*name),
            }
        }
        Expr::BigOp { index, lower, upper, body, .. } => {
            collect_refs(lower, target_body, scope, refs, others);
            collect_refs(upper, target_body, scope, refs, others);
            let inner = match index.as_ref() {
                Expr::Variable { name, .. } => Some(*name),
                _ => None,
            };
            if let Some(n) = inner {
                scope.push((n, body.span()));
            }
            collect_refs(body, target_body, scope, refs, others);
            if inner.is_some() {
                scope.pop();
            }
        }
        _ => {
            for child in child_exprs(expr) {
                collect_refs(child, target_body, scope, refs, others);
            }
        }
    }
}

/// Rename the bound index targeted at `offset`, rewriting exactly the references that resolve to
/// it. Returns the new text, or `None` if there is no binder, the letter is reserved, or the
/// rename would capture another binder's references.
#[must_use]
pub fn rename_bound_index(text: &str, offset: usize, new: char) -> Option<String> {
    if !is_index_letter(new) {
        return None;
    }
    let tree = calc_parser::parse_editing(text);
    let target = target_binder(&tree, offset)?;
    let Expr::BigOp { index, body, span, .. } = target else {
        return None;
    };
    let Expr::Variable { name: old, .. } = index.as_ref() else {
        return None;
    };
    if *old == new {
        return Some(text.to_string());
    }
    // Enclosing binders (outermost first) whose body contains the target.
    let mut outer: Vec<(char, Span)> = Vec::new();
    fn enc<'a>(expr: &'a Expr, target: Span, out: &mut Vec<(char, Span)>) {
        if let Expr::BigOp { index, body, span, .. } = expr
            && *span != target
            && contains(body.span(), target.start)
            && let Expr::Variable { name, .. } = index.as_ref()
        {
            out.push((*name, body.span()));
        }
        for child in child_exprs(expr) {
            enc(child, target, out);
        }
    }
    enc(&tree, *span, &mut outer);
    outer.sort_by_key(|(_, b)| b.start);

    let mut scope = outer;
    scope.push((*old, body.span()));
    let mut refs = Vec::new();
    let mut others = Vec::new();
    collect_refs(body, body.span(), &mut scope, &mut refs, &mut others);
    if others.contains(&new) {
        return None;
    }

    let mut edits: Vec<Span> = vec![index.span()];
    edits.extend(refs);
    edits.sort_by_key(|s| std::cmp::Reverse(s.start));
    let mut next = text.to_string();
    for s in edits {
        next.replace_range(s.start..s.end, &new.to_string());
    }
    Some(next)
}

/// Fill a deleted (hole) index slot targeted at `offset` with `letter`. Returns the new text and
/// the insertion offset, or `None` if the target index is not a hole.
#[must_use]
pub fn restore_index(text: &str, offset: usize, letter: char) -> Option<(String, usize)> {
    if !is_index_letter(letter) {
        return None;
    }
    let tree = calc_parser::parse_editing(text);
    let target = target_binder(&tree, offset)?;
    let Expr::BigOp { index, .. } = target else {
        return None;
    };
    if let Expr::Hole { span } = index.as_ref() {
        let at = span.start;
        let mut next = text.to_string();
        next.insert(at, letter);
        Some((next, at))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Structure-preserving insertion and atomic deletion
// ---------------------------------------------------------------------------

fn is_operand_start(ch: char) -> bool {
    ch.is_ascii_digit() || ch == '.' || ch.is_ascii_alphabetic() || ch == '('
}

fn is_operand_end(ch: char) -> bool {
    ch.is_ascii_digit() || ch == '.' || ch.is_ascii_alphabetic() || ch == ')'
}

/// All proper slot-region spans (fraction operands, power base/exponent, call argument, big-op
/// slots, derivative slots). Used to protect insertion at region boundaries.
fn regions(expr: &Expr) -> Vec<Span> {
    let mut out = Vec::new();
    fn rec(expr: &Expr, out: &mut Vec<Span>) {
        match expr {
            Expr::Binary { op, lhs, rhs, .. } => {
                if matches!(op, BinaryOp::Div | BinaryOp::Pow) {
                    out.push(lhs.span());
                    out.push(rhs.span());
                }
                rec(lhs, out);
                rec(rhs, out);
            }
            Expr::Call { arg, .. } => {
                out.push(arg.span());
                rec(arg, out);
            }
            Expr::BigOp { index, lower, upper, body, .. } => {
                for c in [index, lower, upper, body] {
                    out.push(c.span());
                    rec(c, out);
                }
            }
            Expr::Derivative { variable, order, operand, .. } => {
                out.push(variable.span());
                rec(variable, out);
                if let Some(order) = order {
                    out.push(order.span());
                    rec(order, out);
                }
                out.push(operand.span());
                rec(operand, out);
            }
            Expr::Differential { variable, .. } => {
                out.push(variable.span());
                rec(variable, out);
            }
            _ => {
                for child in child_exprs(expr) {
                    rec(child, out);
                }
            }
        }
    }
    rec(expr, &mut out);
    out
}

/// Spans of call arguments. An operator inserted at the end of a call argument is already
/// protected by the call's own parentheses, so it must not be wrapped again — wrapping would
/// produce redundant double parentheses like `sin((5+6))` instead of `sin(5+6)`. A fraction
/// numerator/denominator *inside* the argument is a different (inner) region and is still wrapped.
fn call_arg_regions(expr: &Expr) -> Vec<Span> {
    let mut out = Vec::new();
    fn rec(expr: &Expr, out: &mut Vec<Span>) {
        if let Expr::Call { arg, .. } = expr {
            out.push(arg.span());
        }
        for child in child_exprs(expr) {
            rec(child, out);
        }
    }
    rec(expr, &mut out);
    out
}

/// The innermost region containing `cursor` (operator insertion protection). A caret anywhere
/// inside a fraction component, power operand or structured slot — at its start, in its middle
/// or at its end — selects that region, so an inserted operator stays in the active subtree
/// instead of being re-associated into the parent expression by precedence. Regions containing
/// the caret are nested; the smallest (tie: rightmost start) is the active one. When a region
/// ends at the caret this picks exactly the region the previous end-match rule picked, so all
/// previously protected insertions are unchanged.
fn innermost_region(expr: &Expr, cursor: usize) -> Option<Span> {
    regions(expr)
        .into_iter()
        .filter(|s| s.start <= cursor && cursor <= s.end)
        .min_by_key(|s| (s.end - s.start, std::cmp::Reverse(s.start)))
}

/// The smallest region containing `node` (its parent slot), used for edge-aware insertion.
fn containing_region(expr: &Expr, node: Span) -> Option<Span> {
    regions(expr)
        .into_iter()
        .filter(|s| s.start <= node.start && node.end <= s.end)
        .min_by_key(|s| s.end - s.start)
}

fn wrap(text: &str, a: usize, b: usize) -> String {
    let mut next = text.to_string();
    next.insert(b, ')');
    next.insert(a, '(');
    next
}

/// Insert `payload` at the caret, protecting structure. Returns the new text, the new caret
/// offset, and the length of the inserted payload (excluding any wrapping parens).
///
/// * Interior caret: an operator anywhere inside an open region (start, middle or end) wraps that
///   region so the operator stays inside it (`1234/4567` + `+` after `2` → `(12+34)/4567`,
///   `2^3` + `+` → `2^(3+)`). A region already wrapped in parentheses is edited in place, and a
///   call argument is already bounded by the call's parentheses, so neither is wrapped again
///   (`sin(5)` + `+` → `sin(5+)`).
/// * Outside edge: the insert stays outside the node — auto-multiplying an operand, wrapping the
///   node for `^`, or wrapping the parent slot when the node is last in it.
fn splice(text: &str, caret: &Cursor, payload: &str, is_template: bool) -> (String, usize, usize) {
    let offset = caret.offset;
    let tree = calc_parser::parse_editing(text);
    let starts_operand = payload.chars().next().is_some_and(is_operand_start);

    let Some(edge) = &caret.edge else {
        let mut payload = payload.to_string();
        if is_template
            && starts_operand
            && offset > 0
            && text[..offset].chars().next_back().is_some_and(is_operand_end)
        {
            payload.insert(0, '*');
        }
        if payload.contains(['+', '-', '*', '/', '^'])
            && let Some(region) = innermost_region(&tree, offset)
            && !call_arg_regions(&tree).contains(&region)
        {
            let region_text = &text[region.start..region.end];
            if region_text.starts_with('(')
                && region_text.ends_with(')')
                && outer_parens_match(region_text)
            {
                // The component is already grouped: insert inside the existing parentheses so
                // no redundant grouping is added and the caret does not shift.
                let at = offset.clamp(region.start + 1, region.end - 1);
                let mut next = text.to_string();
                next.insert_str(at, &payload);
                return (next, at + payload.len(), payload.len());
            }
            let next = wrap(text, region.start, region.end);
            let at = offset + 1;
            let mut next = next;
            next.insert_str(at, &payload);
            return (next, at + payload.len(), payload.len());
        }
        let mut next = text.to_string();
        next.insert_str(offset, &payload);
        return (next, offset + payload.len(), payload.len());
    };

    let node = edge.span;
    let region = containing_region(&tree, node);
    let mut payload = payload.to_string();

    match edge.side {
        EdgeSide::Before => {
            if let Some(region) = region
                && region.start == offset
            {
                let (next, at) = if text.as_bytes().get(region.start) == Some(&b'(') {
                    (text.to_string(), region.start + 1)
                } else {
                    (wrap(text, region.start, region.end), region.start + 1)
                };
                let node_start = node.start + usize::from(next.len() != text.len());
                if starts_operand && next[node_start..].chars().next().is_some_and(is_operand_start) {
                    payload.push('*');
                }
                let mut next = next;
                next.insert_str(at, &payload);
                return (next, at + payload.len(), payload.len());
            }
            if starts_operand && text[node.start..].chars().next().is_some_and(is_operand_start) {
                payload.push('*');
            }
            let mut next = text.to_string();
            next.insert_str(offset, &payload);
            (next, offset + payload.len(), payload.len())
        }
        EdgeSide::After => {
            if let Some(region) = region
                && region.end == offset
            {
                let next = wrap(text, region.start, region.end);
                let at = offset + 1;
                if starts_operand && next[..at].chars().next_back().is_some_and(is_operand_end) {
                    payload.insert(0, '*');
                }
                let mut next = next;
                next.insert_str(at, &payload);
                return (next, at + payload.len(), payload.len());
            }
            if payload.starts_with('^') {
                let next = wrap(text, node.start, node.end);
                let at = node.end + 2;
                let mut next = next;
                next.insert_str(at, &payload);
                return (next, at + payload.len(), payload.len());
            }
            if starts_operand && offset > 0 && text[..offset].chars().next_back().is_some_and(is_operand_end) {
                payload.insert(0, '*');
            }
            let mut next = text.to_string();
            next.insert_str(offset, &payload);
            (next, offset + payload.len(), payload.len())
        }
    }
}

/// The first empty slot (hole) within `[lo, hi]`, used to place the caret after a template.
fn first_hole_in(expr: &Expr, lo: usize, hi: usize) -> Option<usize> {
    if let Expr::Hole { span } = expr
        && span.start >= lo
        && span.start <= hi
    {
        return Some(span.start);
    }
    let mut best: Option<usize> = None;
    for child in child_exprs(expr) {
        if let Some(at) = first_hole_in(child, lo, hi) {
            best = Some(best.map_or(at, |b: usize| b.min(at)));
        }
    }
    best
}

/// What a structural backspace/delete should do at the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeleteAction {
    Range(usize, usize),
    Move(usize),
    Char,
}

fn delete_action(expr: &Expr, caret: &Cursor, forward: bool) -> DeleteAction {
    // An outside edge deletes the whole node it belongs to (atomic structure removal).
    if let Some(edge) = &caret.edge {
        let node = find_node(expr, edge.span);
        if let Some(node) = node {
            let span = node.span();
            if (!forward && edge.side == EdgeSide::After)
                || (forward && edge.side == EdgeSide::Before)
            {
                return DeleteAction::Range(span.start, span.end);
            }
        }
    }
    delete_action_at(expr, caret.offset, forward)
}

fn find_node(expr: &Expr, span: Span) -> Option<&Expr> {
    if expr.span() == span
        && matches!(
            expr,
            Expr::Binary { op: BinaryOp::Div | BinaryOp::Pow, .. }
                | Expr::Call { .. }
                | Expr::BigOp { .. }
                | Expr::Derivative { .. }
                | Expr::Differential { .. }
        )
    {
        return Some(expr);
    }
    child_exprs(expr).into_iter().find_map(|c| find_node(c, span))
}

fn delete_action_at(expr: &Expr, cursor: usize, forward: bool) -> DeleteAction {
    match expr {
        Expr::Constant { span, .. } | Expr::Infinity { span } => {
            if (!forward && cursor == span.end) || (forward && cursor == span.start) {
                DeleteAction::Range(span.start, span.end)
            } else {
                DeleteAction::Char
            }
        }
        Expr::Call { arg, name_span, span, .. } => {
            template_action(*span, *name_span, &[arg.as_ref()], true, cursor, forward)
        }
        Expr::Differential { variable, name_span, span } => {
            template_action(*span, *name_span, &[variable.as_ref()], true, cursor, forward)
        }
        Expr::Derivative { variable, order, operand, name_span, span, .. } => {
            let mut slots: Vec<&Expr> = vec![variable.as_ref()];
            if let Some(order) = order {
                slots.push(order.as_ref());
            }
            slots.push(operand.as_ref());
            template_action(*span, *name_span, &slots, false, cursor, forward)
        }
        Expr::BigOp { index, lower, upper, body, name_span, span, .. } => template_action(
            *span,
            *name_span,
            &[index.as_ref(), lower.as_ref(), upper.as_ref(), body.as_ref()],
            false,
            cursor,
            forward,
        ),
        Expr::Binary { op: BinaryOp::Pow, lhs, rhs, .. } => {
            // The `^` skeleton is atomic at its immediate boundaries: step over it rather than
            // corrupting the power; interior edits recurse into the base/exponent.
            let left = lhs.span();
            let right = rhs.span();
            if !forward && cursor == right.start {
                return DeleteAction::Move(left.end);
            }
            if forward && cursor == left.end {
                return DeleteAction::Move(right.start);
            }
            let a = delete_action_at(lhs, cursor, forward);
            if a != DeleteAction::Char { a } else { delete_action_at(rhs, cursor, forward) }
        }
        Expr::Neg { operand, .. } => delete_action_at(operand, cursor, forward),
        Expr::Binary { lhs, rhs, .. } => {
            let left = delete_action_at(lhs, cursor, forward);
            if left != DeleteAction::Char { left } else { delete_action_at(rhs, cursor, forward) }
        }
        Expr::Seq { items, .. } => {
            for item in items {
                let action = delete_action_at(item, cursor, forward);
                if action != DeleteAction::Char {
                    return action;
                }
            }
            DeleteAction::Char
        }
        _ => DeleteAction::Char,
    }
}

fn template_action(
    span: Span,
    name_span: Span,
    slots: &[&Expr],
    single_arg: bool,
    cursor: usize,
    forward: bool,
) -> DeleteAction {
    if forward {
        if cursor == span.start || cursor <= name_span.end {
            return DeleteAction::Range(span.start, span.end);
        }
    } else if cursor == span.end || cursor <= name_span.end {
        return DeleteAction::Range(span.start, span.end);
    }
    for (index, slot) in slots.iter().enumerate() {
        let s = slot.span();
        if forward {
            if cursor == s.end {
                return DeleteAction::Range(span.start, span.end);
            }
            if s.start <= cursor && cursor < s.end {
                return delete_action_at(slot, cursor, forward);
            }
        } else {
            if cursor == s.start {
                if single_arg && matches!(slot, Expr::Hole { .. }) {
                    return DeleteAction::Range(span.start, span.end);
                }
                if index == 0 {
                    return DeleteAction::Move(span.start);
                }
                return DeleteAction::Move(slots[index - 1].span().end);
            }
            if s.start < cursor && cursor <= s.end {
                return delete_action_at(slot, cursor, forward);
            }
        }
    }
    DeleteAction::Range(span.start, span.end)
}

#[cfg(test)]
mod tests {
    use super::{
        Cursor, EdgeSide, InputBuffer, Notation, Outcome, Precision, StructKind, TokenClass,
        bound_index_at, cursor_after_symbol, editable_notation, evaluate, index_context,
        insertion_positions, notation, rename_bound_index, restore_index,
    };
    use calc_domain::Span;

    fn flatten(node: &Notation, out: &mut String) {
        match node {
            Notation::Text { text, .. } => out.push_str(text),
            Notation::Row(parts) => {
                for part in parts {
                    flatten(part, out);
                }
            }
            Notation::Fraction { numerator, denominator, .. } => {
                out.push('(');
                flatten(numerator, out);
                out.push_str(")/(");
                flatten(denominator, out);
                out.push(')');
            }
            Notation::Structured { slots, .. } => {
                for slot in slots {
                    flatten(slot, out);
                }
            }
            Notation::Caret => out.push('|'),
        }
    }

    fn flat(node: &Notation) -> String {
        let mut out = String::new();
        flatten(node, &mut out);
        out
    }

    fn buffer(text: &str) -> InputBuffer {
        let mut buffer = InputBuffer::new();
        buffer.replace(text);
        buffer
    }

    /// Walk right `n` times then left `n` times; assert positions are unique, offsets monotonic,
    /// both ends are reached, and there is no cycle.
    fn assert_traversable(text: &str) {
        let positions = insertion_positions(text);
        let unique: std::collections::HashSet<_> = positions.iter().collect();
        assert_eq!(unique.len(), positions.len(), "{text}: duplicate positions");
        for w in positions.windows(2) {
            assert!(w[0].offset <= w[1].offset, "{text}: offsets not monotonic");
        }
        let mut b = buffer(text);
        b.home();
        let mut seen = vec![b.caret()];
        for _ in 0..positions.len() + 4 {
            b.move_right();
            seen.push(b.caret());
        }
        assert_eq!(b.caret(), *positions.last().unwrap(), "{text}: right end");
        assert!(b.at_end());
        for _ in 0..positions.len() + 4 {
            b.move_left();
        }
        assert_eq!(b.caret(), *positions.first().unwrap(), "{text}: left end");
        assert!(b.at_start());
        // No repeated position before the clamp tail.
        let walk = &seen[..positions.len()];
        let set: std::collections::HashSet<_> = walk.iter().collect();
        assert_eq!(set.len(), walk.len(), "{text}: cycle detected");
    }

    #[test]
    fn division_lowers_to_a_fraction() {
        assert!(matches!(notation("125/8"), Notation::Fraction { .. }));
    }

    #[test]
    fn empty_denominator_is_an_editable_slot() {
        assert!(matches!(notation("5/"), Notation::Fraction { .. }));
        assert!(insertion_positions("5/").iter().any(|p| p.offset == 2));
    }

    #[test]
    fn functions_lower_to_structured_call() {
        let Notation::Structured { kind, slots, .. } = notation("sin(5)") else {
            panic!("expected a structured call");
        };
        assert!(matches!(kind, StructKind::Call(_)));
        assert_eq!(slots.len(), 1);
    }

    #[test]
    fn constants_are_atomic_leaves() {
        assert!(matches!(
            notation("pi"),
            Notation::Text { atomic: true, class: TokenClass::Constant, .. }
        ));
        let positions = insertion_positions("pi");
        assert_eq!(positions.len(), 2);
        assert_eq!(positions[0].offset, 0);
        assert_eq!(positions[1].offset, 2);
    }

    #[test]
    fn power_lowers_to_structured_power() {
        assert!(matches!(
            notation("2^3"),
            Notation::Structured { kind: StructKind::Power, .. }
        ));
    }

    #[test]
    fn summation_has_four_editable_slots() {
        let Notation::Structured { kind, slots, .. } = notation("sum(k,1,n,k^2)") else {
            panic!("expected a summation");
        };
        assert_eq!(kind, StructKind::Sum);
        assert_eq!(slots.len(), 4);
    }

    #[test]
    fn tap_on_function_name_enters_argument() {
        let caret = cursor_after_symbol("sin(5)", Span::new(0, 3));
        assert_eq!(caret.offset, 4);
        assert!(caret.edge.is_none());
    }

    #[test]
    fn inserting_template_lands_in_first_empty_slot() {
        let mut buffer = InputBuffer::new();
        buffer.insert_template("sin()");
        assert_eq!(buffer.text(), "sin()");
        assert_eq!(buffer.cursor(), 4);
    }

    #[test]
    fn inserting_sum_lands_in_empty_upper_limit() {
        let mut buffer = InputBuffer::new();
        buffer.insert_template("sum(k,1,,)");
        assert_eq!(buffer.text(), "sum(k,1,,)");
        assert_eq!(buffer.cursor(), 8);
    }

    #[test]
    fn template_after_operand_auto_multiplies() {
        let mut buffer = buffer("2");
        buffer.insert_template("pi");
        assert_eq!(buffer.text(), "2*pi");
    }

    #[test]
    fn backspace_cannot_corrupt_function_name() {
        let mut buffer = buffer("sin(5)");
        buffer.backspace();
        assert_eq!(buffer.text(), "");
    }

    #[test]
    fn backspace_in_empty_argument_removes_function() {
        let mut buffer = InputBuffer::new();
        buffer.insert_template("sin()");
        buffer.backspace();
        assert_eq!(buffer.text(), "");
    }

    #[test]
    fn backspace_at_nonempty_argument_start_exits_left() {
        let mut buffer = buffer("sin(5)");
        buffer.set_cursor(4);
        buffer.backspace();
        assert_eq!(buffer.text(), "sin(5)");
        assert_eq!(buffer.cursor(), 0);
    }

    #[test]
    fn backspace_inside_argument_deletes_one_char() {
        let mut buffer = buffer("sin(52)");
        buffer.set_cursor(6);
        buffer.backspace();
        assert_eq!(buffer.text(), "sin(5)");
    }

    #[test]
    fn forward_delete_at_argument_end_removes_function() {
        let mut buffer = buffer("sin(5)");
        buffer.set_cursor(5);
        buffer.delete_forward();
        assert_eq!(buffer.text(), "");
    }

    #[test]
    fn constant_is_removed_as_a_whole() {
        let mut buffer = buffer("2*pi");
        buffer.backspace();
        assert_eq!(buffer.text(), "2*");
    }

    #[test]
    fn navigation_enters_and_exits_call() {
        let mut buffer = buffer("sin(5)");
        buffer.home();
        assert_eq!(buffer.cursor(), 0);
        buffer.move_right();
        assert_eq!(buffer.cursor(), 4);
        buffer.move_right();
        assert_eq!(buffer.cursor(), 5);
        buffer.move_right();
        assert_eq!(buffer.cursor(), 6);
        buffer.move_left();
        assert_eq!(buffer.cursor(), 5);
    }

    #[test]
    fn nested_function_argument_is_editable() {
        let mut buffer = InputBuffer::new();
        buffer.insert_template("sin()");
        buffer.insert_template("cos()");
        assert_eq!(buffer.text(), "sin(cos())");
        assert_eq!(buffer.cursor(), 8);
    }

    #[test]
    fn fraction_inside_function_argument_is_protected() {
        let mut buffer = buffer("sin(1/2)");
        buffer.set_cursor(7);
        buffer.insert("+");
        assert_eq!(buffer.text(), "sin(1/(2+))");
    }

    #[test]
    fn call_argument_operator_does_not_add_redundant_parens() {
        let mut buffer = InputBuffer::new();
        buffer.insert_template("sin()");
        buffer.insert("5");
        buffer.insert("+");
        buffer.insert("6");
        assert_eq!(buffer.text(), "sin(5+6)");
    }

    #[test]
    fn caret_rendered_inside_argument() {
        assert!(flat(&editable_notation("sin(5)", 4)).contains('|'));
    }

    #[test]
    fn evaluate_reports_unsupported_for_derivatives() {
        let outcome = evaluate("diff(x,x^2)", Precision::default());
        assert!(outcome.is_error());
        assert!(outcome.text().contains("not supported"));
    }

    #[test]
    fn evaluate_computes_finite_sum() {
        assert_eq!(
            evaluate("sum(k,1,10,k)", Precision::default()),
            Outcome::Value("55".to_string())
        );
    }

    #[test]
    fn power_and_trig_evaluate_through_application() {
        assert_eq!(evaluate("2^10", Precision::default()), Outcome::Value("1024".to_string()));
        assert_eq!(evaluate("sin(0)", Precision::default()), Outcome::Value("0".to_string()));
        assert_eq!(evaluate("sin(pi)", Precision::default()), Outcome::Value("0".to_string()));
    }

    #[test]
    fn power_template_after_number_does_not_auto_multiply() {
        let mut buffer = buffer("2");
        buffer.insert_template("^2");
        assert_eq!(buffer.text(), "2^2");
        assert_eq!(evaluate(buffer.text(), Precision::default()), Outcome::Value("4".to_string()));
    }

    #[test]
    fn power_template_after_fraction_stays_in_the_denominator() {
        let mut buffer = buffer("1/2");
        buffer.set_cursor(3);
        buffer.insert_template("^2");
        assert_eq!(buffer.text(), "1/(2^2)");
        assert_eq!(evaluate(buffer.text(), Precision::default()), Outcome::Value("0.25".to_string()));
    }

    #[test]
    fn exponent_grows_into_a_fraction() {
        let mut buffer = InputBuffer::new();
        buffer.insert("2");
        buffer.insert("^");
        buffer.insert("5");
        buffer.insert("/");
        buffer.insert("8");
        assert_eq!(buffer.text(), "2^(5/8)");
        let Notation::Structured { kind: StructKind::Power, slots, .. } = notation(buffer.text()) else {
            panic!("expected a power");
        };
        assert!(matches!(slots[1], Notation::Fraction { .. }));
        assert!(!evaluate(buffer.text(), Precision::default()).is_error());
    }

    #[test]
    fn exponent_grows_with_operators_and_functions() {
        let mut buffer = buffer("2^3");
        buffer.set_cursor(3);
        buffer.insert("+");
        buffer.insert("4");
        assert_eq!(buffer.text(), "2^(3+4)");
        assert_eq!(evaluate(buffer.text(), Precision::default()), Outcome::Value("128".to_string()));

        let mut nested = InputBuffer::new();
        nested.insert("x");
        nested.insert("^");
        nested.insert_template("sin()");
        nested.insert("y");
        nested.insert("+");
        nested.insert("1");
        assert_eq!(nested.text(), "x^sin(y+1)");
    }

    #[test]
    fn scientific_e_key_continues_a_numeric_literal() {
        let mut buffer = InputBuffer::new();
        buffer.insert("0.879");
        buffer.insert_e();
        assert_eq!(buffer.text(), "0.879e");
        buffer.insert("-");
        buffer.insert("31");
        assert_eq!(buffer.text(), "0.879e-31");
        assert!(!evaluate(buffer.text(), Precision::default()).is_error());
    }

    #[test]
    fn scientific_e_elsewhere_inserts_euler() {
        let mut after_call = buffer("sin(5)");
        after_call.insert_e();
        assert_eq!(after_call.text(), "sin(5)*e");
        let mut after_operator = buffer("2*");
        after_operator.insert_e();
        assert_eq!(after_operator.text(), "2*e");
    }

    #[test]
    fn scientific_number_displays_as_number_not_invalid() {
        fn all_numbers(node: &Notation) -> bool {
            match node {
                Notation::Text { class, .. } => *class == TokenClass::Number,
                Notation::Row(parts) => parts.iter().all(all_numbers),
                _ => false,
            }
        }
        assert!(all_numbers(&notation("0.879e-31")));
    }

    #[test]
    fn toggle_sign_handles_scientific_notation() {
        let mut buffer = buffer("0.879e-31");
        buffer.toggle_sign();
        assert_eq!(buffer.text(), "-0.879e-31");
        buffer.toggle_sign();
        assert_eq!(buffer.text(), "0.879e-31");
    }

    #[test]
    fn bound_index_is_offered_inside_the_body_and_inserts() {
        let mut buffer = InputBuffer::new();
        buffer.insert_template("sum(k,1,,)");
        buffer.insert("5");
        buffer.set_cursor(10);
        assert_eq!(bound_index_at(buffer.text(), buffer.cursor()), Some('k'));
        buffer.insert_template("k");
        assert_eq!(buffer.text(), "sum(k,1,5,k)");
        assert_eq!(evaluate(buffer.text(), Precision::default()), Outcome::Value("15".to_string()));
    }

    #[test]
    fn bound_index_resolves_the_innermost_scope() {
        let text = "sum(k,1,3,sum(j,1,2,k+j))";
        assert_eq!(bound_index_at(text, 21), Some('j'));
        assert_eq!(evaluate(text, Precision::default()), Outcome::Value("21".to_string()));
    }

    // ---- Nested cursor navigation (issues 2 & 3) -----------------------------

    #[test]
    fn nested_powers_and_fractions_are_fully_traversable() {
        for text in [
            "2^(1/2)",
            "2^(1/(3+4))",
            "2^((1/2)+3)",
            "(1/2)^3",
            "2^((1/2)^(3/4))",
            "2^(5)",
            "2^5",
            "sin(5)",
            "(1/2)+3",
            "123/456",
            "sum(k,1,10,k)",
            "2^(3+4)",
            "sin(1/2)",
            "2^(sin(1/2))",
        ] {
            assert_traversable(text);
        }
    }

    #[test]
    fn cursor_can_exit_an_exponent() {
        let mut b = buffer("2^5");
        b.end();
        // The last position is the outside after-edge of the power, distinct from exponent end.
        let last = b.caret();
        assert!(last.edge.is_some());
        assert_eq!(last.edge.as_ref().unwrap().side, EdgeSide::After);
        // Typing an operator there stays outside the power.
        b.insert("+");
        assert_eq!(b.text(), "2^5+");
    }

    #[test]
    fn fraction_in_exponent_has_no_cycle() {
        let mut b = buffer("2^(1/2)");
        b.home();
        let mut offsets = vec![b.cursor()];
        for _ in 0..12 {
            b.move_right();
            offsets.push(b.cursor());
        }
        // Strictly non-decreasing and reaches the end; never returns to an earlier offset.
        for w in offsets.windows(2) {
            assert!(w[0] <= w[1]);
        }
        assert_eq!(*offsets.last().unwrap(), 7);
        assert!(b.at_end());
    }

    #[test]
    fn insertion_inside_exponent_lands_structurally() {
        let mut b = buffer("2^(5+3)");
        b.set_cursor(4); // after the '5' inside the exponent
        b.insert("9");
        assert_eq!(b.text(), "2^(59+3)");
    }

    #[test]
    fn after_power_operand_insert_auto_multiplies() {
        let mut b = buffer("2^5");
        b.end();
        b.insert("6");
        assert_eq!(b.text(), "2^5*6");
        // (2^5) * 6 = 32 * 6 = 192.
        assert_eq!(evaluate(b.text(), Precision::default()), Outcome::Value("192".to_string()));
    }

    #[test]
    fn after_power_caret_wraps_for_tighter_operator() {
        let mut b = buffer("2^5");
        b.end();
        b.insert("^");
        assert_eq!(b.text(), "(2^5)^");
    }

    #[test]
    fn after_fraction_inside_exponent_stays_inside() {
        let mut b = buffer("2^(1/2)");
        // Place the caret on the after-edge of the inner fraction (inside the exponent).
        let positions = insertion_positions(b.text());
        let frac_after = positions
            .iter()
            .find(|p| p.edge.as_ref().is_some_and(|e| e.side == EdgeSide::After && e.span == Span::new(2, 7)))
            .unwrap()
            .clone();
        b.set_caret(frac_after);
        b.insert("+");
        assert_eq!(b.text(), "2^((1/2)+)");
    }

    #[test]
    fn backspace_at_power_boundary_does_not_corrupt() {
        let mut b = buffer("2^(1/2)");
        b.set_cursor(3); // exponent start (after '^' and the invisible paren)
        b.backspace();
        // Steps over the skeleton instead of deleting '^'.
        assert!(b.text().contains('^'));
    }

    // ---- Touch hit-testing mapping (issue 6) ---------------------------------

    #[test]
    fn tap_inside_exponent_places_caret_after_symbol() {
        // "2^(5+3)": the '5' is at 3..4.
        let caret = cursor_after_symbol("2^(5+3)", Span::new(3, 4));
        assert_eq!(caret.offset, 4);
        assert!(caret.edge.is_none());
    }

    #[test]
    fn tap_on_base_stays_in_base() {
        let caret = cursor_after_symbol("2^(5+3)", Span::new(0, 1));
        assert_eq!(caret.offset, 1);
        assert!(caret.edge.is_none());
    }

    #[test]
    fn tap_inside_function_argument() {
        // "sin(2+3)": '2' at 4..5.
        let caret = cursor_after_symbol("sin(2+3)", Span::new(4, 5));
        assert_eq!(caret.offset, 5);
    }

    #[test]
    fn tap_inside_sum_body() {
        // "sum(k,1,3,k^2)": body 'k' at 10..11.
        let caret = cursor_after_symbol("sum(k,1,3,k^2)", Span::new(10, 11));
        assert_eq!(caret.offset, 11);
    }

    #[test]
    fn tap_inside_nested_fraction_in_exponent() {
        // "2^(1/2)": denominator '2' at 5..6.
        let caret = cursor_after_symbol("2^(1/2)", Span::new(5, 6));
        assert_eq!(caret.offset, 6);
        assert!(caret.edge.is_none());
    }

    // ---- Bound index identity (issue 4) --------------------------------------

    #[test]
    fn rename_propagates_to_bound_references() {
        let text = "sum(k,1,5,k)";
        assert_eq!(rename_bound_index(text, 10, 'n').unwrap(), "sum(n,1,5,n)");
        assert_eq!(
            evaluate(&rename_bound_index(text, 10, 'n').unwrap(), Precision::default()),
            Outcome::Value("15".to_string())
        );
    }

    #[test]
    fn nested_rename_keeps_indices_distinct() {
        let text = "sum(k,1,10,sum(n,1,k,k*n))";
        // Rename the inner index (offset inside inner body).
        assert_eq!(rename_bound_index(text, 24, 'm').unwrap(), "sum(k,1,10,sum(m,1,k,k*m))");
        // Rename the outer index (offset at outer index).
        assert_eq!(rename_bound_index(text, 5, 'j').unwrap(), "sum(j,1,10,sum(n,1,j,j*n))");
    }

    #[test]
    fn nested_same_letter_shadowing_is_respected() {
        let text = "sum(k,1,3,sum(k,1,k,k))";
        assert_eq!(rename_bound_index(text, 5, 'j').unwrap(), "sum(j,1,3,sum(k,1,j,k))");
        assert_eq!(rename_bound_index(text, 15, 'n').unwrap(), "sum(k,1,3,sum(n,1,k,n))");
    }

    #[test]
    fn rename_that_would_capture_is_refused() {
        let text = "sum(k,1,10,sum(n,1,k,k*n))";
        assert!(rename_bound_index(text, 24, 'k').is_none());
    }

    #[test]
    fn reserved_letters_are_refused() {
        let text = "sum(k,1,5,k)";
        assert!(rename_bound_index(text, 10, 'e').is_none());
        assert!(rename_bound_index(text, 10, 'i').is_none());
        assert!(rename_bound_index(text, 10, 'd').is_none());
    }

    #[test]
    fn deleted_index_can_be_restored() {
        let mut b = buffer("sum(k,1,5,k)");
        b.set_cursor(5); // after the index 'k'
        b.backspace(); // removes the index letter -> hole
        assert_eq!(b.text(), "sum(,1,5,k)");
        // The index key restores it.
        b.set_cursor(4);
        assert!(matches!(b.index_context(), super::IndexContext::IndexSlot { name: None, .. }));
        assert!(b.set_index_letter('k'));
        assert_eq!(b.text(), "sum(k,1,5,k)");
        assert_eq!(evaluate(b.text(), Precision::default()), Outcome::Value("15".to_string()));
    }

    #[test]
    fn restore_index_fills_a_hole() {
        let text = "sum(,1,5,k)";
        let (next, at) = restore_index(text, 4, 'n').unwrap();
        assert_eq!(next, "sum(n,1,5,k)");
        assert_eq!(at, 4);
    }

    #[test]
    fn index_context_reports_body_and_slot() {
        assert!(matches!(index_context("sum(k,1,5,k)", 10), super::IndexContext::Body { name: Some('k'), .. }));
        assert!(matches!(index_context("sum(k,1,5,k)", 4), super::IndexContext::IndexSlot { name: Some('k'), .. }));
        assert!(matches!(index_context("2+3", 1), super::IndexContext::None));
    }

    #[test]
    fn insert_bound_index_via_buffer() {
        let mut b = InputBuffer::new();
        b.insert_template("sum(k,1,,)");
        b.insert("5");
        b.set_cursor(10);
        b.insert_bound_index();
        assert_eq!(b.text(), "sum(k,1,5,k)");
    }

    // ---- Issue 1: fraction-end boundary ownership / no cursor loop -----------

    /// The required regression corpus: every position is reachable in both directions with no
    /// cycles, including fractions in parents, exponents, calls and summation bodies.
    #[test]
    fn fraction_end_regression_corpus_is_fully_traversable() {
        for text in [
            "((1)/(2)) + 1",
            "2^(1/2) + 1",
            "2^(1/(3+4)) + 1",
            "(1/2) + (3/4)",
            "sin(1/2) + 1",
            "sum(k,1,10,1/2)",
            "prod(k,1,4,1/2) + 1",
            "((1)/(2))^(3/4) + 1",
            "sin(1/(2+3)) + 1",
        ] {
            assert_traversable(text);
        }
    }

    /// At the fraction's end boundary there is exactly one stop (the after-edge); the following
    /// parent text does not contribute a duplicate plain stop that would render back inside the
    /// denominator. Right navigation then advances into the `+ 1` tail.
    #[test]
    fn fraction_end_boundary_is_owned_once_and_advances_into_parent() {
        let text = "((1)/(2)) + 1";
        let positions = insertion_positions(text);
        let at_end: Vec<_> = positions.iter().filter(|p| p.offset == 9).collect();
        assert_eq!(at_end.len(), 1, "fraction end boundary must be a single stop");
        assert!(at_end[0].edge.is_some(), "the stop must be the fraction after-edge");
        assert_eq!(at_end[0].edge.as_ref().unwrap().side, EdgeSide::After);

        let mut b = buffer(text);
        b.home();
        let mut offsets = vec![b.cursor()];
        for _ in 0..positions.len() + 2 {
            b.move_right();
            offsets.push(b.cursor());
        }
        for w in offsets.windows(2) {
            assert!(w[0] <= w[1], "right navigation must be monotonic");
        }
        assert!(offsets.contains(&12), "must reach the trailing operand");
        assert_eq!(*offsets.last().unwrap(), text.len());
        assert!(b.at_end());

        // Left navigation is the exact reverse traversal back to the start.
        for _ in 0..positions.len() + 2 {
            b.move_left();
        }
        assert!(b.at_start());
        assert_eq!(b.cursor(), positions[0].offset);
    }

    /// Stepping right from the denominator end leaves the fraction and never returns to a
    /// previously visited logical position (the invariant from the report).
    #[test]
    fn right_from_denominator_end_never_revisits() {
        let text = "((1)/(2)) + 1";
        let positions = insertion_positions(text);
        let mut b = buffer(text);
        b.home();
        let mut seen: std::collections::HashSet<Cursor> = std::collections::HashSet::new();
        assert!(seen.insert(b.caret()));
        // Exactly `len - 1` right steps visit every distinct position once, ending at the last.
        for _ in 1..positions.len() {
            b.move_right();
            assert!(seen.insert(b.caret()), "revisited a logical cursor position");
        }
        assert_eq!(b.caret(), *positions.last().unwrap());
        assert_eq!(seen.len(), positions.len());
    }

    /// A fraction inside an exponent: leaving the inner fraction, then the power, advances to
    /// the parent tail without revisiting the denominator-end visual position.
    #[test]
    fn fraction_in_exponent_advances_to_parent_tail() {
        let text = "2^(1/2) + 1";
        let positions = insertion_positions(text);
        // Offset 7 is shared by the inner fraction after-edge and the power after-edge (two
        // distinct logical edges), but there is no plain interior duplicate at that offset.
        let plain_at_seven = positions.iter().filter(|p| p.offset == 7 && p.edge.is_none()).count();
        assert_eq!(plain_at_seven, 0);
        let mut b = buffer(text);
        b.home();
        let mut offsets = vec![b.cursor()];
        for _ in 0..positions.len() + 2 {
            b.move_right();
            offsets.push(b.cursor());
        }
        for w in offsets.windows(2) {
            assert!(w[0] <= w[1]);
        }
        assert_eq!(*offsets.last().unwrap(), text.len());
    }

    /// Empty structural slots remain reachable insertion positions (issue 7 groundwork): the
    /// empty summation/product body exposes an interior stop at its hole offset.
    #[test]
    fn empty_big_op_body_has_an_interior_insertion_stop() {
        for text in ["sum(k,1,,)", "prod(k,1,,)"] {
            let positions = insertion_positions(text);
            let body_offset = text.len() - 1; // the hole just before the closing ')'
            assert!(
                positions.iter().any(|p| p.edge.is_none() && p.offset == body_offset),
                "{text}: empty body must expose an interior stop"
            );
        }
    }

    // ---- Canonical stop sequence: full-traversal regressions ------------------

    /// Walk the entire sequence forwards then backwards. Asserts: unique identities,
    /// non-decreasing offsets, every position visited exactly once forwards, the final position
    /// reached, clamping at both ends, and that each backward step is the exact reverse of the
    /// corresponding forward step. Also asserts every canonical stop renders exactly one caret.
    fn assert_full_traversal(text: &str) {
        let positions = insertion_positions(text);
        assert!(!positions.is_empty(), "{text}: no positions");
        let unique: std::collections::HashSet<_> = positions.iter().collect();
        assert_eq!(unique.len(), positions.len(), "{text}: duplicate logical positions");
        for w in positions.windows(2) {
            assert!(w[0].offset <= w[1].offset, "{text}: offsets not in document order");
        }
        let mut b = buffer(text);
        b.home();
        let mut forward = vec![b.caret()];
        for _ in 1..positions.len() {
            b.move_right();
            forward.push(b.caret());
        }
        assert_eq!(forward, positions, "{text}: forward walk must visit every stop once, in order");
        assert!(b.at_end(), "{text}: final position not reached");
        b.move_right();
        assert_eq!(b.caret(), *positions.last().unwrap(), "{text}: right must clamp at the end");
        let mut backward = vec![b.caret()];
        for _ in 1..positions.len() {
            b.move_left();
            backward.push(b.caret());
        }
        let mut reversed = forward.clone();
        reversed.reverse();
        assert_eq!(backward, reversed, "{text}: backward steps must reverse forward steps exactly");
        assert!(b.at_start(), "{text}: first position not reached");
        b.move_left();
        assert_eq!(b.caret(), positions[0], "{text}: left must clamp at the start");
        for p in &positions {
            let rendered = flat(&super::editable_notation_at(text, p));
            assert_eq!(rendered.matches('|').count(), 1, "{text}: caret not rendered once at {p:?}");
        }
    }

    /// The essential regression corpus from the report, including the exact failing case
    /// `1 + 1/2 + 1` (a fraction preceded by an operand and operator).
    #[test]
    fn essential_nested_fraction_corpus_fully_traverses() {
        for text in [
            "1/2 + 1",
            "1 + 1/2 + 1",
            "1 + (1/2) + 1",
            "3 * (1/2) + 4",
            "(1/2) * (3/4) + 1",
            "2^(1/2) + 1",
            "2^(1/(3+4)) + 1",
            "sin(1/2) + 1",
            "sum(k,1,3,1/2) + 1",
            "1 + (1/(2+3))/(4/5) + 1",
            "((1)/(2)) + 1",
            "1 + 1/2",
            "1 + (1/2 + 3)",
            "1 + 2^3 + 4",
            "1 + sin(1/2) + 4",
            "2^3 * 4 * 5",
            "1 + 2^(3/4) * 5 + 6",
        ] {
            assert_full_traversal(text);
        }
    }

    /// The reported trap: in `1 + 1/2 + 1` the fraction end boundary must be exactly two
    /// distinct stops — the denominator end (plain) and the fraction after-edge — with no third,
    /// parent-level plain duplicate, and right navigation must advance into the tail.
    #[test]
    fn preceded_fraction_end_is_not_a_cycle() {
        let text = "1 + 1/2 + 1";
        let positions = insertion_positions(text);
        let at_seven: Vec<_> = positions.iter().filter(|p| p.offset == 7).collect();
        assert_eq!(at_seven.len(), 2, "exactly denominator-end and after-edge at the fraction end");
        assert_eq!(at_seven.iter().filter(|p| p.edge.is_none()).count(), 1, "denominator end");
        assert_eq!(at_seven.iter().filter(|p| p.edge.is_some()).count(), 1, "after-edge");
        let after = positions.iter().find(|p| p.offset == 7 && p.edge.is_some()).unwrap();
        assert_eq!(after.edge.as_ref().unwrap().side, EdgeSide::After);
        assert_eq!(after.edge.as_ref().unwrap().span, Span::new(4, 7));
        let den_end = positions.iter().position(|p| p.offset == 7 && p.edge.is_none()).unwrap();
        let after_idx = positions.iter().position(|p| p.offset == 7 && p.edge.is_some()).unwrap();
        assert_eq!(after_idx, den_end + 1, "after-edge must immediately follow denominator end");
        assert_eq!(positions[after_idx + 1].offset, 8, "next stop must advance past the fraction");
        // Boundary stops around both operators exist and are plain interior positions.
        for off in [2, 3, 8, 9] {
            assert!(
                positions.iter().any(|p| p.offset == off && p.edge.is_none()),
                "missing operator boundary stop at {off}"
            );
        }
        let mut b = buffer(text);
        b.home();
        let mut seen: std::collections::HashSet<Cursor> = std::collections::HashSet::new();
        assert!(seen.insert(b.caret()));
        for _ in 1..positions.len() {
            b.move_right();
            assert!(seen.insert(b.caret()), "{text}: revisited a logical position (cycle)");
        }
        assert_eq!(b.caret(), *positions.last().unwrap());
    }

    /// Invariant D: inserting at the denominator end extends the denominator; inserting at the
    /// after-edge edits the surrounding expression. Same offset, different meaning.
    #[test]
    fn denominator_end_and_after_edge_insert_differently() {
        let text = "1 + 1/2";
        let positions = insertion_positions(text);
        let den_end = positions.iter().find(|p| p.offset == 7 && p.edge.is_none()).unwrap().clone();
        let after = positions.iter().find(|p| p.offset == 7 && p.edge.is_some()).unwrap().clone();
        let mut inside = buffer(text);
        inside.set_caret(den_end);
        inside.insert("3");
        assert_eq!(inside.text(), "1 + 1/23");
        let mut outside = buffer(text);
        outside.set_caret(after);
        outside.insert("+");
        assert_eq!(outside.text(), "1 + 1/2+");
    }

    /// Deterministic generated corpus (no external dependency): nested fractions, powers, calls
    /// and summations with surrounding operators at increasing depth. Every generated expression
    /// must satisfy the full traversal invariants.
    #[test]
    fn generated_nested_expressions_fully_traverse() {
        fn lcg(state: &mut u64) -> u64 {
            *state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            *state >> 33
        }
        fn gener(state: &mut u64, depth: u32) -> String {
            let modulus = if depth == 0 { 3 } else { 8 };
            let pick = lcg(state) % modulus;
            match pick {
                0 => format!("{}", 1 + lcg(state) % 9),
                1 => format!("{}.{}", 1 + lcg(state) % 9, lcg(state) % 9),
                2 => "x".to_string(),
                3 => format!("({})/({})", gener(state, depth - 1), gener(state, depth - 1)),
                4 => format!("({})^({})", gener(state, depth - 1), gener(state, depth - 1)),
                5 => format!("sin({})", gener(state, depth - 1)),
                6 => format!("sum(k,1,3,{})", gener(state, depth - 1)),
                _ => {
                    let op = match lcg(state) % 3 {
                        0 => "+",
                        1 => "-",
                        _ => "*",
                    };
                    format!("{} {op} {}", gener(state, depth - 1), gener(state, depth - 1))
                }
            }
        }
        let mut state = 0x5EED_1234_ABCD_0001u64;
        for case in 0..200u32 {
            let depth = 1 + case % 3;
            let inner = gener(&mut state, depth);
            let text = match case % 4 {
                0 => format!("1 + {inner} + 1"),
                1 => format!("{inner} + 1"),
                2 => format!("3 * ({inner}) + 4"),
                _ => inner,
            };
            assert_full_traversal(&text);
        }
    }
}