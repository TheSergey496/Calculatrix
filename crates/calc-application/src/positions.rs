//! The canonical insertion sequence and tap-to-caret mapping.
//!
//! Every structured node contributes an outside before-edge, its slot interiors (each slot is
//! an independent editing container), and an outside after-edge. Boundary ownership is decided
//! between *effective* neighbouring leaves (rows are transparent), so a junction offset is
//! owned by exactly one structure edge and never duplicated by an adjacent plain stop. Offsets
//! are non-decreasing and identities unique, which makes index navigation monotone, reversible
//! and cycle-free.

use crate::cursor::{Cursor, EdgeSide};
use crate::notation::{Notation, notation, notation_span, structure_span};
use calc_domain::Span;

/// The canonical, ordered, unique insertion positions for `text`, in document order. Every
/// structured node contributes an outside before-edge, its slot interiors (each slot is an
/// independent container), and an outside after-edge. Boundary ownership is decided between
/// *effective* neighbouring leaves (rows are transparent), so junction offsets are owned by
/// exactly one structure edge and never duplicated by an adjacent plain stop, regardless of how
/// deeply the structure is nested inside sibling rows. Offsets are non-decreasing and identities
/// are unique, so index navigation is monotone, reversible and cycle-free.
#[must_use]
pub fn insertion_positions(text: &str) -> Vec<Cursor> {
    let tree = notation(text);
    let mut out = Vec::new();
    collect_container(&tree, &mut out);
    // Adjacent text leaves share boundary offsets; those are identical identities. Ownership
    // rules guarantee no non-adjacent duplicates exist (asserted by the traversal tests).
    out.dedup();
    out
}

/// Collect the stops of one editing container: flatten transparent rows, then walk the effective
/// leaves in source order applying boundary ownership between neighbours. Slot interiors are
/// collected as fresh containers, so a slot's first and last stops always exist.
fn collect_container(node: &Notation, out: &mut Vec<Cursor>) {
    let mut leaves: Vec<&Notation> = Vec::new();
    flatten_leaves(node, &mut leaves);
    for (index, leaf) in leaves.iter().enumerate() {
        let span = notation_span(leaf);
        let skip_start = index > 0
            && structure_span(leaves[index - 1])
                .zip(span)
                .is_some_and(|(prev, cur)| prev.end == cur.start);
        let skip_end = leaves
            .get(index + 1)
            .and_then(|next| structure_span(next))
            .zip(span)
            .is_some_and(|(next, cur)| next.start == cur.end);
        match leaf {
            Notation::Text {
                text, span, atomic, ..
            } => {
                push_text_stops(text, *span, *atomic, skip_start, skip_end, out);
            }
            Notation::Fraction {
                numerator,
                denominator,
                span,
                ..
            } => {
                out.push(Cursor::edge(*span, EdgeSide::Before));
                collect_container(numerator, out);
                collect_container(denominator, out);
                if !skip_end {
                    out.push(Cursor::edge(*span, EdgeSide::After));
                }
            }
            Notation::Structured { slots, span, .. } => {
                out.push(Cursor::edge(*span, EdgeSide::Before));
                for slot in slots {
                    collect_container(slot, out);
                }
                if !skip_end {
                    out.push(Cursor::edge(*span, EdgeSide::After));
                }
            }
            Notation::Row(_) | Notation::Caret => {}
        }
    }
}

/// The stops contributed by one text leaf: an empty slot always exposes its single stop; an
/// atomic leaf exposes only its boundaries; ordinary text exposes every character boundary,
/// with owned junctions suppressed.
fn push_text_stops(
    text: &str,
    span: Span,
    atomic: bool,
    skip_start: bool,
    skip_end: bool,
    out: &mut Vec<Cursor>,
) {
    if text.is_empty() {
        // An empty slot is always an editable location; never suppress its only stop.
        out.push(Cursor::at(span.start));
        return;
    }
    if atomic {
        if !skip_start {
            out.push(Cursor::at(span.start));
        }
        if !skip_end {
            out.push(Cursor::at(span.end));
        }
        return;
    }
    let mut offset = span.start;
    let mut first = true;
    for ch in text.chars() {
        if !(first && skip_start) {
            out.push(Cursor::at(offset));
        }
        offset += ch.len_utf8();
        first = false;
    }
    if !skip_end {
        out.push(Cursor::at(offset));
    }
}

/// Flatten transparent rows into the effective leaves of one editing container. Fractions and
/// structured nodes are *not* descended into: their slots are separate containers.
fn flatten_leaves<'a>(node: &'a Notation, out: &mut Vec<&'a Notation>) {
    match node {
        Notation::Row(parts) => {
            for part in parts {
                flatten_leaves(part, out);
            }
        }
        Notation::Caret => {}
        _ => out.push(node),
    }
}

/// Tap mapping: place the caret at the first insertion position at or after the tapped symbol's
/// end, in traversal order. Tapping a function name enters its argument; tapping the last symbol
/// of a slot stays inside that slot; tapping a symbol before a structure lands on its before-edge.
#[must_use]
pub fn cursor_after_symbol(text: &str, span: Span) -> Cursor {
    let positions = insertion_positions(text);
    if positions.is_empty() {
        return Cursor::at(span.end.min(text.len()));
    }
    positions
        .iter()
        .find(|p| p.offset >= span.end)
        .cloned()
        .unwrap_or_else(|| positions.last().expect("non-empty").clone())
}

/// The explicit after-edge cursor of the fraction whose span ends at `offset`, if any.
#[must_use]
pub fn fraction_after(text: &str, offset: usize) -> Option<Cursor> {
    find_fraction_edge(&notation(text), offset, EdgeSide::After)
}

/// The explicit before-edge cursor of the fraction whose span starts at `offset`, if any.
#[must_use]
pub fn fraction_before(text: &str, offset: usize) -> Option<Cursor> {
    find_fraction_edge(&notation(text), offset, EdgeSide::Before)
}

fn find_fraction_edge(node: &Notation, offset: usize, side: EdgeSide) -> Option<Cursor> {
    match node {
        Notation::Fraction {
            numerator,
            denominator,
            span,
            ..
        } => {
            let boundary = match side {
                EdgeSide::Before => span.start,
                EdgeSide::After => span.end,
            };
            if boundary == offset {
                return Some(Cursor::edge(*span, side));
            }
            find_fraction_edge(numerator, offset, side)
                .or_else(|| find_fraction_edge(denominator, offset, side))
        }
        Notation::Row(parts) => parts
            .iter()
            .find_map(|child| find_fraction_edge(child, offset, side)),
        Notation::Structured { slots, .. } => slots
            .iter()
            .find_map(|slot| find_fraction_edge(slot, offset, side)),
        _ => None,
    }
}
