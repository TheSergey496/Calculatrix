//! The notation tree: the presentation model the UI lays out as two-dimensional mathematics.
//!
//! [`notation`] lowers the *total editing parser's* output, so any intermediate editing state
//! renders structurally. [`editable_notation_at`] additionally embeds exactly one `Caret` leaf
//! at a nested cursor position (see [`caret`]); [`lower`] converts `Expr` nodes into notation
//! (see [`lower`]); [`tree`] provides span/leaf queries shared with cursor positioning.

mod caret;
mod lower;
mod tree;

pub(crate) use lower::outer_parens_match;
pub(crate) use tree::{edge_exists, notation_span, structure_span};

use crate::cursor::Cursor;
use calc_domain::{Function, Span};

/// Semantic classification for display. The UI maps these to CSS classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenClass {
    Number,
    Operator,
    Paren,
    Whitespace,
    Invalid,
    Constant,
    Function,
    Variable,
}

/// The layout kind of a structured operator. The notation tree carries only the editable
/// `slots` (in source order); the surrounding glyphs are presentation derived by the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructKind {
    /// A named function application; slots: `[argument]`.
    Call(Function),
    /// Exponentiation; slots: `[base, exponent]`.
    Power,
    /// Summation; slots: `[index, lower, upper, body]`.
    Sum,
    /// Product; slots: `[index, lower, upper, body]`.
    Prod,
    /// Differentiation; slots: `[variable, operand]` or `[variable, order, operand]`.
    Derivative { partial: bool },
    /// A differential `dx`; slots: `[variable]`.
    Differential,
}

/// Notation tree. `Text` leaves carry absolute source spans for cursor placement and tap
/// hit-testing. An empty `Text` leaf is an explicit insertion slot. An `atomic` leaf is a single
/// indivisible tap target with no interior cursor positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notation {
    Text {
        text: String,
        class: TokenClass,
        span: Span,
        atomic: bool,
    },
    Row(Vec<Notation>),
    Fraction {
        numerator: Box<Notation>,
        denominator: Box<Notation>,
        /// Full source span of the division, incl. any grouping parens stripped from display.
        span: Span,
        /// Byte offset of the `/`; splits numerator-side from denominator-side offsets.
        slash: usize,
    },
    /// A structured operator with ordered editable slots and a layout kind.
    Structured {
        kind: StructKind,
        slots: Vec<Notation>,
        span: Span,
    },
    Caret,
}

/// Notation for history rows and the active line, built from the total editing parser.
#[must_use]
pub fn notation(input: &str) -> Notation {
    lower::lower(&calc_parser::parse_editing(input), input)
}

/// Active-line notation with an interior caret at `cursor` (no structure edge).
#[must_use]
pub fn editable_notation(input: &str, cursor: usize) -> Notation {
    editable_notation_at(input, &Cursor::at(cursor))
}

/// Active-line notation: one leaf per character (tap targets) plus a `Caret` at the nested
/// `caret` position — inside a slot, or on the outside edge of a structured node.
#[must_use]
pub fn editable_notation_at(input: &str, caret: &Cursor) -> Notation {
    let mut placement = caret::Placement::new(caret);
    let node = caret::explode(notation(input), &mut placement, false, false);
    if placement.placed {
        node
    } else {
        Notation::Row(vec![node, Notation::Caret])
    }
}

/// Public span accessor for UI hit-testing (region boundaries).
#[must_use]
pub fn span_of(node: &Notation) -> Option<Span> {
    notation_span(node)
}
