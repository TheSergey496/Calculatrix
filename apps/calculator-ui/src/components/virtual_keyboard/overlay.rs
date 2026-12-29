//! Pure geometry for the grouped-key long-press overlay. No Dioxus imports, independently
//! testable. Coordinates are viewport (client) coordinates: the overlay is rendered with
//! `position: fixed`, anchored to the actual button rectangle and clamped to the viewport, so
//! it is never clipped by the keyboard container and never lands off-screen.

/// How long the pointer must stay down before the overlay opens.
pub const HOLD_MS: u64 = 380;
/// Movement below this does not cancel a pending hold (finger jitter).
pub const MOVE_SLOP: f64 = 10.0;
/// Edge length of one option cell (comfortable touch target).
pub const CELL: f64 = 56.0;
/// Padding around the option grid.
pub const PAD: f64 = 6.0;
/// Gap between the key and the overlay.
pub const GAP: f64 = 10.0;
/// Minimum margin kept between the overlay and the viewport edge.
pub const MARGIN: f64 = 4.0;

/// A rectangle in client (viewport) coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Computed overlay placement (client coordinates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayLayout {
    pub left: f64,
    pub top: f64,
    pub cols: usize,
    pub rows: usize,
    pub count: usize,
}

impl OverlayLayout {
    #[must_use]
    pub fn width(self) -> f64 {
        self.cols as f64 * CELL + 2.0 * PAD
    }

    #[must_use]
    pub fn height(self) -> f64 {
        self.rows as f64 * CELL + 2.0 * PAD
    }

    /// The rectangle of option `index`, in client coordinates.
    #[must_use]
    pub fn option_rect(self, index: usize) -> Bounds {
        let col = index % self.cols;
        let row = index / self.cols;
        Bounds {
            x: self.left + PAD + col as f64 * CELL,
            y: self.top + PAD + row as f64 * CELL,
            w: CELL,
            h: CELL,
        }
    }
}

/// Lay out `count` options anchored to `button`, preferring directly above it and flipping
/// below when there is no room. The overlay is centred on the button horizontally, then both
/// axes are clamped inside `viewport`. Up to four options sit in one row; more wrap into rows
/// of three.
#[must_use]
pub fn layout(button: Bounds, viewport: Bounds, count: usize) -> OverlayLayout {
    let count = count.max(1);
    let cols = if count <= 4 { count } else { 3 };
    let rows = count.div_ceil(cols);
    let width = cols as f64 * CELL + 2.0 * PAD;
    let height = rows as f64 * CELL + 2.0 * PAD;

    let min_left = viewport.x + MARGIN;
    let max_left = (viewport.x + viewport.w - width - MARGIN).max(min_left);
    let left = (button.x + button.w / 2.0 - width / 2.0).clamp(min_left, max_left);

    let min_top = viewport.y + MARGIN;
    let max_top = (viewport.y + viewport.h - height - MARGIN).max(min_top);
    let mut top = button.y - height - GAP;
    if top < min_top {
        top = button.y + button.h + GAP;
    }
    let top = top.clamp(min_top, max_top);

    OverlayLayout {
        left,
        top,
        cols,
        rows,
        count,
    }
}

/// Which option (if any) contains the point, in client coordinates.
#[must_use]
pub fn hit_test(layout: OverlayLayout, x: f64, y: f64) -> Option<usize> {
    for index in 0..layout.count {
        let rect = layout.option_rect(index);
        if x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h {
            return Some(index);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Bounds, CELL, GAP, MARGIN, hit_test, layout};

    fn viewport() -> Bounds {
        Bounds {
            x: 0.0,
            y: 0.0,
            w: 400.0,
            h: 800.0,
        }
    }

    fn button(x: f64, y: f64) -> Bounds {
        Bounds {
            x,
            y,
            w: 64.0,
            h: 56.0,
        }
    }

    #[test]
    fn single_row_for_up_to_four_options() {
        let l = layout(button(168.0, 600.0), viewport(), 4);
        assert_eq!(l.cols, 4);
        assert_eq!(l.rows, 1);
    }

    #[test]
    fn six_options_wrap_into_two_rows_of_three() {
        let l = layout(button(168.0, 600.0), viewport(), 6);
        assert_eq!(l.cols, 3);
        assert_eq!(l.rows, 2);
    }

    #[test]
    fn overlay_is_centred_on_the_button_and_preferred_above() {
        let b = button(168.0, 600.0);
        let l = layout(b, viewport(), 4);
        let centre = b.x + b.w / 2.0;
        assert!((l.left + l.width() / 2.0 - centre).abs() < 1e-9);
        assert!(l.top + l.height() <= b.y - GAP + 1e-9);
    }

    #[test]
    fn overlay_is_clamped_horizontally_inside_the_viewport() {
        let l = layout(button(-20.0, 600.0), viewport(), 6);
        assert!(l.left >= MARGIN);
        assert!(l.left + l.width() <= viewport().w - MARGIN + 1e-9);
        let r = layout(button(380.0, 600.0), viewport(), 4);
        assert!(r.left + r.width() <= viewport().w - MARGIN + 1e-9);
    }

    #[test]
    fn overlay_flips_below_near_the_top() {
        let b = button(168.0, 8.0);
        let l = layout(b, viewport(), 3);
        assert!(l.top >= b.y + b.h + GAP - 1e-9);
    }

    #[test]
    fn overlay_stays_inside_the_viewport_vertically() {
        // A tall overlay near the bottom must not extend past the viewport.
        let l = layout(button(168.0, 760.0), viewport(), 6);
        assert!(l.top >= MARGIN);
        assert!(l.top + l.height() <= viewport().h - MARGIN + 1e-9);
    }

    #[test]
    fn hit_test_finds_the_right_cell() {
        let l = layout(button(168.0, 600.0), viewport(), 6);
        let rect = l.option_rect(4);
        let cx = rect.x + CELL / 2.0;
        let cy = rect.y + CELL / 2.0;
        assert_eq!(hit_test(l, cx, cy), Some(4));
        assert_eq!(hit_test(l, l.left - 50.0, l.top - 50.0), None);
    }

    #[test]
    fn option_rects_tile_without_overlap() {
        let l = layout(button(168.0, 600.0), viewport(), 6);
        let a = l.option_rect(0);
        let b = l.option_rect(1);
        assert!((b.x - (a.x + CELL)).abs() < f64::EPSILON);
        assert!(a.w >= 44.0 && a.h >= 44.0);
    }
}
