//! Natural (unbounded) measurement of the notation tree.
//!
//! [`node_piece`] dispatches each node kind to its measurer; rows, slots and the structure
//! builders recurse back through it. This mutual recursion is inherent to typesetting (a row
//! contains structures whose slots contain rows), so the whole natural engine lives in one
//! module: separating dispatch from row/slot measurement or from the structure builders would
//! create module cycles. Every function is small and single-purpose.
//!
//! The wrapping engine ([`super::wrap`) builds on these measurers — it tries the natural
//! measurement first and only wraps when it overflows — so the dependency is one-way.

use super::geometry::{Draw, Glyph, HitAction, HitRegion, Rect};
use super::metrics::{
    ADVANCE, AXIS, BAR_INSET, BAR_THICKNESS, BIGOP_BODY_GAP, BIGOP_GAP, BIGOP_SCALE, CALL_GAP,
    CAP_HEIGHT, CARET_WIDTH, DELIM_PAD, EQ_SPACING, FRAC_GAP, FRAC_PAD_X, FRAC_SIDE, OP_SPACING,
    SLOT_MIN_SCALE, SLOT_MIN_WIDTH, SUP_KERN, SUP_SHIFT_MIN, TEXT_ASCENT, TEXT_DESCENT,
};
use super::piece::{
    Piece, hstack, is_empty, limit_size, next_operand, ordered_slot_points, pad_piece,
    prev_operand, row_fallback, script_size, slot_at, sole_operator, sole_paren,
};
use calc_application::{Function, Notation, Span, StructKind, TokenClass, span_of};

/// One glyph run with optional asymmetric side padding (operator spacing, name gap).
fn glyph_piece(
    text: &str,
    class: Option<TokenClass>,
    size: f64,
    action: HitAction,
    span: Option<Span>,
    pad_left: f64,
    pad_right: f64,
) -> Piece {
    let advance = text.chars().count() as f64 * ADVANCE * size;
    let width = advance + pad_left + pad_right;
    let ascent = TEXT_ASCENT * size;
    let descent = TEXT_DESCENT * size;
    let draws = if class == Some(TokenClass::Whitespace) {
        Vec::new()
    } else {
        vec![Draw::Glyph(Glyph {
            text: text.to_string(),
            class,
            x_center: pad_left + advance / 2.0,
            baseline: ascent,
            size,
            stretch: 1.0,
            span,
        })]
    };
    Piece {
        width,
        ascent,
        descent,
        draws,
        caret: None,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, ascent + descent),
            action,
            children: Vec::new(),
        },
    }
}

/// The fixed minimum box for an empty editable slot: visible, tappable, caret-sized. It never
/// shrinks below `SLOT_MIN_SCALE` of the root font, so script-scale slots stay usable.
fn empty_slot_piece(size: f64, action: HitAction) -> Piece {
    let size = size.max(SLOT_MIN_SCALE);
    let width = SLOT_MIN_WIDTH * size;
    let ascent = TEXT_ASCENT * size;
    let descent = TEXT_DESCENT * size;
    Piece {
        width,
        ascent,
        descent,
        draws: vec![Draw::SlotOutline(Rect::at(
            0.0,
            0.0,
            width,
            ascent + descent,
        ))],
        caret: None,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, ascent + descent),
            action,
            children: Vec::new(),
        },
    }
}

fn text_piece(
    text: &str,
    class: TokenClass,
    span: Span,
    size: f64,
    pad_left: f64,
    pad_right: f64,
) -> Piece {
    if text.is_empty() {
        return empty_slot_piece(size, HitAction::Offset(span.start));
    }
    let action = if class == TokenClass::Whitespace {
        HitAction::Offset(span.end)
    } else {
        HitAction::AfterSymbol(span)
    };
    glyph_piece(
        text,
        Some(class),
        size,
        action,
        Some(span),
        pad_left,
        pad_right,
    )
}

