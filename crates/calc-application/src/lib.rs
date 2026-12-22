//! Use-case orchestration: evaluate, edit, recall. Owns the input model and history policy,
//! and re-exports the domain types the UI is allowed to see.
//!
//! Boundary: implements no mathematical algorithms. The only crate the UI may depend on.
#![forbid(unsafe_code)]

pub use calc_domain::{CalcError, Expr};

use calc_parser::TokenKind;

/// In-memory history cap for Phase One. Persistence arrives in P2 (`calc-storage`).
const MAX_HISTORY: usize = 200;

/// Semantic classification for display. The UI maps these to CSS classes; no CSS names leak
/// into the core.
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

/// The editable expression.
///
/// `settled` means "the buffer currently holds a result". Typing a digit or a decimal point
/// then starts a new expression, while typing an operator continues from the result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputBuffer {
    text: String,
    settled: bool,
}

impl InputBuffer {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            text: String::new(),
            settled: false,
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn insert(&mut self, text: &str) {
        let starts_number =
            !text.is_empty() && (text == "." || text.chars().all(|c| c.is_ascii_digit()));
        if self.settled && starts_number {
            self.text.clear();
        }
        self.text.push_str(text);
        self.settled = false;
    }

    pub fn backspace(&mut self) {
        self.text.pop();
        self.settled = false;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.settled = false;
    }

    pub fn replace(&mut self, text: &str) {
        self.text = text.to_string();
        self.settled = false;
    }

    fn set_result(&mut self, text: &str) {
        self.text = text.to_string();
        self.settled = true;
    }

    /// Negates the whole expression. Plain numbers get a leading sign; anything else is
    /// wrapped in `-( ... )`. Applying it twice restores the original text.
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
        self.text = replacement;
        self.settled = false;
    }
}

fn is_plain_number(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| c.is_ascii_digit() || c == '.')
        && text.chars().filter(|&c| c == '.').count() <= 1
}

/// The single evaluation entry point for the whole application.
pub fn evaluate(input: &str) -> Result<f64, CalcError> {
    calc_numeric::evaluate(&calc_parser::parse(input)?)
}

/// Tokenizes for display, preserving whitespace so the rendered text matches what was typed.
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

/// Evaluates the buffer, appends a history entry, and returns the error message if it failed.
///
/// On success the buffer becomes the result so calculations can be chained. On failure the
/// buffer is left untouched so the user can fix the expression.
pub fn submit(buffer: &mut InputBuffer, history: &mut Vec<HistoryEntry>) -> Option<String> {
    let input = buffer.text().trim().to_string();
    if input.is_empty() {
        return None;
    }

    let (outcome, message) = match evaluate(&input) {
        Ok(value) => {
            let shown = calc_numeric::format_real(value);
            buffer.set_result(&shown);
            (Outcome::Value(shown), None)
        }
        Err(error) => {
            let text = error.to_string();
            (Outcome::Error(text.clone()), Some(text))
        }
    };

    if history.len() >= MAX_HISTORY {
        history.remove(0);
    }
    history.push(HistoryEntry { input, outcome });
    message
}

/// Loads a previous input back into the buffer for editing.
pub fn recall(history: &[HistoryEntry], index: usize, buffer: &mut InputBuffer) {
    if let Some(entry) = history.get(index) {
        buffer.replace(&entry.input);
    }
}

#[cfg(test)]
mod tests {
    use super::{HistoryEntry, InputBuffer, Outcome, TokenClass, display_tokens, recall, submit};

    #[test]
    fn sign_toggle_is_an_involution() {
        for original in ["", "-", "5", "-5", "2+3", "-(2+3)", "0.5", "-0.5", "2*3"] {
            let mut buffer = InputBuffer::new();
            buffer.replace(original);
            buffer.toggle_sign();
            buffer.toggle_sign();
            assert_eq!(
                buffer.text(),
                original,
                "round trip failed for {original:?}"
            );
        }
    }

    #[test]
    fn typing_a_digit_after_equals_starts_a_new_expression() {
        let mut buffer = InputBuffer::new();
        buffer.insert("2+3");
        let mut history = Vec::new();
        assert_eq!(submit(&mut buffer, &mut history), None);
        assert_eq!(buffer.text(), "5");
        buffer.insert("7");
        assert_eq!(buffer.text(), "7");
    }

    #[test]
    fn typing_an_operator_after_equals_chains() {
        let mut buffer = InputBuffer::new();
        buffer.insert("2+3");
        let mut history = Vec::new();
        submit(&mut buffer, &mut history);
        buffer.insert("*4");
        assert_eq!(buffer.text(), "5*4");
        submit(&mut buffer, &mut history);
        assert_eq!(buffer.text(), "20");
        assert_eq!(history.len(), 2);
    }

    #[test]
    fn failed_submit_keeps_the_input_and_records_the_error() {
        let mut buffer = InputBuffer::new();
        buffer.insert("1/0");
        let mut history = Vec::new();
        let message = submit(&mut buffer, &mut history);
        assert!(message.is_some());
        assert_eq!(buffer.text(), "1/0");
        assert_eq!(history.len(), 1);
        assert!(history[0].outcome.is_error());
    }

    #[test]
    fn empty_submit_is_a_no_op() {
        let mut buffer = InputBuffer::new();
        let mut history: Vec<HistoryEntry> = Vec::new();
        assert_eq!(submit(&mut buffer, &mut history), None);
        assert_eq!(history, [] as [HistoryEntry; 0]);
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
    fn display_tokens_preserve_whitespace_and_flag_invalid_text() {
        let tokens = display_tokens("1 + ?");
        let joined: String = tokens.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(joined, "1 + ?");
        assert_eq!(tokens[1].class, TokenClass::Whitespace);
        assert_eq!(tokens[4].class, TokenClass::Invalid);
    }
}
