//! Framework-independent mathematical layout engine for the notation tree.
//!
//! Every node is measured as a box: a width, an ascent (extent above its own baseline) and a
//! descent (extent below it). Parents place children by baseline, following classical math
//! typesetting rules:
//!
//! - ordinary rows share one baseline;
//! - fractions centre their bar on the math axis and stack numerator/denominator around it;
//! - exponents sit fully above the base (the exponent's bottom meets the base's top);
//! - summation/product symbols centre on the axis with limits stacked above/below;
//! - function names sit on the argument's baseline and delimiters grow to fit their content.
//!
//! The engine emits one display list (`Draw`), one caret rectangle and one hit-region tree in
//! the *same* coordinate system, so rendering, caret placement and touch hit-testing consume a
//! single geometry and cannot disagree.
//!
//! Units: `1.0` equals `1em` of the surrounding math font. The renderer scales the whole layout
//! through CSS `font-size`, so every metric is font-relative and works at every supported UI
//! scale. Text advances use the monospace math font's uniform advance; each glyph is centred in
//! its advance box, so small per-font differences never accumulate.
//!
//! The caret is layout-neutral: `Notation::Caret` contributes no width, ascent or descent, and
//! empty slots have a fixed minimum size. Moving the cursor therefore cannot move any glyph,
//! bar or box — it only changes where the caret rectangle is recorded.
//!
//! This module contains no Dioxus imports: it is pure geometry, unit-tested without a DOM
//! (`math_layout_tests.rs`).

use calc_application::{Function, Notation, Span, StructKind, TokenClass, span_of};

// ---------------------------------------------------------------------------
// Font-relative metrics (em). One place to tune typography; no per-node CSS offsets.
// ---------------------------------------------------------------------------

/// Uniform advance of the monospace math font (`--font-math`).
pub const ADVANCE: f64 = 0.6;
/// Ink ascent of ordinary glyphs above the baseline.
pub const TEXT_ASCENT: f64 = 0.75;
/// Ink descent of ordinary glyphs below the baseline.
pub const TEXT_DESCENT: f64 = 0.25;
/// Cap height; used to centre big-operator symbols on the math axis.
pub const CAP_HEIGHT: f64 = 0.7;
/// Height of the math axis (fraction-bar centre) above the baseline.
pub const AXIS: f64 = 0.28;
/// Fraction bar thickness.
pub const BAR_THICKNESS: f64 = 0.055;
/// Vertical gap between the bar and numerator/denominator.
pub const FRAC_GAP: f64 = 0.18;
/// Horizontal padding inside the fraction around the wider part.
pub const FRAC_PAD_X: f64 = 0.3;
/// Extra space on each side of a fraction within a row.
pub const FRAC_SIDE: f64 = 0.15;
/// Horizontal inset of the bar ends relative to the fraction content box.
pub const BAR_INSET: f64 = 0.1;
/// Script (exponent/limit) size multiplier per nesting level.
pub const SCRIPT_SCALE: f64 = 0.72;
/// Legibility floor for nested scripts, relative to the root font size.
pub const SCRIPT_MIN: f64 = 0.5;
/// Big-operator limit size multiplier.
pub const LIMIT_SCALE: f64 = 0.65;
/// Legibility floor for nested limits.
pub const LIMIT_MIN: f64 = 0.45;
/// Minimum exponent baseline raise above the base baseline (safety floor).
pub const SUP_SHIFT_MIN: f64 = 0.45;
/// Kern between base and exponent.
pub const SUP_KERN: f64 = 0.06;
/// Big-operator symbol size multiplier.
pub const BIGOP_SCALE: f64 = 1.4;
/// Vertical gap between the big-operator symbol and its limits.
pub const BIGOP_GAP: f64 = 0.14;
/// Horizontal gap between the scripts column and the body.
pub const BIGOP_BODY_GAP: f64 = 0.2;
/// Thin space between a function name and its opening delimiter.
pub const CALL_GAP: f64 = 0.1;
/// Vertical padding added around tall delimiter content.
pub const DELIM_PAD: f64 = 0.06;
/// Space on each side of a binary operator between operands.
pub const OP_SPACING: f64 = 0.12;
/// Space on each side of the `=` in a big-operator lower bound.
pub const EQ_SPACING: f64 = 0.08;
/// Minimum width of an empty editable slot, at its own scale.
pub const SLOT_MIN_WIDTH: f64 = 0.72;
/// Empty slots never shrink below this fraction of the root font size, so they stay tappable
/// even inside scripts.
pub const SLOT_MIN_SCALE: f64 = 0.85;
/// Caret bar width.
pub const CARET_WIDTH: f64 = 0.09;
/// Padding around the whole layout. It keeps ink and the caret from being clipped, and makes a
/// plain line occupy `TEXT_ASCENT + TEXT_DESCENT + 2*ROOT_PAD = 1.6em` — the same height as the
/// editor's `line-height: 1.6` empty-placeholder line box, so the editor's height and top gap
/// do not change when the first character is typed.
pub const ROOT_PAD: f64 = 0.3;

