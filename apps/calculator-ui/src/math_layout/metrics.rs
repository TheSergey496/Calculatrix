//! Font-relative metrics (em). One place to tune typography; no per-node CSS offsets.
//!
//! `1.0` equals `1em` of the surrounding math font. The renderer scales the whole layout through
//! CSS `font-size`, so every metric here is font-relative and works at every supported UI scale.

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
pub(super) const WRAP_EPS: f64 = 1e-9;
/// Tolerance for merging touching glyph boxes into one visual line (e.g. an exponent whose
/// bottom meets its base's top).
pub(super) const LINE_MERGE_EPS: f64 = 1e-6;