/// A delimiter sized to its content's real ascent/descent. Ordinary-height content keeps the
/// natural glyph (stretch 1); only taller content is padded and stretched vertically. The
/// engine pre-shifts the reported baseline so the stretched ink exactly fills the box.
fn delimiter_piece(
    text: &str,
    inner_ascent: f64,
    inner_descent: f64,
    size: f64,
    action: HitAction,
    span: Option<Span>,
) -> Piece {
    let natural_ascent = TEXT_ASCENT * size;
    let natural_descent = TEXT_DESCENT * size;
    let ascent = if inner_ascent > natural_ascent {
        inner_ascent + DELIM_PAD * size
    } else {
        natural_ascent
    };
    let descent = if inner_descent > natural_descent {
        inner_descent + DELIM_PAD * size
    } else {
        natural_descent
    };
    let height = ascent + descent;
    let stretch = height / size;
    let width = ADVANCE * size;
    Piece {
        width,
        ascent,
        descent,
        draws: vec![Draw::Glyph(Glyph {
            text: text.to_string(),
            class: Some(TokenClass::Paren),
            x_center: width / 2.0,
            baseline: TEXT_ASCENT * stretch * size,
            size,
            stretch,
            span,
        })],
        caret: None,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, height),
            action,
            children: Vec::new(),
        },
    }
}

/// Re-attach a caret to a stretched delimiter, keeping the side of the glyph it sat on and
/// spanning the delimiter's new height.
fn stretch_caret(old: Option<Rect>, width: f64, height: f64, size: f64) -> Option<Rect> {
    let old = old?;
    let caret_width = CARET_WIDTH * size;
    let x = if old.x + old.width / 2.0 < width / 2.0 {
        0.0
    } else {
        width
    };
    Some(Rect::at(x - caret_width / 2.0, 0.0, caret_width, height))
}

/// Grow matched user-typed paren pairs around tall content (e.g. `(1/2+3)` as a power base).
/// Widths never change, so pen positions and the caret stay put; any caret wrapped around a
/// paren is carried through the replacement.
fn stretch_parens(pieces: &mut [Piece], parens: &[Option<(bool, Span)>], size: f64) {
    let mut stack: Vec<usize> = Vec::new();
    for index in 0..pieces.len() {
        match parens[index] {
            Some((true, _)) => stack.push(index),
            Some((false, close_span)) => {
                let Some(open) = stack.pop() else { continue };
                let inner_ascent = pieces[open + 1..index]
                    .iter()
                    .fold(0.0, |acc: f64, p| acc.max(p.ascent));
                let inner_descent = pieces[open + 1..index]
                    .iter()
                    .fold(0.0, |acc: f64, p| acc.max(p.descent));
                if inner_ascent <= TEXT_ASCENT * size && inner_descent <= TEXT_DESCENT * size {
                    continue;
                }
                let Some((_, open_span)) = parens[open] else {
                    continue;
                };
                let open_caret = pieces[open].caret;
                let close_caret = pieces[index].caret;
                let mut new_open = delimiter_piece(
                    "(",
                    inner_ascent,
                    inner_descent,
                    size,
                    HitAction::AfterSymbol(open_span),
                    Some(open_span),
                );
                let mut new_close = delimiter_piece(
                    ")",
                    inner_ascent,
                    inner_descent,
                    size,
                    HitAction::AfterSymbol(close_span),
                    Some(close_span),
                );
                new_open.caret = stretch_caret(open_caret, new_open.width, new_open.height(), size);
                new_close.caret =
                    stretch_caret(close_caret, new_close.width, new_close.height(), size);
                pieces[open] = new_open;
                pieces[index] = new_close;
            }
            None => {}
        }
    }
}

