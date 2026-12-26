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

/// Which side of a fraction an edge cursor sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeSide {
    Before,
    After,
}

/// An explicit cursor on the *outside* edge of a particular fraction. `path` is the sequence of
/// child indices from the notation root to that fraction (a `Row` child by index, a fraction's
/// numerator by `0`, denominator by `1`), so nested fractions sharing a boundary offset are
/// told apart. This makes *before the whole fraction* distinct from *before the first numerator
/// symbol* even when both land on the same byte offset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FractionEdge {
    pub path: Vec<usize>,
    pub side: EdgeSide,
}

/// A nested editing position: a byte `offset` plus, on a fraction boundary, an explicit choice
/// of outside edge versus interior slot. Editing uses `offset` alone; `edge` only disambiguates
/// how the caret is drawn and which insertion point navigation visits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub offset: usize,
    pub edge: Option<FractionEdge>,
}

impl Cursor {
    #[must_use]
    pub const fn at(offset: usize) -> Self {
        Self { offset, edge: None }
    }
}

/// The layout kind of a structured operator. The notation tree carries only the editable
/// `slots` (in source order); the surrounding glyphs (function name, parentheses, the big
/// operator symbol, `d/dx`, …) are presentation derived from this kind by the UI.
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
/// hit-testing. An empty `Text` leaf is an explicit insertion slot (empty denominator of `/`).
/// An `atomic` leaf (a function name, a constant glyph) is a single indivisible tap target with
/// no interior cursor positions.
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
        /// Full source span of the division, incl. grouping parens stripped from the children.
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

/// The answer is stored exactly as shown. Copying it back into the expression therefore
/// copies the visible, rounded form — there is no hidden second value.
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

