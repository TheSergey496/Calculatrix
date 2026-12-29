//! The internal measured-box type and the substrate both measurers share: horizontal
//! composition combinators and the notation queries (effective leaves, edge classification,
//! slot points) used by natural measurement and wrapping alike.
//!
//! A [`Piece`] has local coordinates: origin at the box's top-left, baseline at `y = ascent`.
//! Combinators translate children and merge their draws, caret and hit regions.

use super::geometry::{Draw, HitAction, HitRegion, Rect};
use super::metrics::{LIMIT_MIN, LIMIT_SCALE, SCRIPT_MIN, SCRIPT_SCALE, TEXT_ASCENT, TEXT_DESCENT};
use calc_application::{Notation, Span, TokenClass, span_of};

/// A measured subtree with local coordinates: origin at the box's top-left, baseline at
/// `y = ascent`. Combinators translate children and merge their draws, caret and hit regions.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub(super) width: f64,
    pub(super) ascent: f64,
    pub(super) descent: f64,
    pub(super) draws: Vec<Draw>,
    pub(super) caret: Option<Rect>,
    pub(super) hit: HitRegion,
}

impl Piece {
    pub(super) fn height(&self) -> f64 {
        self.ascent + self.descent
    }

    /// A zero-width box with ordinary text metrics: meaningful geometry for empty rows.
    pub(super) fn blank(size: f64) -> Self {
        let ascent = TEXT_ASCENT * size;
        let descent = TEXT_DESCENT * size;
        Self {
            width: 0.0,
            ascent,
            descent,
            draws: Vec::new(),
            caret: None,
            hit: HitRegion {
                rect: Rect::at(0.0, 0.0, 0.0, ascent + descent),
                action: HitAction::Offset(0),
                children: Vec::new(),
            },
        }
    }

    pub(super) fn shifted(mut self, dx: f64, dy: f64) -> Self {
        self.draws = self.draws.into_iter().map(|d| d.shifted(dx, dy)).collect();
        self.caret = self.caret.map(|rect| rect.shifted(dx, dy));
        self.hit = self.hit.shifted(dx, dy);
        self
    }

    /// Uniformly scale a measured piece (used to fit an indivisible over-wide token, and as a
    /// degenerate-viewport safety net). Glyph `stretch` is a ratio and is preserved.
    pub(super) fn scaled(mut self, s: f64) -> Self {
        self.width *= s;
        self.ascent *= s;
        self.descent *= s;
        self.draws = self.draws.into_iter().map(|d| d.scaled(s)).collect();
        self.caret = self.caret.map(|r| r.scaled(s));
        self.hit = self.hit.scaled(s);
        self
    }
}

const EMPTY_ROW: Notation = Notation::Row(Vec::new());
const EMPTY_ROW_REF: &Notation = &EMPTY_ROW;

pub(super) fn slot_at(slots: &[Notation], index: usize) -> &Notation {
    slots.get(index).unwrap_or(EMPTY_ROW_REF)
}

pub(super) fn script_size(size: f64) -> f64 {
    (size * SCRIPT_SCALE).max(SCRIPT_MIN)
}

pub(super) fn limit_size(size: f64) -> f64 {
    (size * LIMIT_SCALE).max(LIMIT_MIN)
}

/// Whether a subtree has no visible symbols (an empty editable slot). Mirrors the renderer's
/// historical definition so empty slots keep their insertion geometry.
pub(super) fn is_empty(node: &Notation) -> bool {
    match node {
        Notation::Text { text, .. } => text.is_empty(),
        Notation::Row(parts) => parts.iter().all(is_empty),
        Notation::Caret => true,
        _ => false,
    }
}

pub(super) fn structure_span(node: &Notation) -> Option<Span> {
    match node {
        Notation::Fraction { span, .. } | Notation::Structured { span, .. } => Some(*span),
        _ => None,
    }
}

/// The single effective leaf of a (possibly caret-wrapped) row, if there is exactly one.
fn sole_leaf(node: &Notation) -> Option<&Notation> {
    match node {
        Notation::Caret => None,
        Notation::Row(parts) => {
            let mut leaf = None;
            for part in parts {
                if matches!(part, Notation::Caret) {
                    continue;
                }
                if leaf.is_some() {
                    return None;
                }
                leaf = sole_leaf(part);
            }
            leaf
        }
        other => Some(other),
    }
}

pub(super) fn sole_operator(node: &Notation) -> Option<(&str, Span)> {
    if let Notation::Text {
        text,
        class: TokenClass::Operator,
        span,
        ..
    } = sole_leaf(node)?
        && matches!(text.as_str(), "+" | "-" | "*" | "/" | ",")
    {
        return Some((text.as_str(), *span));
    }
    None
}

pub(super) fn sole_paren(node: &Notation) -> Option<(bool, Span)> {
    if let Notation::Text {
        text,
        class: TokenClass::Paren,
        span,
        ..
    } = sole_leaf(node)?
    {
        return match text.as_str() {
            "(" => Some((true, *span)),
            ")" => Some((false, *span)),
            _ => None,
        };
    }
    None
}

