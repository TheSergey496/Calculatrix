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
//! ## Width-constrained wrapping
//!
//! [`layout_notation`] measures at the natural (unbounded) width and is used for passive history
//! rows. [`layout_notation_within`] measures against an available width (in root em) and wraps
//! the expression onto additional visual lines instead of overflowing horizontally. Wrapping is
//! structural: rows break at legal mathematical boundaries (before/after binary operators,
//! after commas, at whitespace and juxtaposition), never inside an indivisible token. Fractions
//! keep their vertical bar; an over-wide fraction wraps its numerator and denominator
//! independently above/below the same bar. Powers, calls, big operators and calculus structures
//! wrap their interior slots while keeping their tightly coupled glyphs attached. The caret and
//! hit regions are produced per visual line from the same boxes, so wrapping cannot desynchronise
//! rendering, caret placement and touch hit-testing. Because the caret is layout-neutral, moving
//! the cursor never changes a line break.
//!
//! This module contains no Dioxus imports: it is pure geometry, unit-tested without a DOM
//! (`math_layout_tests.rs`, `math_layout_wrap_tests.rs`).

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
/// Vertical gap between wrapped visual lines of a row, at the row's font size.
pub const LINE_GAP: f64 = 0.35;

/// Tolerance for width comparisons during wrapping (floating-point dust only).
const WRAP_EPS: f64 = 1e-9;
/// Tolerance for merging touching glyph boxes into one visual line (e.g. an exponent whose
/// bottom meets its base's top).
const LINE_MERGE_EPS: f64 = 1e-6;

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

    #[must_use]
    pub const fn scaled(self, s: f64) -> Self {
        Self::at(self.x * s, self.y * s, self.width * s, self.height * s)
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

    #[must_use]
    pub fn scaled(mut self, s: f64) -> Self {
        self.rect = self.rect.scaled(s);
        self.children = self.children.into_iter().map(|c| c.scaled(s)).collect();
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

    #[must_use]
    pub fn scaled(self, s: f64) -> Self {
        match self {
            Self::Glyph(glyph) => Self::Glyph(Glyph {
                x_center: glyph.x_center * s,
                baseline: glyph.baseline * s,
                size: glyph.size * s,
                ..glyph
            }),
            Self::Bar(rect) => Self::Bar(rect.scaled(s)),
            Self::SlotOutline(rect) => Self::SlotOutline(rect.scaled(s)),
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

    /// Uniformly scale the whole layout (used only as a degenerate-viewport safety net so the
    /// reported width can never exceed the available width).
    #[must_use]
    pub fn scaled(mut self, s: f64) -> Self {
        self.width *= s;
        self.ascent *= s;
        self.descent *= s;
        self.draws = self.draws.into_iter().map(|d| d.scaled(s)).collect();
        self.caret = self.caret.map(|r| r.scaled(s));
        self.hit = self.hit.scaled(s);
        self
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

/// Lay out a notation tree constrained to `max_width` root em, wrapping onto additional visual
/// lines instead of overflowing horizontally. The reported width never exceeds `max_width`.
/// Deterministic and caret-neutral: moving the cursor cannot change a line break.
#[must_use]
pub fn layout_notation_within(node: &Notation, max_width: f64) -> MathLayout {
    let budget = (max_width - 2.0 * ROOT_PAD).max(ADVANCE);
    let piece = fit(node_piece_within(node, 1.0, budget), budget);
    let piece = piece.shifted(ROOT_PAD, ROOT_PAD);
    let layout = MathLayout {
        width: piece.width + 2.0 * ROOT_PAD,
        ascent: piece.ascent + ROOT_PAD,
        descent: piece.descent + ROOT_PAD,
        draws: piece.draws,
        caret: piece.caret,
        hit: piece.hit,
    };
    // Degenerate-viewport safety net: even a sub-1em container must not overflow.
    if layout.width > max_width && max_width > 0.0 {
        let layout_width = layout.width;
        layout.scaled(max_width / layout_width)
    } else {
        layout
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
// Visual lines and vertical caret navigation (derived from the rendered hit geometry)
// ---------------------------------------------------------------------------

/// Direction for visual-line caret navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalDirection {
    Up,
    Down,
}

/// Collect the leaf hit regions (painted glyphs, slot outlines, delimiters, big-operator
/// bands) — the same regions the renderer projects as tap targets. Zero-area regions (empty
/// rows, the caret) are skipped.
fn collect_leaves(region: &HitRegion, out: &mut Vec<(Rect, HitAction)>) {
    if region.children.is_empty() {
        if region.rect.width > WRAP_EPS && region.rect.height > WRAP_EPS {
            out.push((region.rect, region.action));
        }
    } else {
        for child in &region.children {
            collect_leaves(child, out);
        }
    }
}

struct LineGroup {
    band: Rect,
    members: Vec<(Rect, HitAction)>,
}

/// Group leaf regions into visual lines by vertical overlap. Touching boxes merge (an exponent
/// whose bottom meets its base's top stays on the base's line); separated boxes (wrapped lines,
/// numerator vs denominator, stacked limits) form distinct lines.
fn line_groups(layout: &MathLayout) -> Vec<LineGroup> {
    let mut leaves = Vec::new();
    collect_leaves(&layout.hit, &mut leaves);
    leaves.sort_by(|left, right| {
        left.0.y.total_cmp(&right.0.y).then(left.0.x.total_cmp(&right.0.x))
    });
    let mut groups: Vec<LineGroup> = Vec::new();
    for (rect, action) in leaves {
        if let Some(group) = groups.last_mut()
            && rect.y <= group.band.y + group.band.height + LINE_MERGE_EPS
        {
            let bottom = (group.band.y + group.band.height).max(rect.y + rect.height);
            let left_x = group.band.x.min(rect.x);
            let right = (group.band.x + group.band.width).max(rect.x + rect.width);
            group.band = Rect::at(left_x, group.band.y, right - left_x, bottom - group.band.y);
            group.members.push((rect, action));
            continue;
        }
        groups.push(LineGroup { band: rect, members: vec![(rect, action)] });
    }
    groups
}

/// The visual line bands of a layout, top to bottom, derived from the rendered geometry. A
/// single-line expression reports one band; a wrapped row reports one band per line.
#[must_use]
pub fn visual_lines(layout: &MathLayout) -> Vec<Rect> {
    line_groups(layout).into_iter().map(|group| group.band).collect()
}

fn action_key(action: HitAction) -> (u8, usize, usize) {
    match action {
        HitAction::AfterSymbol(span) => (0, span.start, span.end),
        HitAction::Offset(offset) => (1, offset, 0),
    }
}

/// The tap action that places the caret at the visually corresponding position on the adjacent
/// visual line, or `None` when there is no such line (clamp). Uses the same hit-region geometry
/// as rendering and touch hit-testing, so the resulting caret is always a canonical position.
#[must_use]
pub fn vertical_step(layout: &MathLayout, direction: VerticalDirection) -> Option<HitAction> {
    let caret = layout.caret?;
    let caret_x = caret.x + caret.width / 2.0;
    let caret_top = caret.y;
    let caret_bottom = caret.y + caret.height;
    let groups = line_groups(layout);
    let mut best: Option<(f64, f64, f64, (u8, usize, usize), HitAction)> = None;
    for group in &groups {
        let line_dist = match direction {
            VerticalDirection::Up => caret_top - (group.band.y + group.band.height),
            VerticalDirection::Down => group.band.y - caret_bottom,
        };
        if line_dist < -LINE_MERGE_EPS {
            continue; // overlaps the caret's own line band
        }
        let line_dist = line_dist.max(0.0);
        for (rect, action) in &group.members {
            let h_dist = if caret_x < rect.x {
                rect.x - caret_x
            } else if caret_x > rect.x + rect.width {
                caret_x - (rect.x + rect.width)
            } else {
                0.0
            };
            let key = (line_dist, h_dist, rect.x, action_key(*action));
            let replace = match &best {
                None => true,
                Some(best_key) => {
                    key.0.total_cmp(&best_key.0)
                        .then(key.1.total_cmp(&best_key.1))
                        .then(key.2.total_cmp(&best_key.2))
                        .then(key.3.cmp(&best_key.3))
                        == std::cmp::Ordering::Less
                }
            };
            if replace {
                best = Some((key.0, key.1, key.2, key.3, *action));
            }
        }
    }
    best.map(|chosen| chosen.4)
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

    /// Uniformly scale a measured piece (used to fit an indivisible over-wide token, and as a
    /// degenerate-viewport safety net). Glyph `stretch` is a ratio and is preserved.
    fn scaled(mut self, s: f64) -> Self {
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

/// Stretch one delimiter to the ascent/descent of `pieces[lo..hi]`, preserving its caret side.
fn stretch_delim(
    pieces: &mut [Piece],
    parens: &[Option<(bool, Span)>],
    idx: usize,
    lo: usize,
    hi: usize,
    size: f64,
) {
    let Some((is_open, span)) = parens[idx] else { return };
    let inner_ascent = pieces[lo..hi].iter().fold(0.0, |acc: f64, p| acc.max(p.ascent));
    let inner_descent = pieces[lo..hi].iter().fold(0.0, |acc: f64, p| acc.max(p.descent));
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
fn stretch_parens_segment(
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
fn measure_row_parts(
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
            let left = if prev_operand(parts, index) { OP_SPACING * size } else { 0.0 };
            let right = if next_operand(parts, index) { OP_SPACING * size } else { 0.0 };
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
    let pen: Option<f64> =
        caret_index.map(|c| pieces.iter().take(c).map(|p| p.width).sum());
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
fn slot_piece_from(inner: Piece, slot: &Notation, size: f64, fallback: Span) -> Piece {
    let region = span_of(slot);
    let start = region.map_or(fallback.start, |s| s.start);
    let end = region.map_or(fallback.end, |s| s.end);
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

fn slot_piece(slot: &Notation, size: f64, fallback: Span) -> Piece {
    slot_piece_from(node_piece(slot, size), slot, size, fallback)
}

fn slot_piece_within(slot: &Notation, size: f64, fallback: Span, budget: f64) -> Piece {
    slot_piece_from(node_piece_within(slot, size, budget), slot, size, fallback)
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

/// A named call: name + delimiters around an already-measured argument. Shared by the natural
/// and bounded call measurers so the name never separates from its argument.
fn compose_call(function: Function, arg: Piece, span: Span, size: f64) -> Piece {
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
    hstack(vec![name, open, arg, close], size, HitAction::AfterSymbol(span))
}

fn call_piece(function: Function, slots: &[Notation], span: Span, size: f64) -> Piece {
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
fn bigop_column(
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
fn assemble_bigop(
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
fn derivative_fraction(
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
    let order =
        if has_order { Some(slot_piece(slot_at(slots, 1), sup_size, span)) } else { None };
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
fn compose_derivative(fraction: Piece, operand: Piece, size: f64, action: HitAction) -> Piece {
    let open = delimiter_piece("(", operand.ascent, operand.descent, size, action, None);
    let close = delimiter_piece(")", operand.ascent, operand.descent, size, action, None);
    hstack(vec![fraction, open, operand, close], size, action)
}

fn derivative_piece(partial: bool, slots: &[Notation], span: Span, size: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    let fraction = derivative_fraction(partial, slots, span, size, action);
    let has_order = slots.len() >= 3;
    let operand = slot_piece(slot_at(slots, if has_order { 2 } else { 1 }), size, span);
    compose_derivative(fraction, operand, size, action)
}

/// A differential `d` followed by an already-measured variable slot.
fn compose_differential(variable: Piece, size: f64, action: HitAction) -> Piece {
    hstack(
        vec![
            glyph_piece("d", Some(TokenClass::Function), size, action, None, 0.0, 0.0),
            variable,
        ],
        size,
        action,
    )
}

fn differential_piece(slots: &[Notation], span: Span, size: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    compose_differential(slot_piece(slot_at(slots, 0), size, span), size, action)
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

// ---------------------------------------------------------------------------
// Width-constrained wrapping engine
// ---------------------------------------------------------------------------

/// Uniformly fit a piece into `budget` (last-resort safety net; preserves proportions).
fn fit(piece: Piece, budget: f64) -> Piece {
    if piece.width > budget + WRAP_EPS && piece.width > 0.0 {
        let piece_width = piece.width;
        piece.scaled(budget / piece_width)
    } else {
        piece
    }
}

/// Measure a node against an available width (root em at the current scale). If the natural
/// measurement fits, it is returned unchanged; otherwise the node wraps structurally.
fn node_piece_within(node: &Notation, size: f64, budget: f64) -> Piece {
    let natural = node_piece(node, size);
    if natural.width <= budget + WRAP_EPS {
        return natural;
    }
    match node {
        Notation::Row(parts) => wrap_row(parts, size, budget),
        Notation::Fraction { numerator, denominator, span, slash } => {
            let pad = FRAC_PAD_X * size;
            let side = FRAC_SIDE * size;
            let content = (budget - 2.0 * pad - 2.0 * side).max(ADVANCE * size);
            let num = slot_piece_within(numerator, size, Span::new(*slash, *slash), content);
            let den =
                slot_piece_within(denominator, size, Span::new(slash + 1, slash + 1), content);
            let piece = fraction_from_pieces(num, den, size, HitAction::AfterSymbol(*span));
            fit(piece, budget)
        }
        Notation::Structured { kind, slots, span } => match *kind {
            StructKind::Call(function) => call_within(function, slots, *span, size, budget),
            StructKind::Power => power_within(slots, *span, size, budget),
            StructKind::Sum => bigop_within(true, slots, *span, size, budget),
            StructKind::Prod => bigop_within(false, slots, *span, size, budget),
            StructKind::Derivative { partial } => {
                derivative_within(partial, slots, *span, size, budget)
            }
            StructKind::Differential => differential_within(slots, *span, size, budget),
        },
        Notation::Text { .. } => fit(natural, budget),
        Notation::Caret => natural,
    }
}

/// Edge kind of a part for break decisions (distinguishes comma and close paren).
#[derive(Clone, Copy, PartialEq, Eq)]
enum PEdge {
    Space,
    Operator,
    Comma,
    Open,
    Close,
    Operand,
}

fn leaf_edge(node: &Notation, last: bool) -> Option<PEdge> {
    match node {
        Notation::Caret => None,
        Notation::Row(parts) => {
            if last {
                parts.iter().rev().find_map(|part| leaf_edge(part, true))
            } else {
                parts.iter().find_map(|part| leaf_edge(part, false))
            }
        }
        Notation::Text { text, class, .. } => Some(match class {
            TokenClass::Whitespace => PEdge::Space,
            TokenClass::Operator if text == "," => PEdge::Comma,
            TokenClass::Operator => PEdge::Operator,
            TokenClass::Paren if text == "(" => PEdge::Open,
            TokenClass::Paren if text == ")" => PEdge::Close,
            _ => PEdge::Operand,
        }),
        _ => Some(PEdge::Operand),
    }
}

/// Flatten transparent rows into effective leaves (skipping carets), without descending into
/// fractions/structured nodes (their slots are separate containers).
fn effective_leaves<'a>(node: &'a Notation, out: &mut Vec<&'a Notation>) {
    match node {
        Notation::Row(parts) => {
            for part in parts {
                effective_leaves(part, out);
            }
        }
        Notation::Caret => {}
        other => out.push(other),
    }
}

struct PartInfo {
    first: PEdge,
    last: PEdge,
    /// Some when every effective leaf is text of one class with contiguous spans: an
    /// indivisible token run that may merge with an adjacent same-class run.
    pure: Option<(TokenClass, Span)>,
    /// Contains a fraction/structured leaf (an over-wide cluster recurses rather than scales).
    has_structure: bool,
}

fn part_info(node: &Notation) -> PartInfo {
    let first = leaf_edge(node, false).unwrap_or(PEdge::Operand);
    let last = leaf_edge(node, true).unwrap_or(PEdge::Operand);
    let mut leaves = Vec::new();
    effective_leaves(node, &mut leaves);
    let pure = (|| {
        let (class0, span0) = match leaves.first()? {
            Notation::Text { class, span, .. } => (*class, *span),
            _ => return None,
        };
        let start = span0.start;
        let mut end = span0.end;
        for leaf in &leaves[1..] {
            match leaf {
                Notation::Text { class, span, .. } if *class == class0 && span.start == end => {
                    end = span.end;
                }
                _ => return None,
            }
        }
        Some((class0, Span::new(start, end)))
    })();
    let has_structure = leaves.iter().any(|leaf| structure_span(leaf).is_some());
    PartInfo { first, last, pure, has_structure }
}

/// Whether an operand edge precedes `index` (ignoring whitespace): distinguishes binary from
/// unary operators so a unary sign never orphans at a line break.
fn has_operand_before(infos: &[PartInfo], index: usize) -> bool {
    infos[..index]
        .iter()
        .rev()
        .find(|info| info.last != PEdge::Space)
        .is_some_and(|info| info.last == PEdge::Operand)
}

/// Whether parts `prev` and `next` (adjacent, non-caret) must stay in one cluster.
fn must_merge(infos: &[PartInfo], prev: usize, next: usize) -> bool {
    if let (Some((class_prev, span_prev)), Some((class_next, span_next))) =
        (infos[prev].pure, infos[next].pure)
        && class_prev == class_next
        && span_prev.end == span_next.start
    {
        return true;
    }
    if infos[next].first == PEdge::Comma || infos[next].first == PEdge::Close {
        return true;
    }
    if infos[prev].last == PEdge::Operator && !has_operand_before(infos, prev) {
        return true;
    }
    if infos[prev].last == PEdge::Open && infos[next].first == PEdge::Close {
        return true;
    }
    false
}

/// Whether a line may break between the cluster ending at part `left` and the cluster starting
/// at part `right`.
fn can_break(infos: &[PartInfo], left: usize, right: usize) -> bool {
    let last = infos[left].last;
    let first = infos[right].first;
    if last == PEdge::Space || first == PEdge::Space {
        return true;
    }
    if first == PEdge::Operator {
        return true;
    }
    if first == PEdge::Comma {
        return false;
    }
    if last == PEdge::Comma {
        return true;
    }
    if last == PEdge::Operator && has_operand_before(infos, left) {
        return true;
    }
    if last == PEdge::Open {
        return true;
    }
    if first == PEdge::Close {
        return true;
    }
    if last == PEdge::Operand && first == PEdge::Open {
        return true;
    }
    if last == PEdge::Close && first == PEdge::Operand {
        return true;
    }
    false
}

/// Group adjacent parts into indivisible clusters (tokens, structures, bound unary signs).
fn cluster_parts(infos: &[PartInfo]) -> Vec<(usize, usize)> {
    let mut clusters = Vec::new();
    let mut start = 0;
    while start < infos.len() {
        let mut end = start + 1;
        while end < infos.len() && must_merge(infos, end - 1, end) {
            end += 1;
        }
        clusters.push((start, end));
        start = end;
    }
    clusters
}

/// Resolve a cluster that is wider than the budget even on a line of its own: recurse into
/// structures/composite rows, or fit-scale an indivisible token. Never splits a token.
fn resolve_overlong(
    pieces: &mut [Piece],
    leaves: &[&Notation],
    infos: &[PartInfo],
    start: usize,
    end: usize,
    size: f64,
    budget: f64,
) {
    if start + 1 == end {
        if infos[start].pure.is_none() {
            pieces[start] = node_piece_within(leaves[start], size, budget);
        } else {
            let width = pieces[start].width;
            if width > 0.0 {
                pieces[start] = pieces[start].clone().scaled(budget / width);
            }
        }
        return;
    }
    let structure: Vec<usize> =
        (start..end).filter(|&index| infos[index].has_structure).collect();
    if structure.is_empty() {
        let width: f64 = pieces[start..end].iter().map(|piece| piece.width).sum();
        if width > 0.0 {
            let scale = budget / width;
            for piece in &mut pieces[start..end] {
                *piece = piece.clone().scaled(scale);
            }
        }
        return;
    }
    let fixed: f64 = (start..end)
        .filter(|index| !infos[*index].has_structure)
        .map(|index| pieces[index].width)
        .sum();
    let share_count = structure.iter().fold(0.0, |acc: f64, _| acc + 1.0);
    let share = ((budget - fixed) / share_count).max(ADVANCE * size);
    for index in structure {
        pieces[index] = node_piece_within(leaves[index], size, share);
    }
    let width: f64 = pieces[start..end].iter().map(|piece| piece.width).sum();
    if width > budget + WRAP_EPS && width > 0.0 {
        let scale = budget / width;
        for piece in &mut pieces[start..end] {
            *piece = piece.clone().scaled(scale);
        }
    }
}

/// Greedily pack clusters into lines at legal break opportunities, cutting at the last legal
/// opportunity before overflow. Every cluster already fits the budget on its own.
fn pack_clusters(widths: &[f64], breakable: &[bool], budget: f64) -> Vec<(usize, usize)> {
    let count = widths.len();
    let mut prefix = vec![0.0; count + 1];
    for index in 0..count {
        prefix[index + 1] = prefix[index] + widths[index];
    }
    let mut lines = Vec::new();
    let mut start = 0;
    let mut last_break: Option<usize> = None;
    for index in 0..count {
        let width_before = prefix[index] - prefix[start];
        if index > start && width_before + widths[index] > budget + WRAP_EPS {
            let cut = if breakable[index] { index } else { last_break.unwrap_or(index) };
            lines.push((start, cut));
            start = cut;
            last_break = None;
        }
        if breakable[index] && index > start {
            last_break = Some(index);
        }
    }
    lines.push((start, count));
    lines
}

/// Stack visual lines: the first line's baseline is the piece baseline; later lines hang below
/// with `LINE_GAP`. Each line keeps its own caret band and hit sub-tree, so caret geometry and
/// touch hit-testing work on every wrapped line.
fn vstack_lines(lines: Vec<Piece>, size: f64, action: HitAction) -> Piece {
    if lines.len() == 1 {
        return lines.into_iter().next().unwrap();
    }
    let gap = LINE_GAP * size;
    let width = lines.iter().fold(0.0, |acc: f64, piece| acc.max(piece.width));
    let first_ascent = lines[0].ascent;
    let mut draws = Vec::new();
    let mut caret = None;
    let mut children = Vec::new();
    let mut y = 0.0;
    for line in lines {
        let height = line.height();
        let line_action = line.hit.action;
        let line = line.shifted(0.0, y);
        draws.extend(line.draws);
        if caret.is_none() {
            caret = line.caret;
        }
        children.push(HitRegion {
            rect: Rect::at(0.0, y, width, height),
            action: line_action,
            children: vec![line.hit],
        });
        y += height + gap;
    }
    let total = y - gap;
    let ascent = first_ascent;
    let descent = total - ascent;
    Piece {
        width,
        ascent,
        descent,
        draws,
        caret,
        hit: HitRegion { rect: Rect::at(0.0, 0.0, width, total), action, children },
    }
}

/// Wrap a row onto visual lines at legal mathematical boundaries. Deterministic and
/// caret-neutral: cluster widths and break flags ignore the zero-width caret.
fn wrap_row(parts: &[Notation], size: f64, budget: f64) -> Piece {
    let (mut pieces, parens, caret_index) = measure_row_parts(parts, size);
    if pieces.is_empty() {
        return hstack(pieces, size, row_fallback(parts));
    }
    let leaves: Vec<&Notation> =
        parts.iter().filter(|part| !matches!(part, Notation::Caret)).collect();
    let infos: Vec<PartInfo> = leaves.iter().map(|leaf| part_info(*leaf)).collect();
    let clusters = cluster_parts(&infos);

    let mut widths: Vec<f64> = clusters
        .iter()
        .map(|&(start, end)| pieces[start..end].iter().map(|piece| piece.width).sum())
        .collect();
    for (cluster_index, &(start, end)) in clusters.iter().enumerate() {
        if widths[cluster_index] > budget + WRAP_EPS {
            resolve_overlong(&mut pieces, &leaves, &infos, start, end, size, budget);
            widths[cluster_index] = pieces[start..end].iter().map(|piece| piece.width).sum();
        }
    }

    let breakable: Vec<bool> = clusters
        .iter()
        .enumerate()
        .map(|(index, &(start, _))| {
            if index == 0 { false } else { can_break(&infos, clusters[index - 1].1 - 1, start) }
        })
        .collect();
    let cluster_lines = pack_clusters(&widths, &breakable, budget);
    let piece_lines: Vec<(usize, usize)> = cluster_lines
        .iter()
        .map(|&(start, end)| (clusters[start].0, clusters[end - 1].1))
        .collect();
    let multiline = piece_lines.len() > 1;

    // Assign a direct caret to its line (forward affiliation at a shared boundary).
    let caret_line = caret_index.map(|caret| {
        for (line_index, &(_, end)) in piece_lines.iter().enumerate() {
            if caret <= end {
                if caret == end
                    && line_index + 1 < piece_lines.len()
                    && piece_lines[line_index + 1].0 == end
                {
                    continue;
                }
                return line_index;
            }
        }
        piece_lines.len() - 1
    });

    let mut line_pieces = Vec::new();
    for (line_index, &(start, end)) in piece_lines.iter().enumerate() {
        let mut line: Vec<Piece> = pieces[start..end].to_vec();
        stretch_parens_segment(&mut line, &parens[start..end], size, multiline);
        let mut piece = hstack(line, size, row_fallback(parts));
        if caret_line == Some(line_index)
            && let Some(caret) = caret_index
        {
            let pen: f64 = pieces[start..caret].iter().map(|piece| piece.width).sum();
            let width = CARET_WIDTH * size;
            piece.caret = Some(Rect::at(pen - width / 2.0, 0.0, width, piece.height()));
        }
        line_pieces.push(piece);
    }
    vstack_lines(line_pieces, size, row_fallback(parts))
}

fn call_within(
    function: Function,
    slots: &[Notation],
    span: Span,
    size: f64,
    budget: f64,
) -> Piece {
    let name_width = (function.glyph().chars().count() as f64 * ADVANCE + CALL_GAP) * size;
    let fixed = name_width + 2.0 * ADVANCE * size;
    let arg_budget = budget - fixed;
    if arg_budget < ADVANCE * size {
        return fit(call_piece(function, slots, span, size), budget);
    }
    let hole = span.start + function.name().len() + 1;
    let arg = slot_piece_within(slot_at(slots, 0), size, Span::new(hole, hole), arg_budget);
    compose_call(function, arg, span, size)
}

fn power_within(slots: &[Notation], span: Span, size: f64, budget: f64) -> Piece {
    let sup_size = script_size(size);
    let kern = SUP_KERN * size;
    let base_nat = slot_piece(slot_at(slots, 0), size, Span::new(span.start, span.start));
    let sup_nat = slot_piece(slot_at(slots, 1), sup_size, Span::new(span.end, span.end));
    let avail = budget - kern;
    let min_base = ADVANCE * size;
    let min_exp = ADVANCE * sup_size;
    if avail < min_base + min_exp {
        return fit(power_piece(slots, span, size), budget);
    }
    let (base, sup) = if base_nat.width + min_exp <= avail {
        let sup_budget = avail - base_nat.width;
        let sup = slot_piece_within(
            slot_at(slots, 1),
            sup_size,
            Span::new(span.end, span.end),
            sup_budget,
        );
        (base_nat, sup)
    } else if sup_nat.width + min_base <= avail {
        let base_budget = avail - sup_nat.width;
        let base = slot_piece_within(
            slot_at(slots, 0),
            size,
            Span::new(span.start, span.start),
            base_budget,
        );
        (base, sup_nat)
    } else {
        let total = base_nat.width + sup_nat.width;
        let sup_budget = avail * (sup_nat.width / total);
        let base_budget = avail - sup_budget;
        let base = slot_piece_within(
            slot_at(slots, 0),
            size,
            Span::new(span.start, span.start),
            base_budget,
        );
        let sup = slot_piece_within(
            slot_at(slots, 1),
            sup_size,
            Span::new(span.end, span.end),
            sup_budget,
        );
        (base, sup)
    };
    attach_script(base, sup, size, sup_size, HitAction::AfterSymbol(span))
}

fn bigop_within(sum: bool, slots: &[Notation], span: Span, size: f64, budget: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    let limit = limit_size(size);
    let points = ordered_slot_points(slots, span, if sum { 4 } else { 5 });
    let point = |i: usize| points.get(i).copied().unwrap_or(span);
    let index = slot_piece(slot_at(slots, 0), limit, point(0));
    let lower_nat = slot_piece(slot_at(slots, 1), limit, point(1));
    let upper_nat = slot_piece(slot_at(slots, 2), limit, point(2));
    let gap = BIGOP_BODY_GAP * size;
    let min_body = ADVANCE * size;
    let symbol_width = ADVANCE * BIGOP_SCALE * size;
    let equals_width = (ADVANCE + 2.0 * EQ_SPACING) * limit;
    let lower_row_width = index.width + equals_width + lower_nat.width;
    let col_nat = upper_nat.width.max(symbol_width).max(lower_row_width);
    if col_nat + gap + min_body <= budget {
        let (symbol, lower_row, _) =
            bigop_column(sum, index, lower_nat, upper_nat.width, size, action);
        let body = slot_piece_within(slot_at(slots, 3), size, point(3), budget - col_nat - gap);
        assemble_bigop(symbol, lower_row, upper_nat, body, col_nat, size, action)
    } else {
        let col_budget = ((budget - gap) * 0.4).max(2.0 * ADVANCE * limit);
        let upper = slot_piece_within(slot_at(slots, 2), limit, point(2), col_budget);
        let lower_budget = (col_budget - index.width - equals_width).max(ADVANCE * limit);
        let lower = slot_piece_within(slot_at(slots, 1), limit, point(1), lower_budget);
        let (symbol, lower_row, col) = bigop_column(sum, index, lower, upper.width, size, action);
        let body_budget = (budget - gap - col).max(min_body);
        let body = slot_piece_within(slot_at(slots, 3), size, point(3), body_budget);
        let piece = assemble_bigop(symbol, lower_row, upper, body, col, size, action);
        fit(piece, budget)
    }
}

fn derivative_within(
    partial: bool,
    slots: &[Notation],
    span: Span,
    size: f64,
    budget: f64,
) -> Piece {
    let action = HitAction::AfterSymbol(span);
    let fraction = derivative_fraction(partial, slots, span, size, action);
    let fixed = fraction.width + 2.0 * ADVANCE * size;
    let operand_budget = budget - fixed;
    if operand_budget < ADVANCE * size {
        return fit(derivative_piece(partial, slots, span, size), budget);
    }
    let has_order = slots.len() >= 3;
    let operand = slot_piece_within(
        slot_at(slots, if has_order { 2 } else { 1 }),
        size,
        span,
        operand_budget,
    );
    compose_derivative(fraction, operand, size, action)
}

fn differential_within(slots: &[Notation], span: Span, size: f64, budget: f64) -> Piece {
    let action = HitAction::AfterSymbol(span);
    let var_budget = budget - ADVANCE * size;
    if var_budget < ADVANCE * size {
        return fit(differential_piece(slots, span, size), budget);
    }
    let variable = slot_piece_within(slot_at(slots, 0), size, span, var_budget);
    compose_differential(variable, size, action)
}