//! Use-case orchestration: evaluate, edit, recall. Owns the input model, the cursor and the
//! history policy, and re-exports the domain types the UI is allowed to see.
//!
//! Boundary: implements no mathematical algorithms. The only crate the UI may depend on.
#![forbid(unsafe_code)]

pub use calc_domain::{CalcError, Expr, Precision, Span};

use calc_domain::BinaryOp;
use calc_parser::TokenKind;

/// Semantic classification for display. The UI maps these to CSS classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenClass {
    Number,
    Operator,
    Paren,
    Whitespace,
    Invalid,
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

/// Notation tree. `Text` leaves carry absolute source spans for cursor placement and tap
/// hit-testing. An empty `Text` leaf is an explicit insertion slot (empty denominator of `/`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notation {
    Text {
        text: String,
        class: TokenClass,
        span: Span,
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
        }
        self.text.insert_str(self.cursor, text);
        self.cursor += text.len();
        self.settled = false;
        self.snap_offset();
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let previous = self.previous_boundary();
        self.text.replace_range(previous..self.cursor, "");
        self.cursor = previous;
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

fn is_plain_number(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| c.is_ascii_digit() || c == '.')
        && text.chars().filter(|&c| c == '.').count() <= 1
}

/// The single evaluation entry point, rounded to the configured precision (strict parse).
pub fn evaluate(input: &str, precision: Precision) -> Result<f64, CalcError> {
    let raw = calc_numeric::evaluate(&calc_parser::parse(input)?)?;
    Ok(calc_numeric::round_real(raw, precision))
}

#[must_use]
pub fn display_tokens(input: &str) -> Vec<DisplayToken> {
    let mut tokens = Vec::new();
    let mut cursor = 0usize;
    for token in calc_parser::lex(input) {
        if token.span.start > cursor {
            tokens.push(DisplayToken {
                text: input[cursor..token.span.start].to_string(),
                class: TokenClass::Whitespace,
            });
        }
        tokens.push(DisplayToken {
            text: input[token.span.start..token.span.end].to_string(),
            class: class_of(token.kind),
        });
        cursor = token.span.end;
    }
    if cursor < input.len() {
        tokens.push(DisplayToken {
            text: input[cursor..].to_string(),
            class: TokenClass::Whitespace,
        });
    }
    tokens
}

const fn class_of(kind: TokenKind) -> TokenClass {
    match kind {
        TokenKind::Number => TokenClass::Number,
        TokenKind::Plus | TokenKind::Minus | TokenKind::Star | TokenKind::Slash => {
            TokenClass::Operator
        }
        TokenKind::OpenParen | TokenKind::CloseParen => TokenClass::Paren,
        TokenKind::InvalidNumber | TokenKind::Unknown => TokenClass::Invalid,
    }
}

/// Notation for history rows and the active line: a real fraction node for every division,
/// including one whose denominator is still empty. Uses the display-tolerant parser so a
/// freshly typed `/` renders vertically immediately; evaluation still uses the strict parser.
#[must_use]
pub fn notation(input: &str) -> Notation {
    match calc_parser::parse_incomplete(input) {
        Ok(expr) => lower(&expr, input),
        Err(_) => row(text_nodes(input, Span::new(0, input.len()))),
    }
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
    let node = explode(notation(input), caret, &mut placed, &[]);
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

fn explode(node: Notation, caret: &Cursor, placed: &mut bool, path: &[usize]) -> Notation {
    match node {
        Notation::Text { text, class, span } => {
            let mut parts = Vec::new();
            if text.is_empty() {
                if !*placed && caret.edge.is_none() && caret.offset <= span.start {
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
                });
                offset = next;
            }
            if !*placed && caret.edge.is_none() && caret.offset <= offset {
                parts.push(Notation::Caret);
                *placed = true;
            }
            row(parts)
        }
        Notation::Row(children) => row(children
            .into_iter()
            .enumerate()
            .map(|(index, child)| explode(child, caret, placed, &child_path(path, index)))
            .collect()),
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
                    numerator: Box::new(explode(*numerator, caret, placed, &num_path)),
                    denominator: Box::new(explode(*denominator, caret, placed, &den_path)),
                    span,
                    slash,
                };
                *placed = true;
                return match edge.side {
                    EdgeSide::Before => row(vec![Notation::Caret, fraction]),
                    EdgeSide::After => row(vec![fraction, Notation::Caret]),
                };
            }
            let mut num = explode(*numerator, caret, placed, &num_path);
            let mut den = explode(*denominator, caret, placed, &den_path);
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
        Notation::Caret => Notation::Caret,
    }
}