/// The editable expression and its caret.
///
/// `cursor` is a byte offset that always sits on a character boundary; `edge` optionally marks
/// an outside-fraction position at that offset. `settled` means the buffer holds a result:
/// typing a digit then starts fresh, typing an operator chains.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputBuffer {
    text: String,
    cursor: usize,
    edge: Option<FractionEdge>,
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

    /// The full nested caret position (offset plus optional fraction edge).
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
    /// boundary. An interior offset is snapped to the nearest valid insertion point so it can
    /// never rest on invisible grouping syntax.
    pub fn set_caret(&mut self, caret: Cursor) {
        let mut offset = caret.offset.min(self.text.len());
        while offset > 0 && !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        self.cursor = offset;
        self.edge = caret.edge;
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

    /// Step through the ordered insertion positions, entering and leaving fractions without
    /// skipping their first/last slots and without getting trapped inside them.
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

    /// Snap the interior offset to the nearest valid insertion offset (prefer the left one on
    /// a tie) and drop any stale fraction edge. Called after every text mutation.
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

    pub fn insert(&mut self, text: &str) {
        let starts_number =
            !text.is_empty() && (text == "." || text.chars().all(|c| c.is_ascii_digit()));
        if self.settled && starts_number {
            self.text.clear();
            self.cursor = 0;
            self.edge = None;
        }
        let (next, cursor) =
            insert_preserving_fractions(&self.text, self.cursor, self.edge.as_ref(), text);
        self.text = next;
        self.cursor = cursor;
        self.settled = false;
        self.snap_offset();
    }

    /// Insert a structured template (function, constant, variable, calculus operator). A `*` is
    /// inserted automatically when the template follows a completed operand (implicit
    /// multiplication stays out of the grammar), and the caret lands in the first empty slot so
    /// the user can immediately type the argument, limit or operand.
    ///
    /// Templates that *begin* with an infix operator (the power keys `^`, `^2`, `^3`) are not
    /// operands: they route through [`Self::insert`] so they never auto-multiply (`2` + `x²`
    /// gives `2^2`, not `2*^2`) and so they reuse the same region protection as typed operators.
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
        let needs_mul = self.text[..self.cursor]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_digit() || c == '.' || c == ')' || c.is_ascii_alphabetic());
        let payload = if needs_mul {
            format!("*{template}")
        } else {
            template.to_string()
        };
        let (next, end) =
            insert_preserving_fractions(&self.text, self.cursor, self.edge.as_ref(), &payload);
        let start = end - payload.len();
        self.text = next;
        self.cursor =
            first_hole_in(&calc_parser::parse_editing(&self.text), start, end).unwrap_or(end);
        self.settled = false;
        self.snap_offset();
    }

    /// The `e` key is contextual: immediately after a numeric literal that has no exponent yet
    /// it appends the scientific-notation marker (`0.879` → `0.879e`), so the notation the
    /// formatter produces can be typed and continued. Everywhere else it inserts Euler's
    /// constant as a template (auto-multiplied after an operand).
    pub fn insert_e(&mut self) {
        if continues_number_literal(&self.text, self.cursor) {
            self.insert("e");
        } else {
            self.insert_template("e");
        }
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        match delete_action(&calc_parser::parse_editing(&self.text), self.cursor, false) {
            DeleteAction::Range(a, b) => {
                self.text.replace_range(a..b, "");
                self.cursor = a;
            }
            DeleteAction::Move(pos) => {
                self.cursor = pos;
            }
            DeleteAction::Char => {
                let previous = self.previous_boundary();
                self.text.replace_range(previous..self.cursor, "");
                self.cursor = previous;
            }
        }
        self.settled = false;
        self.snap_offset();
    }

    /// Forward delete (desktop `Delete`). Mirrors backspace: removing a structural delimiter
    /// would corrupt a template, so the whole structure is removed instead.
    pub fn delete_forward(&mut self) {
        if self.cursor >= self.text.len() {
            return;
        }
        match delete_action(&calc_parser::parse_editing(&self.text), self.cursor, true) {
            DeleteAction::Range(a, b) => {
                self.text.replace_range(a..b, "");
                self.cursor = a;
            }
            DeleteAction::Move(pos) => {
                self.cursor = pos;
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
        self.cursor = self.text.len();
        self.settled = false;
        self.snap_offset();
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

/// Whether the caret sits at the end of a complete numeric literal that could still take an
/// exponent marker. Uses the lexer so a literal that already carries `e`/`E` is excluded.
fn continues_number_literal(text: &str, cursor: usize) -> bool {
    for token in calc_parser::lex(text) {
        if token.span.end == cursor && token.kind == TokenKind::Number {
            let literal = &text[token.span.start..token.span.end];
            return !literal.contains(['e', 'E']);
        }
    }
    false
}

/// A plain decimal or scientific-notation number (no operators, no grouping). Used by
/// `toggle_sign` so negating `0.879e-31` yields `-0.879e-31`, not `-(0.879e-31)`.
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
/// This is the numeric API the integration tests assert against; `evaluate` wraps it into the
/// shown `Outcome`.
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

/// Evaluate, record in history and settle the buffer on the shown result. The history is bounded
/// by `limit` (oldest entries dropped first); the active expression is never trimmed.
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

/// Notation for history rows and the active line: a real fraction node for every division,
/// including one whose denominator is still empty.
///
/// Built from the *total* editing parser, so every intermediate editing state — incomplete,
/// malformed or impossible to evaluate — lowers to a structured tree. There is no plain-text
/// fallback: rendering never depends on the strict parser accepting the input or on successful
/// evaluation. A freshly typed `/` renders vertically immediately; evaluation still uses the
/// strict parser.
#[must_use]
pub fn notation(input: &str) -> Notation {
    lower(&calc_parser::parse_editing(input), input)
}

/// Active-line notation with an interior caret at `cursor` (no fraction edge).
#[must_use]
pub fn editable_notation(input: &str, cursor: usize) -> Notation {
    editable_notation_at(input, &Cursor::at(cursor))
}

/// Active-line notation: one leaf per character (tap targets) plus a `Caret` at the nested
/// `caret` position — inside a numerator/denominator, or on the outside edge of a fraction.
#[must_use]
pub fn editable_notation_at(input: &str, caret: &Cursor) -> Notation {
    let mut placed = false;
    let node = explode(notation(input), caret, &mut placed, &[], false);
    if placed {
        node
    } else {
        Notation::Row(vec![node, Notation::Caret])
    }
}

fn child_path(path: &[usize], index: usize) -> Vec<usize> {
    let mut next = path.to_vec();
    next.push(index);
    next
}

/// Whether `child` ends exactly where the next sibling fraction begins. At that junction the
/// fraction owns the boundary (its before-edge and numerator start), so the preceding text must
/// not also emit/claim it — otherwise the numerator's first interior slot collapses into the
/// outside "before fraction" position.
fn ends_at_next_fraction(children: &[Notation], index: usize) -> bool {
    let next_start = children.get(index + 1).and_then(|node| match node {
        Notation::Fraction { span, .. } => Some(span.start),
        _ => None,
    });
    let child_end = notation_span(&children[index]).map(|span| span.end);
    matches!((next_start, child_end), (Some(start), Some(end)) if start == end)
}

fn explode(
    node: Notation,
    caret: &Cursor,
    placed: &mut bool,
    path: &[usize],
    suppress_end: bool,
) -> Notation {
    match node {
        Notation::Text {
            text,
            class,
            span,
            atomic,
        } => {
            let mut parts = Vec::new();
            if text.is_empty() {
                if !*placed && caret.edge.is_none() && caret.offset <= span.start {
                    parts.push(Notation::Caret);
                    *placed = true;
                }
                return row(parts);
            }
            if atomic {
                if !*placed && caret.edge.is_none() && caret.offset <= span.start {
                    parts.push(Notation::Caret);
                    *placed = true;
                }
                parts.push(Notation::Text {
                    text,
                    class,
                    span,
                    atomic,
                });
                if !*placed && !suppress_end && caret.edge.is_none() && caret.offset <= span.end {
                    parts.push(Notation::Caret);
                    *placed = true;
                }
                return row(parts);
            }
            let mut offset = span.start;
            for ch in text.chars() {
                let next = offset + ch.len_utf8();
                if !*placed && caret.edge.is_none() && caret.offset <= offset {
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
            }
            if !*placed && !suppress_end && caret.edge.is_none() && caret.offset <= offset {
                parts.push(Notation::Caret);
                *placed = true;
            }
            row(parts)
        }
        Notation::Row(children) => {
            let suppress: Vec<bool> = children
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    ends_at_next_fraction(&children, index)
                        || (suppress_end && index + 1 == children.len())
                })
                .collect();
            row(children
                .into_iter()
                .enumerate()
                .map(|(index, child)| {
                    explode(
                        child,
                        caret,
                        placed,
                        &child_path(path, index),
                        suppress[index],
                    )
                })
                .collect())
        }
        Notation::Fraction {
            numerator,
            denominator,
            span,
            slash,
        } => {
            let num_path = child_path(path, 0);
            let den_path = child_path(path, 1);
            // An explicit edge cursor on this fraction draws the caret beside the whole node.
            if !*placed
                && let Some(edge) = &caret.edge
                && edge.path == path
            {
                let fraction = Notation::Fraction {
                    numerator: Box::new(explode(*numerator, caret, placed, &num_path, false)),
                    denominator: Box::new(explode(*denominator, caret, placed, &den_path, false)),
                    span,
                    slash,
                };
                *placed = true;
                return match edge.side {
                    EdgeSide::Before => row(vec![Notation::Caret, fraction]),
                    EdgeSide::After => row(vec![fraction, Notation::Caret]),
                };
            }
            let mut num = explode(*numerator, caret, placed, &num_path, false);
            let mut den = explode(*denominator, caret, placed, &den_path, false);
            // Interior offsets on invisible grouping syntax / the bar map to the nearest
            // content boundary on the correct side of the slash.
            if !*placed
                && caret.edge.is_none()
                && caret.offset >= span.start
                && caret.offset <= span.end
            {
                if caret.offset <= slash {
                    num = row(vec![num, Notation::Caret]);
                } else {
                    den = row(vec![den, Notation::Caret]);
                }
                *placed = true;
            }
            Notation::Fraction {
                numerator: Box::new(num),
                denominator: Box::new(den),
                span,
                slash,
            }
        }
        Notation::Structured { kind, slots, span } => {
            let mut new_slots: Vec<Notation> = slots
                .into_iter()
                .enumerate()
                .map(|(index, slot)| explode(slot, caret, placed, &child_path(path, index), false))
                .collect();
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
                        Notation::Structured {
                            kind,
                            slots: new_slots,
                            span,
                        },
                    ]);
                } else if caret.offset == span.end && span.end > last_end {
                    *placed = true;
                    return row(vec![
                        Notation::Structured {
                            kind,
                            slots: new_slots,
                            span,
                        },
                        Notation::Caret,
                    ]);
                } else if caret.offset <= first_start {
                    if let Some(first) = new_slots.first_mut() {
                        let taken = std::mem::replace(first, Notation::Caret);
                        *first = row(vec![Notation::Caret, taken]);
                    }
                    *placed = true;
                } else {
                    if let Some(last) = new_slots.last_mut() {
                        let taken = std::mem::replace(last, Notation::Caret);
                        *last = row(vec![taken, Notation::Caret]);
                    }
                    *placed = true;
                }
            }
            Notation::Structured {
                kind,
                slots: new_slots,
                span,
            }
        }
        Notation::Caret => Notation::Caret,
    }
}

