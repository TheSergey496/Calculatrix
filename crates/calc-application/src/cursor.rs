//! Caret vocabulary: a byte offset plus an optional explicit structure edge.
//!
//! Two caret positions can share a byte offset yet mean different things (the end of an
//! exponent versus after the whole power). The edge disambiguates them by naming the node
//! (via its full source span) and the side of it the caret sits on.

use calc_domain::Span;

/// Which side of a structured node an edge cursor sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EdgeSide {
    Before,
    After,
}

/// An explicit cursor on the *outside* edge of a particular structured node (fraction, power,
/// call, summation, product, derivative, differential). `span` is the node's full source span,
/// which uniquely identifies it among its siblings and ancestors, so two nodes that share a
/// boundary offset (a power and its exponent, a fraction and its denominator) are told apart.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StructureEdge {
    pub span: Span,
    pub side: EdgeSide,
}

/// A nested editing position: a byte `offset` plus, on a structure boundary, an explicit choice
/// of outside edge versus interior slot. Interior positions have `edge == None`; an edge
/// position is outside the node identified by `edge.span`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cursor {
    pub offset: usize,
    pub edge: Option<StructureEdge>,
}

impl Cursor {
    #[must_use]
    pub const fn at(offset: usize) -> Self {
        Self { offset, edge: None }
    }

    #[must_use]
    pub const fn edge(span: Span, side: EdgeSide) -> Self {
        Self {
            offset: match side {
                EdgeSide::Before => span.start,
                EdgeSide::After => span.end,
            },
            edge: Some(StructureEdge { span, side }),
        }
    }
}
