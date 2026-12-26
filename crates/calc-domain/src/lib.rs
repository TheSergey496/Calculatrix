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
///
/// `Hole`, `Invalid` and `Seq` are *editing-only* nodes: they are produced exclusively by the
/// total, error-tolerant [`calc_parser::parse_editing`] so that every intermediate editing
/// state has a structured representation. The strict parser never produces them and the
/// evaluator rejects them, so rendering is fully independent of evaluability.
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
    /// A missing operand: an empty insertion slot at a single point (`span.start == span.end`
    /// in its raw form). Produced only by `parse_editing`, e.g. the denominator of a freshly
    /// typed `/`, the right side of a trailing `+`, or an empty numerator. When grouping
    /// parentheses wrap a bare hole the parser wraps it in a [`Expr::Seq`] so the parentheses
    /// stay visible; the hole itself keeps its point span. The evaluator rejects it.
    Hole {
        span: Span,
    },
    /// A run of source that the grammar cannot attach: an invalid number (`2..3`), an unknown
    /// character, a stray closing parenthesis at the top level, or an over-deep tail. The
    /// original text is preserved verbatim in `span`, rendered with the invalid-token style
    /// and editable character by character. Never silently dropped; the evaluator rejects it.
    Invalid {
        span: Span,
    },
    /// Adjacent fragments with no grammatical connection (juxtaposition such as `2 3` or
    /// `2(3)`, or a group whose only content is a hole). Items are in source order and do not
    /// overlap; the gaps between them — operators, parentheses, whitespace — are preserved
    /// verbatim by the renderer. The evaluator rejects it. This is the general recovery node:
    /// future notation that cannot yet be bound still lands here without losing input.
    Seq {
        items: Vec<Expr>,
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
            | Self::Hole { span }
            | Self::Invalid { span }
            | Self::Seq { span, .. } => *span,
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
            Self::Invalid { .. } => Self::Invalid { span },
            Self::Seq { items, .. } => Self::Seq { items, span },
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
