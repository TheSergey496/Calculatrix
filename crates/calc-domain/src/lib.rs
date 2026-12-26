//! Shared mathematical vocabulary: expressions, values, dimensions, errors, evaluation ports.
//!
//! Boundary: no algorithms, no I/O, no platform APIs. Nothing here depends on another
//! Calculatrix crate.
#![forbid(unsafe_code)]

/// A half-open byte range in the source text, always on UTF-8 character boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

/// Binary operators. `Pow` (`^`) binds tighter than prefix `-` and is right-associative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

/// Mathematical constants. `ImaginaryUnit` is distinct from any variable named `i`: it is a
/// reserved constant node, so the expression model never confuses the two. Its evaluation is
/// explicitly unsupported while the engine is real-valued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constant {
    Pi,
    E,
    ImaginaryUnit,
}

impl Constant {
    /// The glyph shown in notation (the source keeps the spelled form, e.g. `pi`).
    #[must_use]
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Pi => "\u{03c0}",
            Self::E => "e",
            Self::ImaginaryUnit => "i",
        }
    }
}

/// Named single-argument functions. Inverse trig functions are rendered with a `⁻¹` superscript
/// but parsed from the `a`-prefixed spelling (`asin`, …). All angles are radians.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Sin,
    Cos,
    Tan,
    Cot,
    Sec,
    Csc,
    Asin,
    Acos,
    Atan,
    Acot,
    Asec,
    Acsc,
}

impl Function {
    pub const ALL: [Self; 12] = [
        Self::Sin,
        Self::Cos,
        Self::Tan,
        Self::Cot,
        Self::Sec,
        Self::Csc,
        Self::Asin,
        Self::Acos,
        Self::Atan,
        Self::Acot,
        Self::Asec,
        Self::Acsc,
    ];

    /// The canonical source spelling recognised by the lexer.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Cot => "cot",
            Self::Sec => "sec",
            Self::Csc => "csc",
            Self::Asin => "asin",
            Self::Acos => "acos",
            Self::Atan => "atan",
            Self::Acot => "acot",
            Self::Asec => "asec",
            Self::Acsc => "acsc",
        }
    }

    /// The glyph shown in notation.
    #[must_use]
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Cot => "cot",
            Self::Sec => "sec",
            Self::Csc => "csc",
            Self::Asin => "sin\u{207b}\u{00b9}",
            Self::Acos => "cos\u{207b}\u{00b9}",
            Self::Atan => "tan\u{207b}\u{00b9}",
            Self::Acot => "cot\u{207b}\u{00b9}",
            Self::Asec => "sec\u{207b}\u{00b9}",
            Self::Acsc => "csc\u{207b}\u{00b9}",
        }
    }

    #[must_use]
    pub fn from_name(text: &str) -> Option<Self> {
        match text.as_bytes() {
            b"sin" => Some(Self::Sin),
            b"cos" => Some(Self::Cos),
            b"tan" => Some(Self::Tan),
            b"cot" => Some(Self::Cot),
            b"sec" => Some(Self::Sec),
            b"csc" => Some(Self::Csc),
            b"asin" => Some(Self::Asin),
            b"acos" => Some(Self::Acos),
            b"atan" => Some(Self::Atan),
            b"acot" => Some(Self::Acot),
            b"asec" => Some(Self::Asec),
            b"acsc" => Some(Self::Acsc),
            _ => None,
        }
    }
}

/// Finite/infinite summation or product. The bound `Infinity` marks the infinite variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BigOpKind {
    Sum,
    Prod,
}