/// Stretch one delimiter to the ascent/descent of `pieces[lo..hi]`, preserving its caret side.
fn stretch_delim(
    pieces: &mut [Piece],
    parens: &[Option<(bool, Span)>],
    idx: usize,
    lo: usize,
    hi: usize,
    size: f64,
) {
    let Some((is_open, span)) = parens[idx] else {
        return;
    };
    let inner_ascent = pieces[lo..hi]
        .iter()
        .fold(0.0, |acc: f64, p| acc.max(p.ascent));
    let inner_descent = pieces[lo..hi]
        .iter()
        .fold(0.0, |acc: f64, p| acc.max(p.descent));
    if inner_ascent <= TEXT_ASCENT * size && inner_descent <= TEXT_DESCENT * size {
        return;
    }
    let text = if is_open { "(" } else { ")" };
    let caret = pieces[idx].caret;
    let mut new = delimiter_piece(
        text,
        inner_ascent,
        inner_descent,
        size,
        HitAction::AfterSymbol(span),
        Some(span),
    );
    new.caret = stretch_caret(caret, new.width, new.height(), size);
    pieces[idx] = new;
}

/// Paren stretching for a wrapped row. A single line uses the exact historical behaviour. In a
/// multi-line row, a pair that spans lines stretches each delimiter to the tall content on its
/// own line (an unmatched open stretches over the rest of its line; an unmatched close over the
/// preceding part of its line), so continuation lines keep sensible delimiter heights.
pub(super) fn stretch_parens_segment(
    pieces: &mut [Piece],
    parens: &[Option<(bool, Span)>],
    size: f64,
    multiline: bool,
) {
    if !multiline {
        stretch_parens(pieces, parens, size);
        return;
    }
    let mut stack: Vec<usize> = Vec::new();
    for index in 0..pieces.len() {
        match parens[index] {
            Some((true, _)) => stack.push(index),
            Some((false, _)) => {
                let open = stack.pop();
                let lo = open.map_or(0, |o| o + 1);
                stretch_delim(pieces, parens, index, lo, index, size);
                if let Some(o) = open {
                    stretch_delim(pieces, parens, o, o + 1, index, size);
                }
            }
            None => {}
        }
    }
    for open in stack {
        let end = pieces.len();
        stretch_delim(pieces, parens, open, open + 1, end, size);
    }
}

/// Measure a row's parts exactly as the natural renderer does: one piece per non-caret part,
/// binary-operator spacing from the original neighbours, paren flags, and the index of the
/// first direct caret (count of non-caret pieces before it). Shared by `row_piece` and
/// `wrap_row` so per-part geometry is identical whether or not the row wraps.
pub(super) fn measure_row_parts(
    parts: &[Notation],
    size: f64,
) -> (Vec<Piece>, Vec<Option<(bool, Span)>>, Option<usize>) {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut parens: Vec<Option<(bool, Span)>> = Vec::new();
    let mut caret_index = None;
    for (index, part) in parts.iter().enumerate() {
        if matches!(part, Notation::Caret) {
            if caret_index.is_none() {
                caret_index = Some(pieces.len());
            }
            continue;
        }
        let paren = sole_paren(part);
        let piece = node_piece(part, size);
        let piece = if sole_operator(part).is_some() {
            let left = if prev_operand(parts, index) {
                OP_SPACING * size
            } else {
                0.0
            };
            let right = if next_operand(parts, index) {
                OP_SPACING * size
            } else {
                0.0
            };
            pad_piece(piece, left, right)
        } else {
            piece
        };
        pieces.push(piece);
        parens.push(paren);
    }
    (pieces, parens, caret_index)
}

/// A horizontal row: one shared baseline, operator spacing between operands, stretched
/// paren pairs, and a caret recorded at the insertion pen position with the row's own height.
fn row_piece(parts: &[Notation], size: f64) -> Piece {
    let (mut pieces, parens, caret_index) = measure_row_parts(parts, size);
    let pen: Option<f64> = caret_index.map(|c| pieces.iter().take(c).map(|p| p.width).sum());
    stretch_parens(&mut pieces, &parens, size);
    let mut piece = hstack(pieces, size, row_fallback(parts));
    if let Some(x) = pen {
        let width = CARET_WIDTH * size;
        piece.caret = Some(Rect::at(x - width / 2.0, 0.0, width, piece.height()));
    }
    piece
}

