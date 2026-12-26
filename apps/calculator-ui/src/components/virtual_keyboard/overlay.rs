//! Pure geometry for the grouped-key long-press overlay. No Dioxus imports, independently
//! testable. Coordinates are relative to the keyboard surface (the overlay is rendered inside
//! it), so clamping keeps the overlay on-screen without measuring the window.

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

/// A rectangle in surface-relative coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Computed overlay placement.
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

    /// The rectangle of option `index`, in surface-relative coordinates.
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

/// Lay out `count` options above the anchor (below if there is no room), clamped horizontally
/// inside the surface. Up to four options sit in one row; more wrap into rows of three.
#[must_use]
pub fn layout(anchor_x: f64, anchor_y: f64, surface: Bounds, count: usize) -> OverlayLayout {
    let count = count.max(1);
    let cols = if count <= 4 { count } else { 3 };
    let rows = count.div_ceil(cols);
    let width = cols as f64 * CELL + 2.0 * PAD;
    let height = rows as f64 * CELL + 2.0 * PAD;

    let mut left = anchor_x - width / 2.0;
    let max_left = (surface.w - width - 4.0).max(4.0);
    left = left.clamp(4.0, max_left);

    let mut top = anchor_y - height - GAP;
    if top < 4.0 {
        top = (anchor_y + GAP).min((surface.h - height - 4.0).max(4.0));
    }

    OverlayLayout {
        left,
        top,
        cols,
        rows,
        count,
    }
}

/// Which option (if any) contains the point, in surface-relative coordinates.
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
    use super::Bounds;
    use super::{CELL, PAD, hit_test, layout};

    fn surface() -> Bounds {
        Bounds {
            x: 0.0,
            y: 0.0,
            w: 400.0,
            h: 320.0,
        }
    }

    #[test]
    fn single_row_for_up_to_four_options() {
        let l = layout(200.0, 250.0, surface(), 4);
        assert_eq!(l.cols, 4);
        assert_eq!(l.rows, 1);
    }

    #[test]
    fn six_options_wrap_into_two_rows_of_three() {
        let l = layout(200.0, 250.0, surface(), 6);
        assert_eq!(l.cols, 3);
        assert_eq!(l.rows, 2);
    }

    #[test]
    fn overlay_is_clamped_inside_the_surface() {
        let l = layout(5.0, 250.0, surface(), 6);
        assert!(l.left >= 4.0);
        assert!(l.left + l.width() <= surface().w);
        let r = layout(395.0, 250.0, surface(), 4);
        assert!(r.left + r.width() <= surface().w);
    }

    #[test]
    fn overlay_flips_below_near_the_top() {
        let l = layout(200.0, 10.0, surface(), 3);
        assert!(l.top > 10.0);
    }

    #[test]
    fn hit_test_finds_the_right_cell() {
        let l = layout(200.0, 250.0, surface(), 6);
        let rect = l.option_rect(4);
        let cx = rect.x + CELL / 2.0;
        let cy = rect.y + CELL / 2.0;
        assert_eq!(hit_test(l, cx, cy), Some(4));
        assert_eq!(hit_test(l, l.left - 50.0, l.top - 50.0), None);
    }

    #[test]
    fn option_rects_tile_without_overlap() {
        let l = layout(200.0, 250.0, surface(), 6);
        let a = l.option_rect(0);
        let b = l.option_rect(1);
        assert!((b.x - (a.x + CELL)).abs() < f64::EPSILON);
        assert!(a.w >= 44.0 && a.h >= 44.0);
        let _ = PAD;
    }
}
