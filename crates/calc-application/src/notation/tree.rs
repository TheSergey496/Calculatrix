//! Span and leaf queries over the notation tree, shared by lowering, caret embedding and
//! cursor positioning. Rows are transparent presentation groupings: span queries descend
//! through them, and `Caret` leaves never contribute a span.

use crate::cursor::StructureEdge;
use crate::notation::Notation;
use calc_domain::Span;

/// The span of a structured leaf (fraction or structured operator), if this node is one.
pub(crate) fn structure_span(node: &Notation) -> Option<Span> {
    match node {
        Notation::Fraction { span, .. } | Notation::Structured { span, .. } => Some(*span),
        _ => None,
    }
}

/// The source span a node covers (min start / max end over its leaves).
pub(crate) fn notation_span(node: &Notation) -> Option<Span> {
    match node {
        Notation::Text { span, .. }
        | Notation::Fraction { span, .. }
        | Notation::Structured { span, .. } => Some(*span),
        Notation::Row(parts) => {
            let mut iter = parts.iter().filter_map(notation_span);
            let first = iter.next()?;
            let (mut start, mut end) = (first.start, first.end);
            for span in iter {
                start = start.min(span.start);
                end = end.max(span.end);
            }
            Some(Span::new(start, end))
        }
        Notation::Caret => None,
    }
}

/// Wrap parts in a row, collapsing a single part to itself so presentation nesting stays flat.
pub(crate) fn row(parts: Vec<Notation>) -> Notation {
    if parts.len() == 1 {
        parts.into_iter().next().unwrap_or(Notation::Caret)
    } else {
        Notation::Row(parts)
    }
}

/// Whether an edge still refers to a live structured node in the notation.
pub(crate) fn edge_exists(node: &Notation, edge: &StructureEdge) -> bool {
    match node {
        Notation::Fraction {
            numerator,
            denominator,
            span,
            ..
        } => *span == edge.span || edge_exists(numerator, edge) || edge_exists(denominator, edge),
        Notation::Structured { slots, span, .. } => {
            *span == edge.span || slots.iter().any(|slot| edge_exists(slot, edge))
        }
        Notation::Row(parts) => parts.iter().any(|part| edge_exists(part, edge)),
        _ => false,
    }
}