/// An editable slot: a filled slot keeps its content's geometry and taps on its background go
/// to its end; an empty slot gets the fixed minimum box and taps go to its insertion offset.
/// `fallback` is a point span at the slot's hole for when the editing layer dropped the empty
/// text (so it carries no span of its own). Shared by the natural and bounded slot measurers.
pub(super) fn slot_piece_from(inner: Piece, slot: &Notation, size: f64, fallback: Span) -> Piece {
    let region = span_of(slot);
    let start = region.map_or(fallback.start, |s| s.start);
    let end = region.map_or(fallback.end, |s| s.end);
    if is_empty(slot) {
        let mut piece = if inner
            .draws
            .iter()
            .any(|d| matches!(d, Draw::SlotOutline(_)))
        {
            inner
        } else {
            let mut base = empty_slot_piece(size, HitAction::Offset(start));
            let dx = (base.width - inner.width) / 2.0;
            let dy = base.ascent - inner.ascent;
            let inner = inner.shifted(dx, dy);
            base.draws.extend(inner.draws);
            if inner.caret.is_some() {
                let caret_width = CARET_WIDTH * size.max(SLOT_MIN_SCALE);
                base.caret = Some(Rect::at(
                    (base.width - caret_width) / 2.0,
                    0.0,
                    caret_width,
                    base.height(),
                ));
            }
            base
        };
        piece.hit = HitRegion {
            rect: Rect::at(0.0, 0.0, piece.width, piece.height()),
            action: HitAction::Offset(start),
            children: Vec::new(),
        };
        piece
    } else {
        let rect = Rect::at(0.0, 0.0, inner.width, inner.height());
        Piece {
            width: inner.width,
            ascent: inner.ascent,
            descent: inner.descent,
            draws: inner.draws,
            caret: inner.caret,
            hit: HitRegion {
                rect,
                action: HitAction::Offset(end),
                children: vec![inner.hit],
            },
        }
    }
}

pub(super) fn slot_piece(slot: &Notation, size: f64, fallback: Span) -> Piece {
    slot_piece_from(node_piece(slot, size), slot, size, fallback)
}

/// Fraction geometry from already-measured parts: the bar centres on the math axis, the
/// parts centre horizontally, and the whole box reports its true ascent/descent.
pub(super) fn fraction_from_pieces(num: Piece, den: Piece, size: f64, action: HitAction) -> Piece {
    let pad = FRAC_PAD_X * size;
    let side = FRAC_SIDE * size;
    let content = num.width.max(den.width);
    let width = content + 2.0 * pad + 2.0 * side;
    let thickness = BAR_THICKNESS * size;
    let gap = FRAC_GAP * size;
    let axis = AXIS * size;
    let ascent = axis + thickness / 2.0 + gap + num.height();
    let descent = (den.height() + gap + thickness / 2.0 - axis).max(0.0);
    let bar = Rect::at(
        side + BAR_INSET * size,
        ascent - axis - thickness / 2.0,
        width - 2.0 * side - 2.0 * BAR_INSET * size,
        thickness,
    );
    let num_x = side + pad + (content - num.width) / 2.0;
    let den_x = side + pad + (content - den.width) / 2.0;
    let den_y = ascent - axis + thickness / 2.0 + gap;
    let num = num.shifted(num_x, 0.0);
    let den = den.shifted(den_x, den_y);
    let mut draws = vec![Draw::Bar(bar)];
    let mut caret = None;
    draws.extend(num.draws);
    if caret.is_none() {
        caret = num.caret;
    }
    draws.extend(den.draws);
    if caret.is_none() {
        caret = den.caret;
    }
    Piece {
        width,
        ascent,
        descent,
        draws,
        caret,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, ascent + descent),
            action,
            children: vec![num.hit, den.hit],
        },
    }
}