// ---------------------------------------------------------------------------
// Shared geometry types
// ---------------------------------------------------------------------------

/// An axis-aligned rectangle in layout units (origin at the layout's top-left, y grows down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    #[must_use]
    pub const fn at(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    #[must_use]
    pub const fn shifted(self, dx: f64, dy: f64) -> Self {
        Self::at(self.x + dx, self.y + dy, self.width, self.height)
    }

    #[must_use]
    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

/// What a tap on a region does. Both map onto the existing application-layer cursor API, so
/// the UI stays free of cursor logic: `AfterSymbol` goes through `cursor_after_symbol` (the
/// documented "tap places the caret after the symbol" rule, including structure edges), and
/// `Offset` is a plain interior insertion offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitAction {
    AfterSymbol(Span),
    Offset(usize),
}

/// A tappable region with nested, higher-priority regions. Rendering positions and hit
/// regions are produced together from the same boxes, so they can never diverge.
#[derive(Clone, Debug, PartialEq)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: HitAction,
    pub children: Vec<HitRegion>,
}

impl HitRegion {
    #[must_use]
    pub fn hit_test(&self, x: f64, y: f64) -> Option<HitAction> {
        if !self.rect.contains(x, y) {
            return None;
        }
        for child in self.children.iter().rev() {
            if let Some(action) = child.hit_test(x, y) {
                return Some(action);
            }
        }
        Some(self.action)
    }

    #[must_use]
    pub fn shifted(mut self, dx: f64, dy: f64) -> Self {
        self.rect = self.rect.shifted(dx, dy);
        self.children = self.children.into_iter().map(|c| c.shifted(dx, dy)).collect();
        self
    }
}

/// One positioned glyph run. `baseline` is the final alphabetic baseline in layout
/// coordinates; `stretch` is a vertical-only scale used for tall delimiters (the engine
/// pre-shifts `baseline` so the stretched ink exactly fills its box).
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub text: String,
    pub class: Option<TokenClass>,
    pub x_center: f64,
    pub baseline: f64,
    pub size: f64,
    pub stretch: f64,
    pub span: Option<Span>,
}

/// The display list. Everything the renderer draws comes from here; it draws nothing else.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Glyph(Glyph),
    Bar(Rect),
    SlotOutline(Rect),
}

impl Draw {
    #[must_use]
    pub fn shifted(self, dx: f64, dy: f64) -> Self {
        match self {
            Self::Glyph(glyph) => Self::Glyph(Glyph {
                x_center: glyph.x_center + dx,
                baseline: glyph.baseline + dy,
                ..glyph
            }),
            Self::Bar(rect) => Self::Bar(rect.shifted(dx, dy)),
            Self::SlotOutline(rect) => Self::SlotOutline(rect.shifted(dx, dy)),
        }
    }
}

/// The complete shared layout of one notation tree: dimensions, display list, caret geometry
/// and hit regions, all in the same coordinate system.
#[derive(Clone, Debug, PartialEq)]
pub struct MathLayout {
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
    pub draws: Vec<Draw>,
    pub caret: Option<Rect>,
    pub hit: HitRegion,
}

impl MathLayout {
    #[must_use]
    pub const fn height(&self) -> f64 {
        self.ascent + self.descent
    }