fn lower(expr: &Expr, source: &str) -> Notation {
    let span = expr.span();
    match expr {
        // A numeric literal is one semantic unit: every character (including the `e`, sign and
        // digits of a scientific-notation exponent) is coloured as a number, never as invalid
        // text or a stray operator. Per-character spans keep tap-to-place-caret working.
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
        // Unattachable source is preserved verbatim and styled as invalid, never dropped.
        Expr::Invalid { span } => {
            let mut parts = text_nodes(source, *span);
            for part in &mut parts {
                if let Notation::Text { class, .. } = part {
                    *class = TokenClass::Invalid;
                }
            }
            row(parts)
        }
        // Adjacent fragments with no grammatical join: lower each item and keep the gaps
        // (operators, parentheses, whitespace) between them verbatim, in source order.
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
        Expr::Call {
            function,
            arg,
            span,
            ..
        } => Notation::Structured {
            kind: StructKind::Call(*function),
            slots: vec![lower(arg, source)],
            span: *span,
        },
        Expr::BigOp {
            kind,
            index,
            lower: lo,
            upper,
            body,
            span,
            ..
        } => Notation::Structured {
            kind: if *kind == BigOpKind::Sum {
                StructKind::Sum
            } else {
                StructKind::Prod
            },
            slots: vec![
                lower(index, source),
                lower(lo, source),
                lower(upper, source),
                lower(body, source),
            ],
            span: *span,
        },
        Expr::Derivative {
            kind,
            variable,
            order,
            operand,
            span,
            ..
        } => {
            let mut slots = vec![lower(variable, source)];
            if let Some(order) = order {
                slots.push(lower(order, source));
            }
            slots.push(lower(operand, source));
            Notation::Structured {
                kind: StructKind::Derivative {
                    partial: *kind == DerivKind::Partial,
                },
                slots,
                span: *span,
            }
        }
        Expr::Differential { variable, span, .. } => Notation::Structured {
            kind: StructKind::Differential,
            slots: vec![lower(variable, source)],
            span: *span,
        },
        Expr::Binary {
            op,
            lhs,
            rhs,
            op_span,
            ..
        } => {
            let left = lhs.span();
            let right = rhs.span();
            let mut parts = text_nodes(source, Span::new(span.start, left.start));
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
                        slots: vec![lower(lhs, source), lower(rhs, source)],
                        span,
                    });
                }
                _ => {
                    parts.push(lower(lhs, source));
                    parts.extend(text_nodes(source, Span::new(left.end, right.start)));
                    parts.push(lower(rhs, source));
                }
            }
            parts.extend(text_nodes(source, Span::new(right.end, span.end)));
            row(parts)
        }
    }
}

