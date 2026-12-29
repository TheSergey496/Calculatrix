//! Embedding exactly one `Caret` leaf into the notation tree at a nested cursor position.
//!
//! The walk explodes text leaves into per-character tap targets and inserts the caret at the
//! first location matching the cursor: inside a slot, or on the explicit outside edge of a
//! structured node. `suppress_start` / `suppress_end` implement boundary ownership during
//! rendering: where a structure's edge owns a junction, the adjacent plain text must not also
//! offer a caret stop, so the rendered caret agrees with the canonical insertion sequence.
//!
//! A fraction checks its own outside edge *before* descending (the edge wraps the whole
//! fraction); a structured operator descends into its slots first, then checks its edge —
//! preserving the traversal order the insertion sequence is built from.

use crate::cursor::{Cursor, EdgeSide};
use crate::notation::tree::{notation_span, row, structure_span};
use crate::notation::{Notation, StructKind, TokenClass};
use calc_domain::Span;

/// Mutable state of the single-caret placement walk: the target cursor and whether the caret
/// has been placed yet. Threaded through every recursive step so at most one caret is inserted.
pub(super) struct Placement<'a> {
    caret: &'a Cursor,
    pub(super) placed: bool,
}

impl<'a> Placement<'a> {
    pub(super) fn new(caret: &'a Cursor) -> Self {
        Self {
            caret,
            placed: false,
        }
    }
}

/// Explode one node, placing the caret if its position falls within this subtree.
pub(super) fn explode(
    node: Notation,
    p: &mut Placement,
    suppress_start: bool,
    suppress_end: bool,
) -> Notation {
    match node {
        Notation::Text {
            text,
            class,
            span,
            atomic,
        } => explode_text(text, class, span, atomic, p, suppress_start, suppress_end),
        Notation::Row(children) => explode_row(children, p, suppress_start, suppress_end),
        Notation::Fraction {
            numerator,
            denominator,
            span,
            slash,
        } => explode_fraction(*numerator, *denominator, span, slash, p),
        Notation::Structured { kind, slots, span } => {
            explode_structured(kind, slots, span, p, suppress_end)
        }
        Notation::Caret => Notation::Caret,
    }
}

/// Insert the caret before `at` unless it is already placed, suppressed by boundary ownership,
/// or the cursor is an explicit structure edge (handled by the structure arms instead).
fn place_caret(parts: &mut Vec<Notation>, p: &mut Placement, suppress: bool, at: usize) {
    if !p.placed && !suppress && p.caret.edge.is_none() && p.caret.offset <= at {
        parts.push(Notation::Caret);
        p.placed = true;
    }
}

/// Wrap a node with the caret on its outside edge.
fn caret_outside(node: Notation, side: EdgeSide) -> Notation {
    match side {
        EdgeSide::Before => row(vec![Notation::Caret, node]),
        EdgeSide::After => row(vec![node, Notation::Caret]),
    }
}

/// Text leaves: an empty leaf is an insertion slot; an atomic leaf is one indivisible tap
/// target; ordinary text becomes one leaf per character with caret stops between them.
fn explode_text(
    text: String,
    class: TokenClass,
    span: Span,
    atomic: bool,
    p: &mut Placement,
    suppress_start: bool,
    suppress_end: bool,
) -> Notation {
    let mut parts = Vec::new();
    if text.is_empty() {
        place_caret(&mut parts, p, false, span.start);
        return row(parts);
    }
    if atomic {
        place_caret(&mut parts, p, suppress_start, span.start);
        parts.push(Notation::Text {
            text,
            class,
            span,
            atomic,
        });
        place_caret(&mut parts, p, suppress_end, span.end);
        return row(parts);
    }
    let mut offset = span.start;
    let mut first = true;
    for ch in text.chars() {
        let next = offset + ch.len_utf8();
        place_caret(&mut parts, p, first && suppress_start, offset);
        parts.push(Notation::Text {
            text: ch.to_string(),
            class,
            span: Span::new(offset, next),
            atomic: false,
        });
        offset = next;
        first = false;
    }
    place_caret(&mut parts, p, suppress_end, offset);
    row(parts)
}

