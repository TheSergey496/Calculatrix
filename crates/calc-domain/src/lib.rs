//! Shared mathematical vocabulary: expressions, values, dimensions, errors, evaluation ports.
//!
//! Boundary: no algorithms, no I/O, no platform APIs. Nothing here depends on another
//! Calculatrix crate.
#![forbid(unsafe_code)]

/// A half-open byte range in the source text, always on UTF-8 character boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

/// Binary operators supported in Phase One.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
}

/// A parsed expression tree.
///
/// Deliberately a boxed recursive tree for now. When a CAS arrives (ADR D1) this may move
/// to an arena with hash-consing; the parser is the only producer, so the change is contained.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    Neg {
        operand: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
}

/// Every failure the core can report. `at` is a zero-based byte offset; messages are 1-based.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CalcError {
    #[error("Nothing to calculate")]
    Empty,
    #[error("Unexpected character at position {}", at + 1)]
    UnexpectedCharacter { at: usize },
    #[error("Malformed number at position {}", at + 1)]
    InvalidNumber { at: usize },
    #[error("Expression is incomplete")]
    UnexpectedEnd,
    #[error("Unmatched parenthesis at position {}", at + 1)]
    UnmatchedParen { at: usize },
    #[error("Expected a number at position {}", at + 1)]
    ExpectedNumber { at: usize },
    #[error("Expected an operator at position {}", at + 1)]
    ExpectedOperator { at: usize },
    #[error("Division by zero at position {}", at + 1)]
    DivisionByZero { at: usize },
    #[error("Result is too large to represent")]
    Overflow,
    #[error("Expression is nested too deeply")]
    NestingTooDeep,
}
