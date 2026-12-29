//! Flat semantic tokenization for the raw/accessible view of the input.
//!
//! Unlike the notation tree, this view is one-dimensional and preserves *every* source
//! character, including whitespace and invalid text, so nothing the user typed is invisible.

use crate::notation::TokenClass;
use calc_parser::TokenKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayToken {
    pub text: String,
    pub class: TokenClass,
}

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