/// Rows are transparent groupings: decide boundary ownership between neighbouring children
/// (descending through nested rows to the effective leaves), then explode each child with its
/// suppressed boundaries.
fn explode_row(
    children: Vec<Notation>,
    p: &mut Placement,
    suppress_start: bool,
    suppress_end: bool,
) -> Notation {
    let suppress_start_flags: Vec<bool> = children
        .iter()
        .enumerate()
        .map(|(index, _)| {
            starts_after_structure(&children, index) || (suppress_start && index == 0)
        })
        .collect();
    let suppress_end_flags: Vec<bool> = children
        .iter()
        .enumerate()
        .map(|(index, _)| {
            ends_at_next_structure(&children, index)
                || (suppress_end && index + 1 == children.len())
        })
        .collect();
    row(children
        .into_iter()
        .enumerate()
        .map(|(index, child)| {
            explode(
                child,
                p,
                suppress_start_flags[index],
                suppress_end_flags[index],
            )
        })
        .collect())
}

/// Fractions: an explicit edge on this fraction wraps the whole node; otherwise descend into
/// both components and, failing that, place an interior caret by offset region.
fn explode_fraction(
    numerator: Notation,
    denominator: Notation,
    span: Span,
    slash: usize,
    p: &mut Placement,
) -> Notation {
    if !p.placed
        && let Some(edge) = &p.caret.edge
        && edge.span == span
    {
        let side = edge.side;
        let fraction = Notation::Fraction {
            numerator: Box::new(explode(numerator, p, false, false)),
            denominator: Box::new(explode(denominator, p, false, false)),
            span,
            slash,
        };
        p.placed = true;
        return caret_outside(fraction, side);
    }
    let mut num = explode(numerator, p, false, false);
    let mut den = explode(denominator, p, false, false);
    place_fraction_caret(&mut num, &mut den, span, slash, p);
    Notation::Fraction {
        numerator: Box::new(num),
        denominator: Box::new(den),
        span,
        slash,
    }
}

/// Interior caret inside a fraction: split by the slash offset into numerator-side and
/// denominator-side regions.
fn place_fraction_caret(
    num: &mut Notation,
    den: &mut Notation,
    span: Span,
    slash: usize,
    p: &mut Placement,
) {
    if !p.placed
        && p.caret.edge.is_none()
        && p.caret.offset >= span.start
        && p.caret.offset <= span.end
    {
        let offset = p.caret.offset;
        let num_start = notation_span(num).map_or(slash, |s| s.start);
        let den_end = notation_span(den).map_or(span.end, |s| s.end);
        if offset <= num_start {
            *num = row(vec![
                Notation::Caret,
                std::mem::replace(num, Notation::Caret),
            ]);
        } else if offset <= slash {
            *num = row(vec![
                std::mem::replace(num, Notation::Caret),
                Notation::Caret,
            ]);
        } else if offset >= den_end {
            // A plain caret at the denominator end is the denominator's own interior
            // stop; it renders inside the denominator even when parent content follows.
            // The parent-level position after the fraction is the explicit after-edge,
            // a different cursor identity.
            *den = row(vec![
                std::mem::replace(den, Notation::Caret),
                Notation::Caret,
            ]);
        } else {
            *den = row(vec![
                Notation::Caret,
                std::mem::replace(den, Notation::Caret),
            ]);
        }
        p.placed = true;
    }
}