/// Drop parentheses that wrap the *whole* child and are made redundant by the fraction bar.
/// The source text keeps them (evaluation/precedence unchanged); only display leaves are
/// removed. Necessary inner parentheses are preserved.
///
/// Only a `Row` can carry strippable grouping parens. A bare `Fraction`/`Text` keeps its full
/// (paren-covered) span, so it must terminate the loop rather than be re-checked — otherwise a
/// parenthesized fraction operand such as `(5*6)/` would loop forever.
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

/// Public span accessor for UI hit-testing (region boundaries), keeping cursor semantics here.
#[must_use]
pub fn span_of(node: &Notation) -> Option<Span> {
    notation_span(node)
}

/// One display leaf per source character in `span`, classified for colour. Gaps between
/// operands (operators, parentheses, whitespace) are rendered verbatim through this.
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

/// One display leaf per character of a numeric literal, all classified as `Number` so the
/// exponent marker and sign of scientific notation are not mistaken for invalid/operator text.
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

// ---------------------------------------------------------------------------
// Cursor positions and tap mapping
// ---------------------------------------------------------------------------

/// The ordered insertion positions for `text`, in source order, including fraction edges and
/// structured-operator slots. Atomic leaves contribute only their outer boundaries.
#[must_use]
pub fn insertion_positions(text: &str) -> Vec<Cursor> {
    let mut out = Vec::new();
    collect_positions(&notation(text), &[], &mut out, false);
    out.dedup();
    out
}

fn collect_positions(node: &Notation, path: &[usize], out: &mut Vec<Cursor>, skip_end: bool) {
    match node {
        Notation::Text {
            text, span, atomic, ..
        } => {
            if text.is_empty() {
                out.push(Cursor::at(span.start));
                return;
            }
            if *atomic {
                out.push(Cursor::at(span.start));
                if !skip_end {
                    out.push(Cursor::at(span.end));
                }
                return;
            }
            let mut offset = span.start;
            for ch in text.chars() {
                out.push(Cursor::at(offset));
                offset += ch.len_utf8();
            }
            if !skip_end {
                out.push(Cursor::at(offset));
            }
        }
        Notation::Row(parts) => {
            for (index, child) in parts.iter().enumerate() {
                let suppress =
                    ends_at_next_fraction(parts, index) || (skip_end && index + 1 == parts.len());
                collect_positions(child, &child_path(path, index), out, suppress);
            }
        }
        Notation::Fraction {
            numerator,
            denominator,
            span,
            ..
        } => {
            out.push(Cursor {
                offset: span.start,
                edge: Some(FractionEdge {
                    path: path.to_vec(),
                    side: EdgeSide::Before,
                }),
            });
            collect_positions(numerator, &child_path(path, 0), out, false);
            collect_positions(denominator, &child_path(path, 1), out, false);
            if !skip_end {
                out.push(Cursor {
                    offset: span.end,
                    edge: Some(FractionEdge {
                        path: path.to_vec(),
                        side: EdgeSide::After,
                    }),
                });
            }
        }
        Notation::Structured { slots, span, .. } => {
            out.push(Cursor::at(span.start));
            for (index, slot) in slots.iter().enumerate() {
                collect_positions(slot, &child_path(path, index), out, false);
            }
            if !skip_end {
                out.push(Cursor::at(span.end));
            }
        }
        Notation::Caret => {}
    }
}