/// Attach a script above a base so the exponent sits fully above it: the exponent's bottom
/// (its descent line) meets the base's top (its ascent line). Works recursively for any base
/// height, including fractions and parenthesised sums.
pub(super) fn attach_script(
    base: Piece,
    sup: Piece,
    size: f64,
    sup_size: f64,
    action: HitAction,
) -> Piece {
    let _ = sup_size;
    let shift = (base.ascent + sup.descent).max(SUP_SHIFT_MIN * size);
    let kern = SUP_KERN * size;
    let ascent = base.ascent.max(shift + sup.ascent);
    let descent = base.descent.max(sup.descent - shift).max(0.0);
    let width = base.width + kern + sup.width;
    let base_x = 0.0;
    let base_y = ascent - base.ascent;
    let sup_x = base.width + kern;
    let sup_y = ascent - shift - sup.ascent;
    let sup_w = sup.width;
    let base = base.shifted(base_x, base_y);
    let sup = sup.shifted(sup_x, sup_y);
    let mut draws = Vec::new();
    let mut caret = None;
    draws.extend(base.draws);
    if caret.is_none() {
        caret = base.caret;
    }
    draws.extend(sup.draws);
    if caret.is_none() {
        caret = sup.caret;
    }
    let height = ascent + descent;
    Piece {
        width,
        ascent,
        descent,
        draws,
        caret,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, height),
            action,
            children: vec![
                HitRegion {
                    rect: Rect::at(base_x, 0.0, base.width, height),
                    action: base.hit.action,
                    children: vec![base.hit],
                },
                HitRegion {
                    rect: Rect::at(sup_x, 0.0, sup_w, height),
                    action: sup.hit.action,
                    children: vec![sup.hit],
                },
            ],
        },
    }
}

pub(super) fn power_piece(slots: &[Notation], span: Span, size: f64) -> Piece {
    let base = slot_piece(slot_at(slots, 0), size, Span::new(span.start, span.start));
    let sup_size = script_size(size);
    let exponent = slot_piece(slot_at(slots, 1), sup_size, Span::new(span.end, span.end));
    attach_script(base, exponent, size, sup_size, HitAction::AfterSymbol(span))
}

/// A named call: name + delimiters around an already-measured argument. Shared by the natural
/// and bounded call measurers so the name never separates from its argument.
pub(super) fn compose_call(function: Function, arg: Piece, span: Span, size: f64) -> Piece {
    let name_span = Span::new(span.start, span.start + function.name().len());
    let name = glyph_piece(
        function.glyph(),
        Some(TokenClass::Function),
        size,
        HitAction::AfterSymbol(name_span),
        Some(name_span),
        0.0,
        CALL_GAP * size,
    );
    let open = delimiter_piece(
        "(",
        arg.ascent,
        arg.descent,
        size,
        HitAction::AfterSymbol(span),
        None,
    );
    let close = delimiter_piece(
        ")",
        arg.ascent,
        arg.descent,
        size,
        HitAction::AfterSymbol(span),
        None,
    );
    hstack(
        vec![name, open, arg, close],
        size,
        HitAction::AfterSymbol(span),
    )
}

pub(super) fn call_piece(function: Function, slots: &[Notation], span: Span, size: f64) -> Piece {
    let hole = span.start + function.name().len() + 1;
    let arg = slot_piece(slot_at(slots, 0), size, Span::new(hole, hole));
    compose_call(function, arg, span, size)
}

/// The Σ/∏ symbol with its ink centred on the math axis, independent of its limits.
fn bigop_symbol_piece(symbol: &str, size: f64, action: HitAction) -> Piece {
    let sym_size = BIGOP_SCALE * size;
    let ascent = AXIS * size + CAP_HEIGHT * sym_size / 2.0;
    let descent = (CAP_HEIGHT * sym_size / 2.0 - AXIS * size).max(0.0);
    let width = ADVANCE * sym_size;
    Piece {
        width,
        ascent,
        descent,
        draws: vec![Draw::Glyph(Glyph {
            text: symbol.to_string(),
            class: None,
            x_center: width / 2.0,
            baseline: CAP_HEIGHT * sym_size,
            size: sym_size,
            stretch: 1.0,
            span: None,
        })],
        caret: None,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, ascent + descent),
            action,
            children: Vec::new(),
        },
    }
}