/// Edge classification for operator spacing. Carets are transparent, so spacing (and therefore
/// every measurement) is independent of the cursor position.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgeKind {
    Operand,
    Operator,
    OpenParen,
    Space,
}

fn edge_kind(node: &Notation, last: bool) -> Option<EdgeKind> {
    match node {
        Notation::Caret => None,
        Notation::Row(parts) => {
            if last {
                parts.iter().rev().find_map(|part| edge_kind(part, true))
            } else {
                parts.iter().find_map(|part| edge_kind(part, false))
            }
        }
        Notation::Text { text, class, .. } => Some(match class {
            TokenClass::Operator => EdgeKind::Operator,
            TokenClass::Whitespace => EdgeKind::Space,
            TokenClass::Paren if text == "(" => EdgeKind::OpenParen,
            _ => EdgeKind::Operand,
        }),
        _ => Some(EdgeKind::Operand),
    }
}

pub(super) fn prev_operand(parts: &[Notation], index: usize) -> bool {
    parts[..index].iter().rev().find_map(|p| edge_kind(p, true)) == Some(EdgeKind::Operand)
}

pub(super) fn next_operand(parts: &[Notation], index: usize) -> bool {
    parts[index + 1..].iter().find_map(|p| edge_kind(p, false)) == Some(EdgeKind::Operand)
}

/// Fallback tap action for a row's own background: after the trailing structure's edge, or
/// the plain end offset. Child regions tile the row, so this is rarely reached.
pub(super) fn row_fallback(parts: &[Notation]) -> HitAction {
    let end = parts
        .iter()
        .filter_map(span_of)
        .map(|s| s.end)
        .max()
        .unwrap_or(0);
    for part in parts.iter().rev() {
        if matches!(part, Notation::Caret) {
            continue;
        }
        if let Some(span) = sole_leaf(part).and_then(structure_span) {
            return HitAction::AfterSymbol(span);
        }
        break;
    }
    HitAction::Offset(end)
}

/// Fallback hole offsets for comma-separated slots in source order. When a slot's empty text
/// was dropped by the editing layer, its hole sits at the running cursor (just after the
/// previous slot's end plus the separating comma).
pub(super) fn ordered_slot_points(slots: &[Notation], span: Span, open_len: usize) -> Vec<Span> {
    let mut points = Vec::with_capacity(slots.len());
    let mut cursor = span.start + open_len;
    for slot in slots {
        let region = span_of(slot);
        let start = region.map_or(cursor, |s| s.start);
        let end = region.map_or(start, |s| s.end);
        points.push(Span::new(start, end));
        cursor = end + 1;
    }
    points
}

/// Add horizontal spacing around an already-measured piece without disturbing its interior
/// (in particular its caret). Used for binary-operator spacing so the caret wrapped around an
/// operator by the editing layer is preserved exactly.
pub(super) fn pad_piece(piece: Piece, left: f64, right: f64) -> Piece {
    if left == 0.0 && right == 0.0 {
        return piece;
    }
    let width = piece.width + left + right;
    let height = piece.height();
    let action = piece.hit.action;
    let piece = piece.shifted(left, 0.0);
    Piece {
        width,
        ascent: piece.ascent,
        descent: piece.descent,
        draws: piece.draws,
        caret: piece.caret,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, height),
            action,
            children: vec![piece.hit],
        },
    }
}

/// Horizontal baseline-aligned composition. Ascent/descent are the maxima over children
/// (with ordinary text metrics as the floor, so empty rows keep meaningful geometry). Each
/// child's hit region is expanded to the full row height so taps anywhere in its column land
/// on it; the child's own deeper regions keep priority.
pub(super) fn hstack(pieces: Vec<Piece>, size: f64, action: HitAction) -> Piece {
    let ascent = pieces
        .iter()
        .fold(TEXT_ASCENT * size, |acc, p| acc.max(p.ascent));
    let descent = pieces
        .iter()
        .fold(TEXT_DESCENT * size, |acc, p| acc.max(p.descent));
    let height = ascent + descent;
    let mut width = 0.0;
    let mut draws = Vec::new();
    let mut caret = None;
    let mut children = Vec::new();
    for piece in pieces {
        let x = width;
        let y = ascent - piece.ascent;
        let w = piece.width;
        let piece = piece.shifted(x, y);
        let child_action = piece.hit.action;
        draws.extend(piece.draws);
        if caret.is_none() {
            caret = piece.caret;
        }
        children.push(HitRegion {
            rect: Rect::at(x, 0.0, w, height),
            action: child_action,
            children: vec![piece.hit],
        });
        width += w;
    }
    Piece {
        width,
        ascent,
        descent,
        draws,
        caret,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, height),
            action,
            children,
        },
    }
}
