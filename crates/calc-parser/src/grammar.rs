//! Shared parser machinery: the infix precedence table and the token cursor both parsers
//! drive. Keeping the table and cursor in one place is what guarantees the strict and editing
//! parsers agree on precedence, associativity and spans for complete input.

use crate::lexer::{Token, TokenKind};
use calc_domain::BinaryOp;

/// Binding power of prefix `-`: tighter than `*` and `/`, looser than `^`.
pub(crate) const NEG_BP: u8 = 5;
/// Guards against stack exhaustion on pathological nesting.
pub(crate) const MAX_DEPTH: u8 = 64;

pub(crate) const fn infix(kind: TokenKind) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::Plus => Some((BinaryOp::Add, 1, 2)),
        TokenKind::Minus => Some((BinaryOp::Sub, 1, 2)),
        TokenKind::Star => Some((BinaryOp::Mul, 3, 4)),
        TokenKind::Slash => Some((BinaryOp::Div, 3, 4)),
        // Right-associative and tighter than prefix `-`: `-2^2` is `-(2^2)`, `2^3^2` is
        // `2^(3^2)`.
        TokenKind::Caret => Some((BinaryOp::Pow, 7, 7)),
        _ => None,
    }
}

pub(crate) struct Parser<'a> {
    pub(crate) source: &'a str,
    pub(crate) tokens: Vec<Token>,
    pub(crate) pos: usize,
    /// Number of grouping parentheses currently open; lets recovery tell a `)` that closes an
    /// enclosing group from a stray top-level `)`.
    pub(crate) groups: u8,
}

impl Parser<'_> {
    pub(crate) fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }
}