/// The scripts column (symbol + lower row) and its width, from already-measured index/lower
/// slots and the upper slot's width. The upper piece itself is assembled separately so it is
/// never moved twice.
pub(super) fn bigop_column(
    sum: bool,
    index: Piece,
    lower: Piece,
    upper_width: f64,
    size: f64,
    action: HitAction,
) -> (Piece, Piece, f64) {
    let limit = limit_size(size);
    let equals = glyph_piece(
        "=",
        Some(TokenClass::Operator),
        limit,
        action,
        None,
        EQ_SPACING * limit,
        EQ_SPACING * limit,
    );
    let lower_row = hstack(vec![index, equals, lower], limit, action);
    let symbol = bigop_symbol_piece(if sum { "\u{2211}" } else { "\u{220f}" }, size, action);
    let column_width = upper_width.max(symbol.width).max(lower_row.width);
    (symbol, lower_row, column_width)
}

/// Assemble a big operator from its column parts and an already-measured body. Each part owns
/// its own vertical band so taps route correctly between limits, symbol and body.
pub(super) fn assemble_bigop(
    symbol: Piece,
    lower_row: Piece,
    upper: Piece,
    body: Piece,
    column_width: f64,
    size: f64,
    action: HitAction,
) -> Piece {
    let gap = BIGOP_GAP * size;
    let column_ascent = symbol.ascent + gap + upper.height();
    let column_descent = symbol.descent + gap + lower_row.height();
    let body_gap = BIGOP_BODY_GAP * size;
    let ascent = column_ascent.max(body.ascent);
    let descent = column_descent.max(body.descent);
    let width = column_width + body_gap + body.width;

    let upper_x = (column_width - upper.width) / 2.0;
    let upper_y = ascent - column_ascent;
    let symbol_x = (column_width - symbol.width) / 2.0;
    let symbol_y = ascent - symbol.ascent;
    let lower_x = (column_width - lower_row.width) / 2.0;
    let lower_y = ascent + symbol.descent + gap;
    let body_x = column_width + body_gap;
    let body_y = ascent - body.ascent;

    let upper_w = upper.width;
    let symbol_w = symbol.width;
    let lower_w = lower_row.width;
    let body_w = body.width;

    let upper = upper.shifted(upper_x, upper_y);
    let symbol = symbol.shifted(symbol_x, symbol_y);
    let lower_row = lower_row.shifted(lower_x, lower_y);
    let body = body.shifted(body_x, body_y);

    let mut draws = Vec::new();
    let mut caret = None;
    let mut children = Vec::new();
    for (part, x, y, w) in [
        (upper, upper_x, upper_y, upper_w),
        (symbol, symbol_x, symbol_y, symbol_w),
        (lower_row, lower_x, lower_y, lower_w),
        (body, body_x, body_y, body_w),
    ] {
        let part_action = part.hit.action;
        let part_h = part.height();
        draws.extend(part.draws);
        if caret.is_none() {
            caret = part.caret;
        }
        children.push(HitRegion {
            rect: Rect::at(x, y, w, part_h),
            action: part_action,
            children: vec![part.hit],
        });
    }
    Piece {
        width,
        ascent,
        descent,
        draws,
        caret,
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, ascent + descent),
            action,
            children,
        },
    }
}

fn bigop_piece(sum: bool, slots: &[Notation], span: Span, size: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    let limit = limit_size(size);
    let points = ordered_slot_points(slots, span, if sum { 4 } else { 5 });
    let point = |i: usize| points.get(i).copied().unwrap_or(span);
    let index = slot_piece(slot_at(slots, 0), limit, point(0));
    let lower = slot_piece(slot_at(slots, 1), limit, point(1));
    let upper = slot_piece(slot_at(slots, 2), limit, point(2));
    let body = slot_piece(slot_at(slots, 3), size, point(3));
    let (symbol, lower_row, column_width) =
        bigop_column(sum, index, lower, upper.width, size, action);
    assemble_bigop(symbol, lower_row, upper, body, column_width, size, action)
}