fn lower(expr: &Expr, source: &str) -> Notation {
    let span = expr.span();
    match expr {
        Expr::Number { .. } => row(text_nodes(source, span)),
        Expr::Hole { span } => Notation::Text {
            text: String::new(),
            class: TokenClass::Number,
            span: *span,
        },
        Expr::Neg { operand, .. } => {
            let inner = operand.span();
            let mut parts = text_nodes(source, Span::new(span.start, inner.start));
            parts.push(lower(operand, source));
            parts.extend(text_nodes(source, Span::new(inner.end, span.end)));
            row(parts)
        }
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
            if *op == BinaryOp::Div {
                parts.push(Notation::Fraction {
                    numerator: Box::new(strip_grouping(lower(lhs, source), source)),
                    denominator: Box::new(strip_grouping(lower(rhs, source), source)),
                    span,
                    slash: op_span.start,
                });
            } else {
                parts.push(lower(lhs, source));
                parts.extend(text_nodes(source, Span::new(left.end, right.start)));
                parts.push(lower(rhs, source));
            }
            parts.extend(text_nodes(source, Span::new(right.end, span.end)));
            row(parts)
        }
    }
}

/// Drop parentheses that wrap the *whole* child and are made redundant by the fraction bar.
/// The source text keeps them (evaluation/precedence unchanged); only display leaves are
/// removed. Necessary inner parentheses are preserved.
fn strip_grouping(node: Notation, source: &str) -> Notation {
    let mut node = node;
    while let Some(span) = notation_span(&node) {
        if span.end <= span.start + 1 {
            break;
        }
        let text = &source[span.start..span.end];
        if !text.starts_with('(') || !text.ends_with(')') || !outer_parens_match(text) {
            break;
        }
        node = match node {
            Notation::Row(mut parts) if parts.len() >= 2 => {
                parts.remove(0);
                parts.pop();
                row(parts)
            }
            other => other,
        };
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
        Notation::Text { span, .. } | Notation::Fraction { span, .. } => Some(*span),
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

fn text_nodes(source: &str, span: Span) -> Vec<Notation> {
    if span.start >= span.end {
        return Vec::new();
    }
    let mut offset = span.start;
    let mut parts = Vec::new();
    for token in display_tokens(&source[span.start..span.end]) {
        let end = offset + token.text.len();
        parts.push(Notation::Text {
            text: token.text,
            class: token.class,
            span: Span::new(offset, end),
        });
        offset = end;
    }
    parts
}

fn row(mut parts: Vec<Notation>) -> Notation {
    if parts.len() == 1 {
        parts.swap_remove(0)
    } else {
        Notation::Row(parts)
    }
}

/// Ordered insertion positions in source order. Ordinary text contributes every character
/// boundary; a fraction contributes its before-edge, every numerator position, every
/// denominator position and its after-edge. Empty numerator/denominator slots are included.
fn insertion_positions(text: &str) -> Vec<Cursor> {
    let mut out = Vec::new();
    collect_positions(&notation(text), &[], &mut out);
    let mut deduped: Vec<Cursor> = Vec::with_capacity(out.len());
    for cursor in out {
        if !deduped.contains(&cursor) {
            deduped.push(cursor);
        }
    }
    if deduped.is_empty() {
        deduped.push(Cursor::at(0));
    }
    deduped
}

fn collect_positions(node: &Notation, path: &[usize], out: &mut Vec<Cursor>) {
    match node {
        Notation::Text { text, span, .. } => {
            if text.is_empty() {
                out.push(Cursor::at(span.start));
                return;
            }
            let mut offset = span.start;
            out.push(Cursor::at(offset));
            for ch in text.chars() {
                offset += ch.len_utf8();
                out.push(Cursor::at(offset));
            }
        }
        Notation::Row(parts) => {
            for (index, child) in parts.iter().enumerate() {
                collect_positions(child, &child_path(path, index), out);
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
            collect_positions(numerator, &child_path(path, 0), out);
            collect_positions(denominator, &child_path(path, 1), out);
            out.push(Cursor {
                offset: span.end,
                edge: Some(FractionEdge {
                    path: path.to_vec(),
                    side: EdgeSide::After,
                }),
            });
        }
        Notation::Caret => {}
    }
}

/// Outside-edge cursor immediately before the fraction starting at `offset`.
#[must_use]
pub fn edge_before(input: &str, offset: usize) -> Cursor {
    resolve_edge(input, offset, EdgeSide::Before)
}

/// Outside-edge cursor immediately after the fraction ending at `offset`.
#[must_use]
pub fn edge_after(input: &str, offset: usize) -> Cursor {
    resolve_edge(input, offset, EdgeSide::After)
}

fn resolve_edge(input: &str, offset: usize, side: EdgeSide) -> Cursor {
    fn walk(node: &Notation, path: &[usize], offset: usize, side: EdgeSide) -> Option<Cursor> {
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
                walk(numerator, &child_path(path, 0), offset, side)
                    .or_else(|| walk(denominator, &child_path(path, 1), offset, side))
            }
            Notation::Row(parts) => parts
                .iter()
                .enumerate()
                .find_map(|(index, child)| walk(child, &child_path(path, index), offset, side)),
            _ => None,
        }
    }
    walk(&notation(input), &[], offset, side).unwrap_or_else(|| Cursor::at(offset))
}

/// Evaluates, rounds to `precision`, records history, and leaves the rounded answer in the
/// buffer so chaining continues from exactly what is on screen.
pub fn submit(
    buffer: &mut InputBuffer,
    history: &mut Vec<HistoryEntry>,
    history_limit: usize,
    precision: Precision,
) -> Option<String> {
    let input = buffer.text().trim().to_string();
    if input.is_empty() {
        return None;
    }

    let (outcome, message) =
        match calc_parser::parse(&input).and_then(|expr| calc_numeric::evaluate(&expr)) {
            Ok(raw) => {
                let shown = calc_numeric::format_real(raw, precision);
                buffer.set_result(&shown);
                (Outcome::Value(shown), None)
            }
            Err(error) => {
                let text = error.to_string();
                (Outcome::Error(text.clone()), Some(text))
            }
        };

    push_history(history, HistoryEntry { input, outcome }, history_limit);
    message
}

fn push_history(history: &mut Vec<HistoryEntry>, entry: HistoryEntry, limit: usize) {
    if limit == 0 {
        return;
    }
    while history.len() >= limit {
        history.remove(0);
    }
    history.push(entry);
}

pub fn recall(history: &[HistoryEntry], index: usize, buffer: &mut InputBuffer) {
    if let Some(entry) = history.get(index) {
        buffer.replace(&entry.input);
    }
}

/// Copies the visible answer — the same rounded text the row displays.
pub fn recall_result(history: &[HistoryEntry], index: usize, buffer: &mut InputBuffer) {
    if let Some(HistoryEntry {
        outcome: Outcome::Value(shown),
        ..
    }) = history.get(index)
    {
        buffer.set_result(shown);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EdgeSide, HistoryEntry, InputBuffer, Notation, Outcome, Precision, display_tokens,
        edge_after, edge_before, editable_notation, evaluate, insertion_positions, notation,
        recall, recall_result, submit,
    };

    const LIMIT: usize = 200;
    const P: Precision = Precision::DEFAULT;

    fn flatten(node: &Notation, out: &mut String) {
        match node {
            Notation::Text { text, .. } => out.push_str(text),
            Notation::Caret => out.push('|'),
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
        }
    }

    fn rendered(input: &str) -> String {
        let mut out = String::new();
        flatten(&notation(input), &mut out);
        out
    }

    fn caret_at(input: &str, cursor: usize) -> String {
        let mut out = String::new();
        flatten(&editable_notation(input, cursor), &mut out);
        out
    }

    #[test]
    fn cursor_moves_by_characters_and_stays_in_bounds() {
        let mut buffer = InputBuffer::new();
        buffer.insert("12+3");
        assert_eq!(buffer.cursor(), 4);
        buffer.move_left();
        assert_eq!(buffer.cursor(), 3);
        buffer.home();
        assert_eq!(buffer.cursor(), 0);
        buffer.move_left();
        assert_eq!(buffer.cursor(), 0);
        buffer.end();
        assert_eq!(buffer.cursor(), 4);
        buffer.move_right();
        assert_eq!(buffer.cursor(), 4);
        buffer.set_cursor(999);
        assert_eq!(buffer.cursor(), 4);
    }

    #[test]
    fn insert_and_backspace_happen_at_the_cursor() {
        let mut buffer = InputBuffer::new();
        buffer.insert("13");
        buffer.set_cursor(1);
        buffer.insert("2");
        assert_eq!(buffer.text(), "123");
        assert_eq!(buffer.cursor(), 2);
        buffer.backspace();
        assert_eq!(buffer.text(), "13");
        assert_eq!(buffer.cursor(), 1);
        buffer.home();
        buffer.backspace();
        assert_eq!(buffer.text(), "13");
    }

    #[test]
    fn caret_is_rendered_at_the_cursor() {
        assert_eq!(caret_at("12+3", 0), "|12+3");
        assert_eq!(caret_at("12+3", 2), "12|+3");
        assert_eq!(caret_at("12+3", 4), "12+3|");
        assert_eq!(caret_at("", 0), "|");
        assert_eq!(caret_at("125/8", 3), "(125|)/(8)");
        assert_eq!(caret_at("125/8", 4), "(125)/(|8)");
    }

    #[test]
    fn fraction_is_created_immediately_with_empty_denominator() {
        assert!(matches!(notation("5/"), Notation::Fraction { .. }));
        assert_eq!(rendered("5/"), "(5)/()");
        assert_eq!(caret_at("5/", 2), "(5)/(|)");
        assert_eq!(rendered("12+34/"), "12+(34)/()");
        assert_eq!(caret_at("12+34/", 6), "12+(34)/(|)");
    }

    #[test]
    fn parenthesized_numerator_is_unwrapped_for_display_only() {
        assert_eq!(rendered("(2+3)/"), "(2+3)/()");
        assert_eq!(rendered("(2+3)/4"), "(2+3)/(4)");
        assert_eq!(rendered("((2+3)*4)/"), "((2+3)*4)/()");
        assert_eq!(rendered("(12+3)/(4*5)"), "(12+3)/(4*5)");
        assert!((evaluate("(2+3)/4", P).unwrap() - 1.25).abs() < f64::EPSILON);
        assert!((evaluate("((2+3)*4)/5", P).unwrap() - 4.0).abs() < f64::EPSILON);
    }

    #[test]
    fn empty_numerator_slot_is_reachable() {
        assert_eq!(rendered("/8"), "()/(8)");
        assert_eq!(caret_at("/8", 0), "(|)/(8)");
    }

    #[test]
    fn cursor_visits_every_fraction_position_in_order() {
        let positions = insertion_positions("123/456");
        let offsets: Vec<usize> = positions.iter().map(|c| c.offset).collect();
        assert_eq!(offsets, vec![0, 0, 1, 2, 3, 4, 5, 6, 7, 7]);
        assert_eq!(
            positions.first().unwrap().edge.as_ref().unwrap().side,
            EdgeSide::Before
        );
        assert_eq!(
            positions.last().unwrap().edge.as_ref().unwrap().side,
            EdgeSide::After
        );

        let mut buffer = InputBuffer::new();
        buffer.replace("123/456");
        buffer.home();
        let mut seen = vec![buffer.caret()];
        for _ in 0..9 {
            buffer.move_right();
            seen.push(buffer.caret());
        }
        assert_eq!(seen, positions);
        assert!(buffer.at_end());
        for _ in 0..9 {
            buffer.move_left();
        }
        assert!(buffer.at_start());
        assert_eq!(buffer.caret(), positions[0]);
    }

    #[test]
    fn cursor_enters_and_leaves_numerator_and_denominator() {
        let mut buffer = InputBuffer::new();
        buffer.replace("(2+3)/4");
        buffer.home();
        assert_eq!(buffer.caret().edge.unwrap().side, EdgeSide::Before);
        buffer.move_right();
        assert_eq!(buffer.cursor(), 1);
        assert!(buffer.caret().edge.is_none());
        buffer.end();
        assert_eq!(buffer.caret().edge.unwrap().side, EdgeSide::After);
        buffer.move_left();
        assert!(buffer.caret().edge.is_none());
    }

    #[test]
    fn edge_helpers_resolve_nested_fractions() {
        let before = edge_before("1/2/3", 0);
        assert_eq!(before.edge.unwrap().side, EdgeSide::Before);
        let after = edge_after("1/2/3", 5);
        assert_eq!(after.clone().edge.unwrap().side, EdgeSide::After);
        let mut buffer = InputBuffer::new();
        buffer.replace("1/2/3");
        buffer.set_caret(after.clone());
        assert_eq!(buffer.caret(), after);
    }

    #[test]
    fn sign_toggle_is_an_involution() {
        for original in ["", "-", "5", "-5", "2+3", "-(2+3)", "0.5", "-0.5", "2*3"] {
            let mut buffer = InputBuffer::new();
            buffer.replace(original);
            buffer.toggle_sign();
            buffer.toggle_sign();
            assert_eq!(buffer.text(), original);
        }
    }

    #[test]
    fn typing_a_digit_after_equals_starts_a_new_expression() {
        let mut buffer = InputBuffer::new();
        buffer.insert("2+3");
        let mut history = Vec::new();
        assert_eq!(submit(&mut buffer, &mut history, LIMIT, P), None);
        assert_eq!(buffer.text(), "5");
        buffer.insert("7");
        assert_eq!(buffer.text(), "7");
    }

    #[test]
    fn failed_submit_keeps_the_input_and_records_the_error() {
        let mut buffer = InputBuffer::new();
        buffer.insert("1/0");
        let mut history = Vec::new();
        assert!(submit(&mut buffer, &mut history, LIMIT, P).is_some());
        assert_eq!(buffer.text(), "1/0");
        assert!(history[0].outcome.is_error());
    }

    #[test]
    fn copying_an_answer_copies_the_visible_rounded_text() {
        let mut buffer = InputBuffer::new();
        buffer.insert("1/3");
        let mut history = Vec::new();
        submit(&mut buffer, &mut history, LIMIT, P);
        let shown = history[0].outcome.text().to_string();
        assert_eq!(shown, "0.3333333333");
        buffer.clear();
        recall_result(&history, 0, &mut buffer);
        assert_eq!(buffer.text(), shown);
        assert_eq!(buffer.cursor(), shown.len());
    }

    #[test]
    fn precision_setting_flows_through_submission_and_copying() {
        let precision = Precision::new(2);
        let mut buffer = InputBuffer::new();
        buffer.insert("1/3");
        let mut history = Vec::new();
        submit(&mut buffer, &mut history, LIMIT, precision);
        assert_eq!(buffer.text(), "0.33");
        buffer.insert("+1");
        submit(&mut buffer, &mut history, LIMIT, precision);
        assert_eq!(buffer.text(), "1.33");
        buffer.clear();
        recall_result(&history, 0, &mut buffer);
        assert_eq!(buffer.text(), "0.33");
    }

    #[test]
    fn recall_restores_an_earlier_input() {
        let history = vec![HistoryEntry {
            input: "7*6".into(),
            outcome: Outcome::Value("42".into()),
        }];
        let mut buffer = InputBuffer::new();
        recall(&history, 0, &mut buffer);
        assert_eq!(buffer.text(), "7*6");
        recall(&history, 99, &mut buffer);
        assert_eq!(buffer.text(), "7*6");
    }

    #[test]
    fn recall_result_ignores_errors() {
        let history = vec![HistoryEntry {
            input: "1/0".into(),
            outcome: Outcome::Error("Division by zero".into()),
        }];
        let mut buffer = InputBuffer::new();
        buffer.replace("7");
        recall_result(&history, 0, &mut buffer);
        assert_eq!(buffer.text(), "7");
    }

    #[test]
    fn history_limit_drops_oldest_and_never_touches_the_buffer() {
        let mut history = Vec::new();
        let mut buffer = InputBuffer::new();
        for index in 1..=7 {
            buffer.clear();
            buffer.insert(&format!("{index}+0"));
            submit(&mut buffer, &mut history, 3, P);
            assert_eq!(buffer.text(), index.to_string());
        }
        let inputs: Vec<&str> = history.iter().map(|entry| entry.input.as_str()).collect();
        assert_eq!(inputs, vec!["5+0", "6+0", "7+0"]);
    }

    #[test]
    fn display_tokens_preserve_whitespace_and_flag_invalid_text() {
        let tokens = display_tokens("1 + ?");
        let joined: String = tokens.iter().map(|token| token.text.as_str()).collect();
        assert_eq!(joined, "1 + ?");
        assert!(
            tokens
                .iter()
                .any(|token| token.class == super::TokenClass::Invalid)
        );
    }

    #[test]
    fn fractions_render_vertically_without_changing_meaning() {
        assert!(matches!(notation("125/8"), Notation::Fraction { .. }));
        assert_eq!(rendered("125/8"), "(125)/(8)");
        assert_eq!(rendered("12+3/45"), "12+(3)/(45)");
        assert_eq!(rendered("1/2/3"), "((1)/(2))/(3)");
        assert!((evaluate("125/8", P).unwrap() - 15.625).abs() < f64::EPSILON);
    }
}
