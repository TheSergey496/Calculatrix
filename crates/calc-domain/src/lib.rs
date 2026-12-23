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

/// Decimal places every result is rounded to before it is shown, stored or chained.
///
/// The ceiling is `MAX_DECIMALS`, not a policy choice: evaluation is `f64`, which carries
/// roughly 15–17 significant decimal digits. Asking for more would print binary noise rather
/// than mathematics. Truly arbitrary precision needs the exact-decimal engine deferred by
/// ADR D7; this type is the seam it plugs into, and raising `MAX_DECIMALS` is the only change
/// required at that point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Precision {
    decimals: u8,
}

impl Precision {
    pub const MAX_DECIMALS: u8 = 15;
    pub const DEFAULT: Self = Self { decimals: 10 };

    /// Clamped constructor: out-of-range requests saturate instead of failing.
    #[must_use]
    pub const fn new(decimals: u8) -> Self {
        Self {
            decimals: if decimals > Self::MAX_DECIMALS {
                Self::MAX_DECIMALS
            } else {
                decimals
            },
        }
    }

    #[must_use]
    pub const fn decimals(self) -> u8 {
        self.decimals
    }
}

impl Default for Precision {
    fn default() -> Self {
        Self::DEFAULT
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
/// Every node carries the full source `span` it covers, including any parentheses that wrap
/// it. Display code slices the original text with these spans, so rendering never has to
/// re-print numbers or guess where an operand ends. `op_span` stays separate so diagnostics
/// can point at the operator itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number {
        value: f64,
        span: Span,
    },
    Neg {
        operand: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
        op_span: Span,
    },
    /// A missing operand, produced only by the display-tolerant parser (`parse_incomplete`).
    /// It carries an empty span at the point where the operand would begin, so the notation
    /// tree can render an empty insertion slot (e.g. the denominator of a freshly typed `/`).
    /// The strict parser never produces it and the evaluator rejects it.
    Hole {
        span: Span,
    },
}

impl Expr {
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            Self::Number { span, .. }
            | Self::Neg { span, .. }
            | Self::Binary { span, .. }
            | Self::Hole { span } => *span,
        }
    }

    #[must_use]
    pub fn widened(self, span: Span) -> Self {
        match self {
            Self::Number { value, .. } => Self::Number { value, span },
            Self::Neg { operand, .. } => Self::Neg { operand, span },
            Self::Binary {
                op,
                lhs,
                rhs,
                op_span,
                ..
            } => Self::Binary {
                op,
                lhs,
                rhs,
                span,
                op_span,
            },
            Self::Hole { .. } => Self::Hole { span },
        }
    }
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

#[cfg(test)]
mod tests {
    use super::Precision;

    #[test]
    fn precision_clamps_to_the_representable_ceiling() {
        assert_eq!(Precision::new(0).decimals(), 0);
        assert_eq!(Precision::new(6).decimals(), 6);
        assert_eq!(Precision::new(200).decimals(), Precision::MAX_DECIMALS);
        assert_eq!(Precision::default().decimals(), 10);
    }
}