/// Ordinary (`d/dx`) versus partial (`∂/∂x`) differentiation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DerivKind {
    Ordinary,
    Partial,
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
///
/// The calculus nodes (`Call`, `BigOp`, `Derivative`, `Differential`) are structural: each owns
/// its editable sub-expressions as children, never a string of special characters. The source
/// text is their lossless serialization (a canonical function-like spelling); the notation
/// layer renders them as two-dimensional mathematics.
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
    /// A mathematical constant (`pi`, `e`, `i`).
    Constant {
        constant: Constant,
        span: Span,
    },
    /// The infinity marker (`inf`), used as an unbounded summation/product limit.
    Infinity {
        span: Span,
    },
    /// A single-letter variable (`x`, `y`, `k`, …). Reserved constants/functions never become
    /// variables. Free variables are not evaluable until bound (e.g. as a summation index).
    Variable {
        name: char,
        span: Span,
    },
    /// A named function applied to one editable argument: `sin(…)`. `name_span` covers the
    /// spelled name; the argument is a full sub-expression.
    Call {
        function: Function,
        arg: Box<Expr>,
        name_span: Span,
        span: Span,
    },
    /// Summation or product with independently editable index, lower limit, upper limit and
    /// body: `sum(k, 1, n, …)`. Slots are stored in source order.
    BigOp {
        kind: BigOpKind,
        index: Box<Expr>,
        lower: Box<Expr>,
        upper: Box<Expr>,
        body: Box<Expr>,
        name_span: Span,
        span: Span,
    },
    /// Differentiation operator applied to an operand: `diff(x, …)` / `pdiff(x, …)`, with an
    /// optional order slot for higher orders: `diff(x, 2, …)`.
    Derivative {
        kind: DerivKind,
        variable: Box<Expr>,
        order: Option<Box<Expr>>,
        operand: Box<Expr>,
        name_span: Span,
        span: Span,
    },
    /// A differential `d(x)`, rendered `dx`. Ratios such as `dy/dx` are ordinary divisions of
    /// two differentials and reuse the fraction machinery.
    Differential {
        variable: Box<Expr>,
        name_span: Span,
        span: Span,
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
            | Self::Constant { span, .. }
            | Self::Infinity { span }
            | Self::Variable { span, .. }
            | Self::Call { span, .. }
            | Self::BigOp { span, .. }
            | Self::Derivative { span, .. }
            | Self::Differential { span, .. }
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
            Self::Constant { constant, .. } => Self::Constant { constant, span },
            Self::Infinity { .. } => Self::Infinity { span },
            Self::Variable { name, .. } => Self::Variable { name, span },
            Self::Call {
                function,
                arg,
                name_span,
                ..
            } => Self::Call {
                function,
                arg,
                name_span,
                span,
            },
            Self::BigOp {
                kind,
                index,
                lower,
                upper,
                body,
                name_span,
                ..
            } => Self::BigOp {
                kind,
                index,
                lower,
                upper,
                body,
                name_span,
                span,
            },
            Self::Derivative {
                kind,
                variable,
                order,
                operand,
                name_span,
                ..
            } => Self::Derivative {
                kind,
                variable,
                order,
                operand,
                name_span,
                span,
            },
            Self::Differential {
                variable,
                name_span,
                ..
            } => Self::Differential {
                variable,
                name_span,
                span,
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
    #[error("Result is undefined")]
    Undefined,
    #[error("Unknown variable at position {}", at + 1)]
    UnknownVariable { at: usize },
    #[error("Summation bounds must be integers with lower ≤ upper")]
    InvalidBounds,
    #[error("Too many terms to evaluate")]
    TooManyTerms,
    #[error("{feature} is not supported yet")]
    Unsupported { feature: &'static str },
}

#[cfg(test)]
mod tests {
    use super::{Constant, Function, Precision};

    #[test]
    fn precision_clamps_to_the_representable_ceiling() {
        assert_eq!(Precision::new(0).decimals(), 0);
        assert_eq!(Precision::new(6).decimals(), 6);
        assert_eq!(Precision::new(200).decimals(), Precision::MAX_DECIMALS);
        assert_eq!(Precision::default().decimals(), 10);
    }

    #[test]
    fn function_names_round_trip() {
        for function in Function::ALL {
            assert_eq!(Function::from_name(function.name()), Some(function));
            assert_ne!(function.glyph(), "");
        }
        assert_eq!(Function::from_name("nope"), None);
    }

    #[test]
    fn constant_glyphs_are_distinct() {
        assert_eq!(Constant::Pi.glyph(), "\u{03c0}");
        assert_eq!(Constant::E.glyph(), "e");
        assert_eq!(Constant::ImaginaryUnit.glyph(), "i");
    }
}