/// Structured operators: slots are exploded first (they are independent containers), then an
/// explicit edge on this node wraps it, then an interior caret is placed by slot regions.
fn explode_structured(
    kind: StructKind,
    slots: Vec<Notation>,
    span: Span,
    p: &mut Placement,
    suppress_end: bool,
) -> Notation {
    let mut new_slots: Vec<Notation> = slots
        .into_iter()
        .map(|slot| explode(slot, p, false, false))
        .collect();
    if !p.placed
        && let Some(edge) = &p.caret.edge
        && edge.span == span
    {
        let side = edge.side;
        p.placed = true;
        return caret_outside(
            Notation::Structured {
                kind,
                slots: new_slots,
                span,
            },
            side,
        );
    }
    if !p.placed
        && p.caret.edge.is_none()
        && p.caret.offset >= span.start
        && p.caret.offset <= span.end
    {
        let first_start = new_slots
            .first()
            .and_then(notation_span)
            .map_or(span.start, |s| s.start);
        let last_end = new_slots
            .last()
            .and_then(notation_span)
            .map_or(span.end, |s| s.end);
        if p.caret.offset == span.start && span.start < first_start {
            p.placed = true;
            return caret_outside(
                Notation::Structured {
                    kind,
                    slots: new_slots,
                    span,
                },
                EdgeSide::Before,
            );
        }
        if p.caret.offset == span.end && span.end > last_end {
            p.placed = true;
            return caret_outside(
                Notation::Structured {
                    kind,
                    slots: new_slots,
                    span,
                },
                EdgeSide::After,
            );
        }
        place_in_slots(&mut new_slots, span, p.caret.offset, suppress_end);
        p.placed = true;
    }
    Notation::Structured {
        kind,
        slots: new_slots,
        span,
    }
}

/// Place the caret before or after the first slot whose region contains the offset; if the
/// offset lies past every slot, it belongs at the end of the last slot (unless that boundary
/// is owned by a following structure).
fn place_in_slots(slots: &mut [Notation], span: Span, offset: usize, suppress_end: bool) {
    for slot in slots.iter_mut() {
        let s = notation_span(slot);
        let start = s.map_or(span.start, |s| s.start);
        let end = s.map_or(span.end, |s| s.end);
        if offset <= start {
            let taken = std::mem::replace(slot, Notation::Caret);
            *slot = row(vec![Notation::Caret, taken]);
            return;
        }
        if offset <= end {
            let taken = std::mem::replace(slot, Notation::Caret);
            *slot = row(vec![taken, Notation::Caret]);
            return;
        }
    }
    if !suppress_end && let Some(last) = slots.last_mut() {
        let taken = std::mem::replace(last, Notation::Caret);
        *last = row(vec![taken, Notation::Caret]);
    }
}

/// The first effective leaf of a node, descending through transparent rows.
fn first_leaf(node: &Notation) -> Option<&Notation> {
    match node {
        Notation::Row(parts) => parts.iter().find_map(first_leaf),
        Notation::Caret => None,
        _ => Some(node),
    }
}

/// The last effective leaf of a node, descending through transparent rows.
fn last_leaf(node: &Notation) -> Option<&Notation> {
    match node {
        Notation::Row(parts) => parts.iter().rev().find_map(last_leaf),
        Notation::Caret => None,
        _ => Some(node),
    }
}

/// Whether the effective leaf before `children[index]` is a structure ending exactly where this
/// child begins. There the structure's after-edge owns the boundary, so the child must not emit
/// a plain leading stop at the same offset. Rows are transparent: the effective leaf is found by
/// descending through them, which is what makes ownership independent of tree nesting depth.
fn starts_after_structure(children: &[Notation], index: usize) -> bool {
    if index == 0 {
        return false;
    }
    let Some(prev) = last_leaf(&children[index - 1]).and_then(structure_span) else {
        return false;
    };
    notation_span(&children[index]).is_some_and(|span| span.start == prev.end)
}

/// Whether the effective leaf after `children[index]` is a structure beginning exactly where
/// this child ends. There the structure's before-edge owns the boundary, so the child must not
/// emit a plain trailing stop (or, for a structure, an after-edge) at the same offset.
fn ends_at_next_structure(children: &[Notation], index: usize) -> bool {
    let Some(next) = children
        .get(index + 1)
        .and_then(first_leaf)
        .and_then(structure_span)
    else {
        return false;
    };
    notation_span(&children[index]).is_some_and(|span| span.end == next.start)
}