    /// The y coordinate of the root baseline.
    #[must_use]
    pub const fn baseline(&self) -> f64 {
        self.ascent
    }

    /// Total hit-test: the deepest region containing the point, falling back to the root.
    #[must_use]
    pub fn hit_test(&self, x: f64, y: f64) -> HitAction {
        self.hit.hit_test(x, y).unwrap_or(self.hit.action)
    }
}

/// Lay out a notation tree at the root font size. Pure and deterministic: the same tree
/// always produces the same geometry, and the caret never influences any measurement.
#[must_use]
pub fn layout_notation(node: &Notation) -> MathLayout {
    let piece = node_piece(node, 1.0).shifted(ROOT_PAD, ROOT_PAD);
    MathLayout {
        width: piece.width + 2.0 * ROOT_PAD,
        ascent: piece.ascent + ROOT_PAD,
        descent: piece.descent + ROOT_PAD,
        draws: piece.draws,
        caret: piece.caret,
        hit: piece.hit,
    }
}

/// The empty-editor placeholder: a "0" followed by the caret, laid out with exactly the same
/// root metrics as a real expression. Rendering it through the same engine guarantees the
/// editor's height and top gap are identical before and after the first character is typed.
/// The renderer recolours the glyph to the dim placeholder colour.
#[must_use]
pub fn placeholder_layout() -> MathLayout {
    let zero = Notation::Text {
        text: "0".to_string(),
        class: TokenClass::Number,
        span: Span::new(0, 0),
        atomic: false,
    };
    layout_notation(&Notation::Row(vec![zero, Notation::Caret]))
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

/// A measured subtree with local coordinates: origin at the box's top-left, baseline at
/// `y = ascent`. Combinators translate children and merge their draws, caret and hit regions.
#[derive(Clone, Debug)]
struct Piece {
    width: f64,
    ascent: f64,
    descent: f64,
    draws: Vec<Draw>,
    caret: Option<Rect>,
    hit: HitRegion,
}

impl Piece {
    fn height(&self) -> f64 {
        self.ascent + self.descent
    }

    /// A zero-width box with ordinary text metrics: meaningful geometry for empty rows.
    fn blank(size: f64) -> Self {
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

    fn shifted(mut self, dx: f64, dy: f64) -> Self {
        self.draws = self.draws.into_iter().map(|d| d.shifted(dx, dy)).collect();
        self.caret = self.caret.map(|rect| rect.shifted(dx, dy));
        self.hit = self.hit.shifted(dx, dy);
        self
    }
}

const EMPTY_ROW: Notation = Notation::Row(Vec::new());
const EMPTY_ROW_REF: &Notation = &EMPTY_ROW;

fn slot_at(slots: &[Notation], index: usize) -> &Notation {
    slots.get(index).unwrap_or(EMPTY_ROW_REF)
}

fn script_size(size: f64) -> f64 {
    (size * SCRIPT_SCALE).max(SCRIPT_MIN)
}

fn limit_size(size: f64) -> f64 {
    (size * LIMIT_SCALE).max(LIMIT_MIN)
}

/// Whether a subtree has no visible symbols (an empty editable slot). Mirrors the renderer's
/// historical definition so empty slots keep their insertion geometry.
fn is_empty(node: &Notation) -> bool {
    match node {
        Notation::Text { text, .. } => text.is_empty(),
        Notation::Row(parts) => parts.iter().all(is_empty),
        Notation::Caret => true,
        _ => false,
    }
}

fn structure_span(node: &Notation) -> Option<Span> {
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

fn sole_operator(node: &Notation) -> Option<(&str, Span)> {
    if let Notation::Text { text, class: TokenClass::Operator, span, .. } = sole_leaf(node)?
        && matches!(text.as_str(), "+" | "-" | "*" | "/" | ",")
    {
        return Some((text.as_str(), *span));
    }
    None
}

fn sole_paren(node: &Notation) -> Option<(bool, Span)> {
    if let Notation::Text { text, class: TokenClass::Paren, span, .. } = sole_leaf(node)? {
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

fn prev_operand(parts: &[Notation], index: usize) -> bool {
    parts[..index].iter().rev().find_map(|p| edge_kind(p, true)) == Some(EdgeKind::Operand)
}

fn next_operand(parts: &[Notation], index: usize) -> bool {
    parts[index + 1..].iter().find_map(|p| edge_kind(p, false)) == Some(EdgeKind::Operand)
}

/// Fallback tap action for a row's own background: after the trailing structure's edge, or
/// the plain end offset. Child regions tile the row, so this is rarely reached.
fn row_fallback(parts: &[Notation]) -> HitAction {
    let end = parts.iter().filter_map(span_of).map(|s| s.end).max().unwrap_or(0);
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

/// Add horizontal spacing around an already-measured piece without disturbing its interior
/// (in particular its caret). Used for binary-operator spacing so the caret wrapped around an
/// operator by the editing layer is preserved exactly.
fn pad_piece(piece: Piece, left: f64, right: f64) -> Piece {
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
fn hstack(pieces: Vec<Piece>, size: f64, action: HitAction) -> Piece {
    let ascent = pieces.iter().fold(TEXT_ASCENT * size, |acc, p| acc.max(p.ascent));
    let descent = pieces.iter().fold(TEXT_DESCENT * size, |acc, p| acc.max(p.descent));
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
        hit: HitRegion { rect: Rect::at(0.0, 0.0, width, height), action, children },
    }
}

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
        draws: vec![Draw::SlotOutline(Rect::at(0.0, 0.0, width, ascent + descent))],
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
    glyph_piece(text, Some(class), size, action, Some(span), pad_left, pad_right)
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
    let x = if old.x + old.width / 2.0 < width / 2.0 { 0.0 } else { width };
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
                let Some((_, open_span)) = parens[open] else { continue };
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
                new_open.caret =
                    stretch_caret(open_caret, new_open.width, new_open.height(), size);
                new_close.caret =
                    stretch_caret(close_caret, new_close.width, new_close.height(), size);
                pieces[open] = new_open;
                pieces[index] = new_close;
            }
            None => {}
        }
    }
}

/// A horizontal row: one shared baseline, operator spacing between operands, stretched
/// paren pairs, and a caret recorded at the insertion pen position with the row's own height.
fn row_piece(parts: &[Notation], size: f64) -> Piece {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut parens: Vec<Option<(bool, Span)>> = Vec::new();
    let mut caret_pen = None;
    let mut pen = 0.0;
    for (index, part) in parts.iter().enumerate() {
        if matches!(part, Notation::Caret) {
            if caret_pen.is_none() {
                caret_pen = Some(pen);
            }
            continue;
        }
        let paren = sole_paren(part);
        // Lay the child out normally first so any caret it wraps is preserved; then add
        // operator spacing around it (spacing depends only on neighbours, never the caret).
        let piece = node_piece(part, size);
        let piece = if sole_operator(part).is_some() {
            let left = if prev_operand(parts, index) { OP_SPACING * size } else { 0.0 };
            let right = if next_operand(parts, index) { OP_SPACING * size } else { 0.0 };
            pad_piece(piece, left, right)
        } else {
            piece
        };
        pen += piece.width;
        pieces.push(piece);
        parens.push(paren);
    }
    stretch_parens(&mut pieces, &parens, size);
    let mut piece = hstack(pieces, size, row_fallback(parts));
    if let Some(x) = caret_pen {
        let width = CARET_WIDTH * size;
        piece.caret = Some(Rect::at(x - width / 2.0, 0.0, width, piece.height()));
    }
    piece
}

/// An editable slot: a filled slot keeps its content's geometry and taps on its background go
/// to its end; an empty slot gets the fixed minimum box and taps go to its insertion offset.
/// `fallback` is a point span at the slot's hole for when the editing layer dropped the empty
/// text (so it carries no span of its own).
fn slot_piece(slot: &Notation, size: f64, fallback: Span) -> Piece {
    let region = span_of(slot);
    let start = region.map_or(fallback.start, |s| s.start);
    let end = region.map_or(fallback.end, |s| s.end);
    let inner = node_piece(slot, size);
    if is_empty(slot) {
        let mut piece = if inner.draws.iter().any(|d| matches!(d, Draw::SlotOutline(_))) {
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
            hit: HitRegion { rect, action: HitAction::Offset(end), children: vec![inner.hit] },
        }
    }
}

/// Fallback hole offsets for comma-separated slots in source order. When a slot's empty text
/// was dropped by the editing layer, its hole sits at the running cursor (just after the
/// previous slot's end plus the separating comma).
fn ordered_slot_points(slots: &[Notation], span: Span, open_len: usize) -> Vec<Span> {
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

/// Fraction geometry from already-measured parts: the bar centres on the math axis, the
/// parts centre horizontally, and the whole box reports its true ascent/descent.
fn fraction_from_pieces(num: Piece, den: Piece, size: f64, action: HitAction) -> Piece {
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
fn attach_script(base: Piece, sup: Piece, size: f64, sup_size: f64, action: HitAction) -> Piece {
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

fn power_piece(slots: &[Notation], span: Span, size: f64) -> Piece {
    let base = slot_piece(slot_at(slots, 0), size, Span::new(span.start, span.start));
    let sup_size = script_size(size);
    let exponent = slot_piece(slot_at(slots, 1), sup_size, Span::new(span.end, span.end));
    attach_script(base, exponent, size, sup_size, HitAction::AfterSymbol(span))
}

fn call_piece(function: Function, slots: &[Notation], span: Span, size: f64) -> Piece {
    // Tapping the name enters the argument (the documented tap rule): the name occupies the
    // canonical spelled prefix of the structure's span.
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
    let hole = span.start + function.name().len() + 1;
    let arg = slot_piece(slot_at(slots, 0), size, Span::new(hole, hole));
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
    hstack(vec![name, open, arg, close], size, HitAction::AfterSymbol(span))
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

fn bigop_piece(sum: bool, slots: &[Notation], span: Span, size: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    let limit = limit_size(size);
    // "sum(" / "prod(" opening spellings; slots are comma-separated in source order.
    let points = ordered_slot_points(slots, span, if sum { 4 } else { 5 });
    let point = |i: usize| points.get(i).copied().unwrap_or(span);
    let index = slot_piece(slot_at(slots, 0), limit, point(0));
    let lower = slot_piece(slot_at(slots, 1), limit, point(1));
    let upper = slot_piece(slot_at(slots, 2), limit, point(2));
    let body = slot_piece(slot_at(slots, 3), size, point(3));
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

    let column_width = upper.width.max(symbol.width).max(lower_row.width);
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
    // Each part owns its own vertical band (not the full height): the stacked scripts share a
    // column, so full-height wrappers would overlap and misroute taps between limits/symbol.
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

fn derivative_piece(partial: bool, slots: &[Notation], span: Span, size: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    let d = if partial { "\u{2202}" } else { "d" };
    let sup_size = script_size(size);
    let has_order = slots.len() >= 3;
    let variable = slot_piece(slot_at(slots, 0), size, span);
    let order =
        if has_order { Some(slot_piece(slot_at(slots, 1), sup_size, span)) } else { None };
    let operand = slot_piece(slot_at(slots, if has_order { 2 } else { 1 }), size, span);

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
    // The order is shown in both numerator and denominator; the caret lives at the first
    // (numerator) occurrence only.
    let den_order = order.map(|mut piece| {
        piece.caret = None;
        piece
    });
    let den = match den_order {
        Some(order) => attach_script(den_base, order, size, sup_size, action),
        None => den_base,
    };
    let fraction = fraction_from_pieces(num, den, size, action);
    let open = delimiter_piece("(", operand.ascent, operand.descent, size, action, None);
    let close = delimiter_piece(")", operand.ascent, operand.descent, size, action, None);
    hstack(vec![fraction, open, operand, close], size, action)
}

fn differential_piece(slots: &[Notation], span: Span, size: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    hstack(
        vec![
            glyph_piece("d", Some(TokenClass::Function), size, action, None, 0.0, 0.0),
            slot_piece(slot_at(slots, 0), size, span),
        ],
        size,
        action,
    )
}

fn node_piece(node: &Notation, size: f64) -> Piece {
    match node {
        Notation::Text { text, class, span, .. } => {
            text_piece(text, *class, *span, size, 0.0, 0.0)
        }
        Notation::Row(parts) => row_piece(parts, size),
        Notation::Fraction { numerator, denominator, span, slash } => {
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