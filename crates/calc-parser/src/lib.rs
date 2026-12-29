//! Text -> `calc_domain::Expr` plus spans and diagnostics. Lexer + Pratt parser (ADR D2).
//!
//! Boundary: never evaluates, never resolves unit meaning, never knows about the UI.
//! The grammar is specified in `docs/grammar.md`.
//!
//! Two entry points with deliberately different contracts:
//!
//! * [`parse`] is the *strict* parser used for evaluation. It rejects incomplete or malformed
//!   input with a precise [`CalcError`].
//! * [`parse_editing`] is the *total* error-tolerant parser used for display and editing. It
//!   never fails and never drops a token: every intermediate editing state lowers to a
//!   structured tree built from real operands plus the editing-only nodes [`Expr::Hole`]
//!   (missing operand), [`Expr::Invalid`] (unattachable source, preserved verbatim) and
//!   [`Expr::Seq`] (adjacent fragments with no grammatical join). Rendering therefore never
//!   depends on the input being evaluable.
//!
//! Calculus notation is serialised as canonical function-like templates (`sin(…)`,
//! `sum(k,1,n,…)`, `diff(x,…)`, `d(x)`, …) which parse into the structural calculus nodes.
//! The notation layer renders them as two-dimensional mathematics; the text stays lossless.
//!
//! ## Module map
//!
//! * [`lexer`] — infallible tokenization with byte spans.
//! * [`templates`] — template vocabulary (slot arity) and node assembly.
//! * [`grammar`] — the shared precedence table and token cursor both parsers drive; keeping
//!   them shared is what makes the two parsers agree on complete input.
//! * [`strict`] — the evaluation parser: every malformed state is a precise error.
//! * [`editing`] — the total parser: systematic recovery into holes, invalid runs and seqs.
#![forbid(unsafe_code)]

pub use editing::parse_editing;
pub use lexer::{Token, TokenKind, lex};
pub use strict::parse;
pub use templates::TemplateKind;

mod editing;
mod grammar;
mod lexer;
mod strict;
mod templates;

#[cfg(test)]
mod tests;