/// The d-order fraction of a derivative (numerator and denominator), from the slots.
pub(super) fn derivative_fraction(
    partial: bool,
    slots: &[Notation],
    span: Span,
    size: f64,
    action: HitAction,
) -> Piece {
    let d = if partial { "\u{2202}" } else { "d" };
    let sup_size = script_size(size);
    let has_order = slots.len() >= 3;
    let variable = slot_piece(slot_at(slots, 0), size, span);
    let order = if has_order {
        Some(slot_piece(slot_at(slots, 1), sup_size, span))
    } else {
        None
    };
    let num_base = glyph_piece(d, Some(TokenClass::Function), size, action, None, 0.0, 0.0);
    let num = match order.clone() {
        Some(order) => attach_script(num_base, order, size, sup_size, action),
        None => num_base,
    };
    let den_base = hstack(
        vec![
            glyph_piece(d, Some(TokenClass::Function), size, action, None, 0.0, 0.0),
            variable,
        ],
        size,
        action,
    );
    let den_order = order.map(|mut piece| {
        piece.caret = None;
        piece
    });
    let den = match den_order {
        Some(order) => attach_script(den_base, order, size, sup_size, action),
        None => den_base,
    };
    fraction_from_pieces(num, den, size, action)
}

/// A derivative: its d-fraction followed by delimiters around an already-measured operand.
pub(super) fn compose_derivative(
    fraction: Piece,
    operand: Piece,
    size: f64,
    action: HitAction,
) -> Piece {
    let open = delimiter_piece("(", operand.ascent, operand.descent, size, action, None);
    let close = delimiter_piece(")", operand.ascent, operand.descent, size, action, None);
    hstack(vec![fraction, open, operand, close], size, action)
}

pub(super) fn derivative_piece(partial: bool, slots: &[Notation], span: Span, size: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    let fraction = derivative_fraction(partial, slots, span, size, action);
    let has_order = slots.len() >= 3;
    let operand = slot_piece(slot_at(slots, if has_order { 2 } else { 1 }), size, span);
    compose_derivative(fraction, operand, size, action)
}

/// A differential `d` followed by an already-measured variable slot.
pub(super) fn compose_differential(variable: Piece, size: f64, action: HitAction) -> Piece {
    hstack(
        vec![
            glyph_piece(
                "d",
                Some(TokenClass::Function),
                size,
                action,
                None,
                0.0,
                0.0,
            ),
            variable,
        ],
        size,
        action,
    )
}

pub(super) fn differential_piece(slots: &[Notation], span: Span, size: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    compose_differential(slot_piece(slot_at(slots, 0), size, span), size, action)
}

pub(super) fn node_piece(node: &Notation, size: f64) -> Piece {
    match node {
        Notation::Text {
            text, class, span, ..
        } => text_piece(text, *class, *span, size, 0.0, 0.0),
        Notation::Row(parts) => row_piece(parts, size),
        Notation::Fraction {
            numerator,
            denominator,
            span,
            slash,
        } => {
            let num = slot_piece(numerator, size, Span::new(*slash, *slash));
            let den = slot_piece(denominator, size, Span::new(slash + 1, slash + 1));
            fraction_from_pieces(num, den, size, HitAction::AfterSymbol(*span))
        }
        Notation::Structured { kind, slots, span } => match *kind {
            StructKind::Call(function) => call_piece(function, slots, *span, size),
            StructKind::Power => power_piece(slots, *span, size),
            StructKind::Sum => bigop_piece(true, slots, *span, size),
            StructKind::Prod => bigop_piece(false, slots, *span, size),
            StructKind::Derivative { partial } => derivative_piece(partial, slots, *span, size),
            StructKind::Differential => differential_piece(slots, *span, size),
        },
        Notation::Caret => {
            let mut piece = Piece::blank(size);
            let width = CARET_WIDTH * size;
            piece.caret = Some(Rect::at(-width / 2.0, 0.0, width, piece.height()));
            piece
        }
    }
}
