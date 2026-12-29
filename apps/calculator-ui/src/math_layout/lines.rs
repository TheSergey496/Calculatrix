//! Visual lines and vertical caret navigation, derived from the rendered hit geometry.
//!
//! Leaf hit regions are grouped into visual lines by vertical overlap; touching boxes merge
//! (an exponent whose bottom meets its base's top stays on the base's line), separated boxes
//! form distinct lines. Because this reads the same geometry the renderer and touch hit-testing
//! use, vertical caret movement always lands on a canonical position and agrees with what is
//! drawn.

use super::geometry::{HitAction, HitRegion, MathLayout, Rect};
use super::metrics::{LINE_MERGE_EPS, WRAP_EPS};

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
        left.0
            .y
            .total_cmp(&right.0.y)
            .then(left.0.x.total_cmp(&right.0.x))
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
        groups.push(LineGroup {
            band: rect,
            members: vec![(rect, action)],
        });
    }
    groups
}

/// The visual line bands of a layout, top to bottom, derived from the rendered geometry. A
/// single-line expression reports one band; a wrapped row reports one band per line.
#[must_use]
pub fn visual_lines(layout: &MathLayout) -> Vec<Rect> {
    line_groups(layout)
        .into_iter()
        .map(|group| group.band)
        .collect()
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
                    key.0
                        .total_cmp(&best_key.0)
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
