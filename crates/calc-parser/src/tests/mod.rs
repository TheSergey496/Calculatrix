//! Parser tests, grouped by contract.
//!
//! * `lexer` — tokenization, classification and span boundaries.
//! * `strict` — evaluation grammar: precedence, associativity, spans, precise diagnostics,
//!   depth guards.
//! * `editing` — totality and losslessness: the editing tree must round-trip every
//!   intermediate state through its spans, agree with the strict parser on complete input,
//!   and keep incomplete structures editable.
//!
//! Shared oracles live in `support`.

mod support;

mod editing;
mod lexer;
mod strict;