/// Tap mapping: place the caret at the first insertion position at or after the tapped symbol's
/// end. Tapping a function name therefore enters its argument; tapping `)` exits the call.
#[must_use]
pub fn cursor_after_symbol(text: &str, span: Span) -> Cursor {
    let positions = insertion_positions(text);
    if positions.is_empty() {
        return Cursor::at(span.end.min(text.len()));
    }
    positions
        .iter()
        .find(|p| p.edge.is_none() && p.offset >= span.end)
        .cloned()
        .unwrap_or_else(|| positions.last().expect("non-empty").clone())
}

/// The explicit after-edge cursor of the fraction whose span ends at `offset`, if any. Used by
/// the UI when the whole fraction bar is tapped.
#[must_use]
pub fn fraction_after(text: &str, offset: usize) -> Option<Cursor> {
    find_fraction_edge(&notation(text), &[], offset, EdgeSide::After)
}

/// The explicit before-edge cursor of the fraction whose span starts at `offset`, if any.
#[must_use]
pub fn fraction_before(text: &str, offset: usize) -> Option<Cursor> {
    find_fraction_edge(&notation(text), &[], offset, EdgeSide::Before)
}

fn find_fraction_edge(
    node: &Notation,
    path: &[usize],
    offset: usize,
    side: EdgeSide,
) -> Option<Cursor> {
    match node {
        Notation::Fraction {
            numerator,
            denominator,
            span,
            ..
        } => {
            let boundary = match side {
                EdgeSide::Before => span.start,
                EdgeSide::After => span.end,
            };
            if boundary == offset {
                return Some(Cursor {
                    offset,
                    edge: Some(FractionEdge {
                        path: path.to_vec(),
                        side,
                    }),
                });
            }
            find_fraction_edge(numerator, &child_path(path, 0), offset, side)
                .or_else(|| find_fraction_edge(denominator, &child_path(path, 1), offset, side))
        }
        Notation::Row(parts) => parts
            .iter()
            .enumerate()
            .find_map(|(i, child)| find_fraction_edge(child, &child_path(path, i), offset, side)),
        Notation::Structured { slots, .. } => slots
            .iter()
            .enumerate()
            .find_map(|(i, slot)| find_fraction_edge(slot, &child_path(path, i), offset, side)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Bound index variables (summation / product scope)
// ---------------------------------------------------------------------------

/// The index variable bound at `offset`, if the caret is inside the *body* of a summation or
/// product. The innermost enclosing big operator wins, so nested sums/products resolve to the
/// nearest scope. The body is the only slot where the index is bound (the evaluator pushes the
/// index value while evaluating the body, not the limits), which is exactly where this offers
/// the contextual insertion key.
///
/// Binding is by name within scope, matching the evaluator: inserting this character into the
/// body references the bound index. Renaming the index does not rewrite existing body
/// references (they remain ordinary variables resolved by name at evaluation); this key always
/// inserts the *current* index name so new references stay correct.
#[must_use]
pub fn bound_index_at(text: &str, offset: usize) -> Option<char> {
    big_op_index(&calc_parser::parse_editing(text), offset)
}

fn big_op_index(expr: &Expr, offset: usize) -> Option<char> {
    match expr {
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            ..
        } => {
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
        Expr::Binary { lhs, rhs, .. } => {
            big_op_index(lhs, offset).or_else(|| big_op_index(rhs, offset))
        }
        Expr::Neg { operand, .. } => big_op_index(operand, offset),
        Expr::Seq { items, .. } => items.iter().find_map(|item| big_op_index(item, offset)),
        Expr::Call { arg, .. } => big_op_index(arg, offset),
        Expr::Derivative {
            variable,
            order,
            operand,
            ..
        } => big_op_index(variable, offset)
            .or_else(|| order.as_deref().and_then(|o| big_op_index(o, offset)))
            .or_else(|| big_op_index(operand, offset)),
        Expr::Differential { variable, .. } => big_op_index(variable, offset),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Structure-preserving insertion and atomic deletion
// ---------------------------------------------------------------------------

/// Insert text, protecting an open fraction operand or power exponent: typing an operator at
/// the end of a numerator/denominator or exponent wraps that operand in parentheses so the
/// operator stays inside it. This is what lets an exponent grow into a full sub-expression
/// (`2^3` + `+` → `2^(3+)`, `2^5` + `/` → `2^(5/)`) using the same editing infrastructure.
fn insert_preserving_fractions(
    text: &str,
    cursor: usize,
    edge: Option<&FractionEdge>,
    insert: &str,
) -> (String, usize) {
    let plain = || {
        let mut next = text.to_string();
        next.insert_str(cursor, insert);
        (next, cursor + insert.len())
    };
    if !insert.contains(['+', '-', '*', '/', '^']) {
        return plain();
    }
    if edge.is_some() {
        return plain();
    }
    if let Some(region) = innermost_region(&calc_parser::parse_editing(text), cursor)
        && cursor == region.end
        && region.start < region.end
    {
        let mut next = text.to_string();
        next.insert(region.end, ')');
        next.insert(region.start, '(');
        let new_cursor = cursor + 1;
        next.insert_str(new_cursor, insert);
        return (next, new_cursor + insert.len());
    }
    plain()
}

/// The innermost fraction operand (numerator or denominator span) or power exponent whose end
/// is at `cursor`. Recurses into structured slots so a fraction nested inside `sin(…)` is
/// protected too, and so the exponent of a power behaves like an editable region.
fn innermost_region(expr: &Expr, cursor: usize) -> Option<Span> {
    match expr {
        Expr::Binary {
            op: BinaryOp::Div,
            lhs,
            rhs,
            ..
        } => {
            if let Some(deeper) =
                innermost_region(lhs, cursor).or_else(|| innermost_region(rhs, cursor))
            {
                return Some(deeper);
            }
            let left = lhs.span();
            let right = rhs.span();
            if cursor == left.end && left.start < cursor {
                return Some(left);
            }
            if cursor == right.end && right.start < cursor {
                return Some(right);
            }
            None
        }
        Expr::Binary {
            op: BinaryOp::Pow,
            lhs,
            rhs,
            ..
        } => {
            if let Some(deeper) =
                innermost_region(lhs, cursor).or_else(|| innermost_region(rhs, cursor))
            {
                return Some(deeper);
            }
            let right = rhs.span();
            if cursor == right.end && right.start < cursor {
                return Some(right);
            }
            None
        }
        Expr::Binary { lhs, rhs, .. } => {
            innermost_region(lhs, cursor).or_else(|| innermost_region(rhs, cursor))
        }
        Expr::Neg { operand, .. } => innermost_region(operand, cursor),
        Expr::Seq { items, .. } => items.iter().find_map(|item| innermost_region(item, cursor)),
        Expr::Call { arg, .. } => innermost_region(arg, cursor),
        Expr::Differential { variable, .. } => innermost_region(variable, cursor),
        Expr::Derivative {
            variable,
            order,
            operand,
            ..
        } => innermost_region(variable, cursor)
            .or_else(|| order.as_deref().and_then(|o| innermost_region(o, cursor)))
            .or_else(|| innermost_region(operand, cursor)),
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            ..
        } => innermost_region(index, cursor)
            .or_else(|| innermost_region(lower, cursor))
            .or_else(|| innermost_region(upper, cursor))
            .or_else(|| innermost_region(body, cursor)),
        _ => None,
    }
}

/// The first empty slot (hole) within `[lo, hi]`, used to place the caret after inserting a
/// template.
fn first_hole_in(expr: &Expr, lo: usize, hi: usize) -> Option<usize> {
    let span = expr.span();
    if let Expr::Hole { span } = expr
        && span.start >= lo
        && span.start <= hi
    {
        return Some(span.start);
    }
    let mut best: Option<usize> = None;
    let mut consider = |child: &Expr| {
        if let Some(at) = first_hole_in(child, lo, hi) {
            best = Some(best.map_or(at, |b: usize| b.min(at)));
        }
    };
    match expr {
        Expr::Neg { operand, .. } => consider(operand),
        Expr::Binary { lhs, rhs, .. } => {
            consider(lhs);
            consider(rhs);
        }
        Expr::Seq { items, .. } => {
            for item in items {
                consider(item);
            }
        }
        Expr::Call { arg, .. } => consider(arg),
        Expr::Differential { variable, .. } => consider(variable),
        Expr::Derivative {
            variable,
            order,
            operand,
            ..
        } => {
            consider(variable);
            if let Some(order) = order {
                consider(order);
            }
            consider(operand);
        }
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            ..
        } => {
            consider(index);
            consider(lower);
            consider(upper);
            consider(body);
        }
        _ => {}
    }
    let _ = span;
    best
}

/// What a structural backspace/delete should do at the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeleteAction {
    /// Remove this whole source range (a complete structure).
    Range(usize, usize),
    /// Move the caret here without deleting (exit a slot to the left).
    Move(usize),
    /// Ordinary single-character deletion.
    Char,
}

fn delete_action(expr: &Expr, cursor: usize, forward: bool) -> DeleteAction {
    match expr {
        Expr::Constant { span, .. } | Expr::Infinity { span } => {
            if (!forward && cursor == span.end) || (forward && cursor == span.start) {
                DeleteAction::Range(span.start, span.end)
            } else {
                DeleteAction::Char
            }
        }
        Expr::Call {
            arg,
            name_span,
            span,
            ..
        } => template_action(*span, *name_span, &[arg.as_ref()], true, cursor, forward),
        Expr::Differential {
            variable,
            name_span,
            span,
        } => template_action(
            *span,
            *name_span,
            &[variable.as_ref()],
            true,
            cursor,
            forward,
        ),
        Expr::Derivative {
            variable,
            order,
            operand,
            name_span,
            span,
            ..
        } => {
            let mut slots: Vec<&Expr> = vec![variable.as_ref()];
            if let Some(order) = order {
                slots.push(order.as_ref());
            }
            slots.push(operand.as_ref());
            template_action(*span, *name_span, &slots, false, cursor, forward)
        }
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            name_span,
            span,
            ..
        } => template_action(
            *span,
            *name_span,
            &[
                index.as_ref(),
                lower.as_ref(),
                upper.as_ref(),
                body.as_ref(),
            ],
            false,
            cursor,
            forward,
        ),
        Expr::Neg { operand, .. } => delete_action(operand, cursor, forward),
        Expr::Binary { lhs, rhs, .. } => {
            let left = delete_action(lhs, cursor, forward);
            if left != DeleteAction::Char {
                left
            } else {
                delete_action(rhs, cursor, forward)
            }
        }
        Expr::Seq { items, .. } => {
            for item in items {
                let action = delete_action(item, cursor, forward);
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
                // Forward deletion here would remove a structural delimiter: take the whole.
                return DeleteAction::Range(span.start, span.end);
            }
            if s.start <= cursor && cursor < s.end {
                return delete_action(slot, cursor, forward);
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
                return delete_action(slot, cursor, forward);
            }
        }
    }
    // On the remaining skeleton (commas, parentheses): remove the whole structure.
    DeleteAction::Range(span.start, span.end)
}

#[cfg(test)]
mod tests {
    use super::{
        Cursor, InputBuffer, Notation, Outcome, Precision, StructKind, TokenClass,
        bound_index_at, cursor_after_symbol, editable_notation, evaluate, insertion_positions,
        notation,
    };
    use calc_domain::Span;

    /// Flatten notation to a comparable string (fractions rendered with explicit grouping).
    fn flatten(node: &Notation, out: &mut String) {
        match node {
            Notation::Text { text, .. } => out.push_str(text),
            Notation::Row(parts) => {
                for part in parts {
                    flatten(part, out);
                }
            }
            Notation::Fraction {
                numerator,
                denominator,
                ..
            } => {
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

    #[test]
    fn division_lowers_to_a_fraction() {
        let node = notation("125/8");
        assert!(matches!(node, Notation::Fraction { .. }));
    }

    #[test]
    fn empty_denominator_is_an_editable_slot() {
        let node = notation("5/");
        assert!(matches!(node, Notation::Fraction { .. }));
        let positions = insertion_positions("5/");
        assert!(positions.iter().any(|p| p.offset == 2));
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
        let node = notation("pi");
        assert!(matches!(
            node,
            Notation::Text {
                atomic: true,
                class: TokenClass::Constant,
                ..
            }
        ));
        // No interior caret stop inside the spelled constant.
        let positions = insertion_positions("pi");
        assert_eq!(positions.len(), 2);
        assert_eq!(positions[0].offset, 0);
        assert_eq!(positions[1].offset, 2);
    }

    #[test]
    fn power_lowers_to_structured_power() {
        // A lone power lowers to a bare Structured node, the same convention as a lone fraction
        // (`notation("1/2")` is `Notation::Fraction`, not `Row([Fraction])`).
        assert!(matches!(
            notation("2^3"),
            Notation::Structured {
                kind: StructKind::Power,
                ..
            }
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
        // "sin(5)": name span 0..3, argument 4..5.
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
        // index k=5..6, lower 1=7..8, upper hole at 8.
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
        // Caret right after the whole call removes it entirely.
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
        buffer.set_cursor(4); // argument start
        buffer.backspace();
        assert_eq!(buffer.text(), "sin(5)");
        assert_eq!(buffer.cursor(), 0);
    }

    #[test]
    fn backspace_inside_argument_deletes_one_char() {
        let mut buffer = buffer("sin(52)");
        buffer.set_cursor(6); // after '2'
        buffer.backspace();
        assert_eq!(buffer.text(), "sin(5)");
    }

    #[test]
    fn forward_delete_at_argument_end_removes_function() {
        let mut buffer = buffer("sin(5)");
        buffer.set_cursor(5); // argument end, before ')'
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
        buffer.move_right(); // into argument start
        assert_eq!(buffer.cursor(), 4);
        buffer.move_right(); // argument end
        assert_eq!(buffer.cursor(), 5);
        buffer.move_right(); // after call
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
        assert_eq!(buffer.cursor(), 8); // inside cos argument
    }

    #[test]
    fn fraction_inside_function_argument_is_protected() {
        let mut buffer = buffer("sin(1/2)");
        buffer.set_cursor(7); // end of denominator '2'
        buffer.insert("+");
        assert_eq!(buffer.text(), "sin(1/(2+))");
    }

    #[test]
    fn caret_rendered_inside_argument() {
        let node = editable_notation("sin(5)", 4);
        assert!(flat(&node).contains('|'));
    }

    #[test]
    fn evaluate_reports_unsupported_for_derivatives() {
        let outcome = evaluate("diff(x,x^2)", Precision::default());
        assert!(outcome.is_error());
        assert!(outcome.text().contains("not supported"));
    }

    #[test]
    fn evaluate_computes_finite_sum() {
        let outcome = evaluate("sum(k,1,10,k)", Precision::default());
        assert_eq!(outcome, Outcome::Value("55".to_string()));
    }

    #[test]
    fn power_and_trig_evaluate_through_application() {
        assert_eq!(
            evaluate("2^10", Precision::default()),
            Outcome::Value("1024".to_string())
        );
        assert_eq!(
            evaluate("sin(0)", Precision::default()),
            Outcome::Value("0".to_string())
        );
    }

    #[test]
    fn mode_switch_preserves_text_and_caret() {
        // The buffer is independent of keyboard mode; editing in one mode and reading in
        // another sees the same model.
        let mut buffer = InputBuffer::new();
        buffer.insert_template("sin()");
        buffer.insert("5");
        assert_eq!(buffer.text(), "sin(5)");
        assert_eq!(buffer.cursor(), 5);
        let caret: Cursor = buffer.caret();
        assert_eq!(caret.offset, 5);
    }

    // ---- Phase Two corrective tests ----------------------------------------

    #[test]
    fn power_template_after_number_does_not_auto_multiply() {
        let mut buffer = buffer("2");
        buffer.insert_template("^2");
        assert_eq!(buffer.text(), "2^2");
        assert_eq!(
            evaluate(buffer.text(), Precision::default()),
            Outcome::Value("4".to_string())
        );
    }

    #[test]
    fn power_template_after_fraction_stays_in_the_denominator() {
        let mut buffer = buffer("1/2");
        buffer.set_cursor(3); // end of denominator
        buffer.insert_template("^2");
        assert_eq!(buffer.text(), "1/(2^2)");
        assert_eq!(
            evaluate(buffer.text(), Precision::default()),
            Outcome::Value("0.25".to_string())
        );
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
        let Notation::Structured {
            kind: StructKind::Power,
            slots,
            ..
        } = notation(buffer.text())
        else {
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
        assert_eq!(
            evaluate(buffer.text(), Precision::default()),
            Outcome::Value("128".to_string())
        );

        let mut nested = InputBuffer::new();
        nested.insert("x");
        nested.insert("^");
        nested.insert_template("sin()");
        nested.insert("y");
        nested.insert("+");
        nested.insert("1");
        assert_eq!(nested.text(), "x^sin(y+1)");
        let Notation::Structured {
            kind: StructKind::Power,
            slots,
            ..
        } = notation(nested.text())
        else {
            panic!("expected a power");
        };
        assert!(matches!(
            slots[1],
            Notation::Structured {
                kind: StructKind::Call(_),
                ..
            }
        ));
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
    fn scientific_notation_is_accepted_in_all_forms() {
        for input in ["0.879e-31", "0.879E-31", "1e10", "1.5e-3", "2.0E+8"] {
            assert!(
                !evaluate(input, Precision::default()).is_error(),
                "{input} should be valid input"
            );
        }
        assert_eq!(
            evaluate("0.879E-31", Precision::default()),
            evaluate("0.879e-31", Precision::default())
        );
        assert_eq!(
            evaluate("2.0E+8", Precision::default()),
            Outcome::Value("200000000".to_string())
        );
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
        buffer.insert("5"); // upper limit
        buffer.set_cursor(10); // body hole of "sum(k,1,5,)"
        assert_eq!(bound_index_at(buffer.text(), buffer.cursor()), Some('k'));
        buffer.insert_template("k");
        assert_eq!(buffer.text(), "sum(k,1,5,k)");
        assert_eq!(
            evaluate(buffer.text(), Precision::default()),
            Outcome::Value("15".to_string())
        );
    }

    #[test]
    fn bound_index_resolves_the_innermost_scope() {
        let text = "sum(k,1,3,sum(j,1,2,k+j))";
        // Offset 21 is inside the inner body `k+j`.
        assert_eq!(bound_index_at(text, 21), Some('j'));
        assert_eq!(
            evaluate(text, Precision::default()),
            Outcome::Value("21".to_string())
        );
    }

    #[test]
    fn renaming_the_index_does_not_rewrite_existing_references() {
        // Documents the name-based binding limitation: the body still references `k`, which is
        // now free, while the contextual key offers the current index name `j`.
        let text = "sum(j,1,5,k)";
        assert_eq!(bound_index_at(text, 10), Some('j'));
        assert!(evaluate(text, Precision::default()).is_error());
    }
}