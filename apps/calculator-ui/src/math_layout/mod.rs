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
//!
//! ## Module map
//!
//! * [`metrics`] — the font-relative typography constants (one place to tune type).
//! * [`geometry`] — the shared coordinate types: boxes, glyphs, the display list, hit regions
//!   and the complete [`MathLayout`].
//! * [`piece`] — the internal measured-box type, the composition combinators, and the notation
//!   queries both measurers share.
//! * [`natural`] — natural (unbounded) measurement of every node kind.
//! * [`wrap`] — width-constrained measurement: clustering, legal breaks, packing and the
//!   per-structure bounded measurers. Depends on [`natural`], never the reverse.
//! * [`lines`] — visual-line bands and vertical caret navigation, derived from the rendered
//!   hit geometry so they agree with rendering and touch hit-testing.

mod geometry;
mod lines;
mod metrics;
mod natural;
mod piece;
mod wrap;

pub use geometry::{Draw, Glyph, HitAction, HitRegion, MathLayout, Rect};
pub use lines::{VerticalDirection, vertical_step, visual_lines};
pub use metrics::{
    ADVANCE, AXIS, BAR_INSET, BAR_THICKNESS, BIGOP_BODY_GAP, BIGOP_GAP, BIGOP_SCALE, CALL_GAP,
    CAP_HEIGHT, CARET_WIDTH, DELIM_PAD, EQ_SPACING, FRAC_GAP, FRAC_PAD_X, FRAC_SIDE, LIMIT_MIN,
    LIMIT_SCALE, LINE_GAP, OP_SPACING, ROOT_PAD, SCRIPT_MIN, SCRIPT_SCALE, SLOT_MIN_SCALE,
    SLOT_MIN_WIDTH, SUP_KERN, SUP_SHIFT_MIN, TEXT_ASCENT, TEXT_DESCENT,
};

use calc_application::{Notation, Span, TokenClass};

/// Lay out a notation tree at the root font size. Pure and deterministic: the same tree
/// always produces the same geometry, and the caret never influences any measurement.
#[must_use]
pub fn layout_notation(node: &Notation) -> MathLayout {
    let piece = natural::node_piece(node, 1.0).shifted(ROOT_PAD, ROOT_PAD);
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
    let piece = wrap::fit(wrap::node_piece_within(node, 1.0, budget), budget);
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
