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

/// Mathematical notation tree built from the parsed expression and the original source text.
/// `Text` leaves carry absolute source spans so the UI can place a cursor and hit-test taps
/// without parsing anything itself.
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
/// `cursor` is a byte offset that always sits on a character boundary. `settled` means the
/// buffer holds a result: typing a digit then starts fresh, typing an operator chains.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputBuffer {
    text: String,
    cursor: usize,
    settled: bool,
}

impl InputBuffer {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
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

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn set_cursor(&mut self, position: usize) {
        let mut position = position.min(self.text.len());
        while position > 0 && !self.text.is_char_boundary(position) {
            position -= 1;
        }
        self.cursor = position;
    }

    pub fn move_left(&mut self) {
        self.cursor = self.previous_boundary();
        self.settled = false;
    }

    pub fn move_right(&mut self) {
        self.cursor = self.next_boundary();
        self.settled = false;
    }

    pub fn home(&mut self) {
        self.cursor = 0;
        self.settled = false;
    }

    pub fn end(&mut self) {
        self.cursor = self.text.len();
        self.settled = false;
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
            .map_or(self.cursor, |ch| self.cursor + ch.len_utf8())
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
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let previous = self.previous_boundary();
        self.text.replace_range(previous..self.cursor, "");
        self.cursor = previous;
        self.settled = false;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.settled = false;
    }

    pub fn replace(&mut self, text: &str) {
        self.text = text.to_string();
        self.cursor = self.text.len();
        self.settled = false;
    }

    fn set_result(&mut self, text: &str) {
        self.replace(text);
        self.settled = true;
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

/// The single evaluation entry point, rounded to the configured precision.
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

/// Notation for history rows: compact leaves, no caret.
#[must_use]
pub fn notation(input: &str) -> Notation {
    match calc_parser::parse(input) {
        Ok(expr) => lower(&expr, input),
        Err(_) => row(text_nodes(input, Span::new(0, input.len()))),
    }
}

/// Notation for the active line: one leaf per character so a tap can place the caret at any
/// character, plus a `Caret` node at the cursor.
#[must_use]
pub fn editable_notation(input: &str, cursor: usize) -> Notation {
    let mut placed = false;
    let node = explode(notation(input), cursor, &mut placed);
    if placed {
        node
    } else {
        Notation::Row(vec![node, Notation::Caret])
    }
}

fn explode(node: Notation, cursor: usize, placed: &mut bool) -> Notation {
    match node {
        Notation::Text { text, class, span } => {
            let mut parts = Vec::new();
            let mut offset = span.start;
            for ch in text.chars() {
                let next = offset + ch.len_utf8();
                if !*placed && cursor <= offset {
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
            if !*placed && cursor <= offset {
                parts.push(Notation::Caret);
                *placed = true;
            }
            row(parts)
        }
        Notation::Row(children) => row(children
            .into_iter()
            .map(|child| explode(child, cursor, placed))
            .collect()),
        Notation::Fraction {
            numerator,
            denominator,
        } => Notation::Fraction {
            numerator: Box::new(explode(*numerator, cursor, placed)),
            denominator: Box::new(explode(*denominator, cursor, placed)),
        },
        Notation::Caret => Notation::Caret,
    }
}

fn lower(expr: &Expr, source: &str) -> Notation {
    let span = expr.span();
    match expr {
        Expr::Number { .. } => row(text_nodes(source, span)),
        Expr::Neg { operand, .. } => {
            let inner = operand.span();
            let mut parts = text_nodes(source, Span::new(span.start, inner.start));
            parts.push(lower(operand, source));
            parts.extend(text_nodes(source, Span::new(inner.end, span.end)));
            row(parts)
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let left = lhs.span();
            let right = rhs.span();
            let mut parts = text_nodes(source, Span::new(span.start, left.start));
            if *op == BinaryOp::Div {
                parts.push(Notation::Fraction {
                    numerator: Box::new(lower(lhs, source)),
                    denominator: Box::new(lower(rhs, source)),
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
        HistoryEntry, InputBuffer, Notation, Outcome, Precision, display_tokens, editable_notation,
        evaluate, notation, recall, recall_result, submit,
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
            input: "7*6".to_string(),
            outcome: Outcome::Value("42".to_string()),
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
            input: "1/0".to_string(),
            outcome: Outcome::Error("Division by zero".to_string()),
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
        let joined: String = tokens.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(joined, "1 + ?");
        assert!(tokens.iter().any(|t| t.class == super::TokenClass::Invalid));
    }

    #[test]
    fn fractions_render_vertically_without_changing_meaning() {
        assert!(matches!(notation("125/8"), Notation::Fraction { .. }));
        assert_eq!(rendered("125/8"), "(125)/(8)");
        assert_eq!(rendered("12+3/45"), "12+(3)/(45)");
        assert_eq!(rendered("(12+3)/(4*5)"), "((12+3))/((4*5))");
        assert_eq!(rendered("1/2/3"), "((1)/(2))/(3)");
        assert!((evaluate("125/8", P).unwrap() - 15.625).abs() < f64::EPSILON);
    }

    #[test]
    fn incomplete_input_still_renders_as_typed() {
        assert_eq!(rendered("125/"), "125/");
        assert_eq!(caret_at("125/", 4), "125/|");
    }
}
