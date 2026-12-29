//! Tokenization: classification, exponent handling, malformed-number flags and character
//! boundary spans.

use crate::{TemplateKind, TokenKind, lex};
use calc_domain::{Constant, Function};

#[test]
fn lexes_numbers_operators_and_parens() {
    let kinds: Vec<TokenKind> = lex("12+(3.5)").iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Number,
            TokenKind::Plus,
            TokenKind::OpenParen,
            TokenKind::Number,
            TokenKind::CloseParen
        ]
    );
}

#[test]
fn lexes_exponents_and_flags_malformed_numbers() {
    assert_eq!(lex("1.25e-10")[0].kind, TokenKind::Number);
    assert_eq!(lex("2e")[0].kind, TokenKind::InvalidNumber);
    assert_eq!(lex("2..3")[0].kind, TokenKind::InvalidNumber);
    assert_eq!(lex(".")[0].kind, TokenKind::InvalidNumber);
}

#[test]
fn spans_stay_on_character_boundaries() {
    let tokens = lex("\u{00e9}+1");
    assert_eq!(tokens[0].kind, TokenKind::Unknown);
    assert_eq!(tokens[0].span.end, 2);
    assert_eq!(tokens[1].kind, TokenKind::Plus);
}

#[test]
fn lexes_words_into_constants_functions_templates_and_variables() {
    assert_eq!(lex("pi")[0].kind, TokenKind::Constant(Constant::Pi));
    assert_eq!(lex("e")[0].kind, TokenKind::Constant(Constant::E));
    assert_eq!(
        lex("i")[0].kind,
        TokenKind::Constant(Constant::ImaginaryUnit)
    );
    assert_eq!(lex("inf")[0].kind, TokenKind::Infinity);
    assert_eq!(lex("sin")[0].kind, TokenKind::Function(Function::Sin));
    assert_eq!(lex("asin")[0].kind, TokenKind::Function(Function::Asin));
    assert_eq!(lex("sum")[0].kind, TokenKind::Template(TemplateKind::Sum));
    assert_eq!(
        lex("d")[0].kind,
        TokenKind::Template(TemplateKind::Differential)
    );
    assert_eq!(lex("x")[0].kind, TokenKind::Variable('x'));
    assert_eq!(lex("abc")[0].kind, TokenKind::Unknown);
    // A digit-led exponent stays a number, not the constant `e`.
    assert_eq!(lex("2e3")[0].kind, TokenKind::Number);
}
