//! Infallible tokenization. Spans are byte offsets on character boundaries.
//!
//! Malformed input is classified, never rejected: `InvalidNumber` and `Unknown` tokens let the
//! display tokenizer colour offending text and let the editing parser preserve it verbatim.

use crate::templates::TemplateKind;
use calc_domain::{Constant, Function, Span};

/// Lexical classification. `InvalidNumber` and `Unknown` are produced instead of failing so
/// that the display tokenizer can still colour the offending text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Number,
    InvalidNumber,
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Comma,
    OpenParen,
    CloseParen,
    Constant(Constant),
    Function(Function),
    Template(TemplateKind),
    Variable(char),
    Infinity,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Infallible tokenizer. Spans are byte offsets on character boundaries.
#[must_use]
pub fn lex(input: &str) -> Vec<Token> {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut tokens = Vec::new();
    let mut k = 0;

    while k < chars.len() {
        let (start, c) = chars[k];
        if c.is_whitespace() {
            k += 1;
            continue;
        }

        if c.is_ascii_digit() || c == '.' {
            tokens.push(lex_number(&chars, &mut k, input));
            continue;
        }

        if c.is_ascii_alphabetic() {
            let mut j = k;
            while j < chars.len() && chars[j].1.is_ascii_alphabetic() {
                j += 1;
            }
            let end = offset(&chars, j, input.len());
            let word = &input[start..end];
            tokens.push(Token {
                kind: classify_word(word),
                span: Span::new(start, end),
            });
            k = j;
            continue;
        }

        let kind = match c {
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '^' => TokenKind::Caret,
            ',' => TokenKind::Comma,
            '(' => TokenKind::OpenParen,
            ')' => TokenKind::CloseParen,
            _ => TokenKind::Unknown,
        };
        tokens.push(Token {
            kind,
            span: Span::new(start, start + c.len_utf8()),
        });
        k += 1;
    }

    tokens
}

/// Scan a numeric literal starting at `chars[*k]` (a digit or `.`), advancing `*k` past it.
/// More than one dot, a bare `.`, or an exponent marker with no digits classifies the whole
/// run as `InvalidNumber` rather than splitting it.
fn lex_number(chars: &[(usize, char)], k: &mut usize, input: &str) -> Token {
    let start = chars[*k].0;
    let mut dots = 0usize;
    while *k < chars.len() {
        let ch = chars[*k].1;
        if ch.is_ascii_digit() {
            *k += 1;
        } else if ch == '.' {
            dots += 1;
            *k += 1;
        } else {
            break;
        }
    }
    let mut end = offset(chars, *k, input.len());
    let mut kind = if dots > 1 || &input[start..end] == "." {
        TokenKind::InvalidNumber
    } else {
        TokenKind::Number
    };

    // Optional exponent, so formatted results such as `1.25e-10` can be re-entered.
    if *k < chars.len() && matches!(chars[*k].1, 'e' | 'E') {
        let mut j = *k + 1;
        if j < chars.len() && matches!(chars[j].1, '+' | '-') {
            j += 1;
        }
        let digits_start = j;
        while j < chars.len() && chars[j].1.is_ascii_digit() {
            j += 1;
        }
        if j == digits_start {
            kind = TokenKind::InvalidNumber;
        } else {
            *k = j;
            end = offset(chars, *k, input.len());
        }
    }

    Token {
        kind,
        span: Span::new(start, end),
    }
}

fn classify_word(word: &str) -> TokenKind {
    match word {
        "pi" => return TokenKind::Constant(Constant::Pi),
        "e" => return TokenKind::Constant(Constant::E),
        "i" => return TokenKind::Constant(Constant::ImaginaryUnit),
        "inf" => return TokenKind::Infinity,
        "diff" => return TokenKind::Template(TemplateKind::Diff),
        "pdiff" => return TokenKind::Template(TemplateKind::PDiff),
        "sum" => return TokenKind::Template(TemplateKind::Sum),
        "prod" => return TokenKind::Template(TemplateKind::Prod),
        "d" => return TokenKind::Template(TemplateKind::Differential),
        _ => {}
    }
    if let Some(function) = Function::from_name(word) {
        return TokenKind::Function(function);
    }
    let mut chars = word.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        return TokenKind::Variable(ch);
    }
    TokenKind::Unknown
}

fn offset(chars: &[(usize, char)], index: usize, len: usize) -> usize {
    chars.get(index).map_or(len, |&(byte, _)| byte)
}
