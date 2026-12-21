//! Text -> `calc_domain::Expr` plus spans and diagnostics. Lexer + Pratt parser (ADR D2).
//!
//! Boundary: never evaluates, never resolves unit meaning, never knows about the UI.
#![forbid(unsafe_code)]
