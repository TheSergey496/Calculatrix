//! Geometry regressions for the shared mathematical layout engine. These run without a DOM:
//! rendering, caret placement and hit-testing all consume `MathLayout`, so verifying the
//! geometry verifies the contract all three rely on.

use crate::math_layout::{
    ADVANCE, AXIS, CAP_HEIGHT, LIMIT_SCALE, ROOT_PAD, SCRIPT_MIN, TEXT_ASCENT, TEXT_DESCENT,
    Draw, Glyph, HitAction, MathLayout, layout_notation,
};
use calc_application::{
    Cursor, EdgeSide, Span, editable_notation_at, insertion_positions, notation,
};

/// Every structure named in the overhaul request, plus the surrounding-operator cases from
/// the earlier cursor-fix corpus. All are hole-free so the passive and editable notations
/// must produce identical geometry.
const CORPUS: &[&str] = &[
    "12 + 34 * 56",
    "2^3",
    "2^(5+3)",
    "2^(1/2)",
    "2^(sin(pi))",
    "2^((1/2)^(3/4))",
    "(1+2)^(3+4)",
    "1/2",
    "(1+2)/(3+4)",
    "(1/2)/(3/4)",
    "2^((1+2)/(3+4))",
    "sin((1+2)/(3+4))",
    "sum(k,1,10,k)",
    "sum(k,1,10,k^2+1)",
    "sum(k,1,10,(k+1)/(k+2))",
    "sum(k,1,3,sum(j,1,k,k*j))",
    "prod(k,1,4,k/(k+1))",
    "prod(k,1,10,k^2)",
    "sin(x)",
    "sin(x+1)",
    "sin(2^(1/2))",
    "sin(cos(x))",
    "1 + 1/2 + 1",
    "2^(1/2) + 1",
    "sin(1/2) + 1",
    "sum(k,1,10,1/2) + 1",
];

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn layout_of(text: &str) -> MathLayout {
    layout_notation(&notation(text))
}

fn layout_at(text: &str, caret: &Cursor) -> MathLayout {
    layout_notation(&editable_notation_at(text, caret))
}

fn glyphs(layout: &MathLayout) -> Vec<&Glyph> {
    layout
        .draws
        .iter()
        .filter_map(|draw| match draw {
            Draw::Glyph(glyph) => Some(glyph),
            _ => None,
        })
        .collect()
}

fn glyph<'a>(layout: &'a MathLayout, text: &str) -> &'a Glyph {
    glyphs(layout)
        .into_iter()
        .find(|g| g.text == text)
        .unwrap_or_else(|| panic!("glyph {text:?} not found"))
}

fn bars(layout: &MathLayout) -> Vec<&crate::math_layout::Rect> {
    layout
        .draws
        .iter()
        .filter_map(|draw| match draw {
            Draw::Bar(rect) => Some(rect),
            _ => None,
        })
        .collect()
}

fn outlines(layout: &MathLayout) -> Vec<&crate::math_layout::Rect> {
    layout
        .draws
        .iter()
        .filter_map(|draw| match draw {
            Draw::SlotOutline(rect) => Some(rect),
            _ => None,
        })
        .collect()
}

/// Approximate ink extents (top, bottom) of a glyph, matching the engine's metrics.
fn ink(g: &Glyph) -> (f64, f64) {
    if g.text == "\u{2211}" || g.text == "\u{220f}" {
        (g.baseline - CAP_HEIGHT * g.size * g.stretch, g.baseline)
    } else {
        (
            g.baseline - TEXT_ASCENT * g.size * g.stretch,
            g.baseline + TEXT_DESCENT * g.size * g.stretch,
        )
    }
}

fn assert_valid(layout: &MathLayout) {
    assert!(layout.width.is_finite() && layout.width > 0.0, "width: {}", layout.width);
    assert!(layout.ascent.is_finite() && layout.ascent > 0.0, "ascent: {}", layout.ascent);
    assert!(layout.descent.is_finite() && layout.descent >= 0.0, "descent: {}", layout.descent);
    let height = layout.height();
    let slack = 0.02;
    for draw in &layout.draws {
        match draw {
            Draw::Glyph(g) => {
                let (top, bottom) = ink(g);
                let half = g.text.chars().count() as f64 * ADVANCE * g.size / 2.0;
                assert!(top >= -slack && bottom <= height + slack, "{g:?} exceeds height");
                assert!(
                    g.x_center - half >= -slack && g.x_center + half <= layout.width + slack,
                    "{g:?} exceeds width"
                );
            }
            Draw::Bar(rect) | Draw::SlotOutline(rect) => {
                assert!(rect.x >= -slack && rect.y >= -slack, "{rect:?} negative origin");
                assert!(
                    rect.x + rect.width <= layout.width + slack
                        && rect.y + rect.height <= height + slack,
                    "{rect:?} exceeds bounds"
                );
                assert!(rect.width > 0.0 && rect.height > 0.0, "{rect:?} degenerate");
            }
        }
    }
    if let Some(caret) = layout.caret {
        assert!(caret.width > 0.0 && caret.height > 0.0, "degenerate caret");
        assert!(caret.x >= -slack && caret.y >= -slack, "caret negative origin");
        assert!(
            caret.x + caret.width <= layout.width + slack
                && caret.y + caret.height <= height + slack,
            "caret exceeds bounds"
        );
    }
}

fn assert_rect_close(a: &crate::math_layout::Rect, b: &crate::math_layout::Rect) {
    assert!(
        close(a.x, b.x) && close(a.y, b.y) && close(a.width, b.width) && close(a.height, b.height),
        "{a:?} != {b:?}"
    );
}

fn assert_layout_eq(a: &MathLayout, b: &MathLayout) {
    assert!(close(a.width, b.width), "width {} != {}", a.width, b.width);
    assert!(close(a.ascent, b.ascent), "ascent {} != {}", a.ascent, b.ascent);
    assert!(close(a.descent, b.descent), "descent {} != {}", a.descent, b.descent);
    assert_eq!(a.draws.len(), b.draws.len(), "display list length changed");
    for (left, right) in a.draws.iter().zip(&b.draws) {
        match (left, right) {
            (Draw::Glyph(x), Draw::Glyph(y)) => {
                assert_eq!(x.text, y.text);
                assert_eq!(x.class, y.class);
                assert_eq!(x.span, y.span);
                assert!(
                    close(x.x_center, y.x_center)
                        && close(x.baseline, y.baseline)
                        && close(x.size, y.size)
                        && close(x.stretch, y.stretch),
                    "{x:?} != {y:?}"
                );
            }
            (Draw::Bar(x), Draw::Bar(y)) | (Draw::SlotOutline(x), Draw::SlotOutline(y)) => {
                assert_rect_close(x, y);
            }
            _ => panic!("display list shape changed: {left:?} vs {right:?}"),
        }
    }
}

#[test]
fn every_structure_reports_valid_geometry() {
    for text in CORPUS {
        assert_valid(&layout_of(text));
    }
}

#[test]
fn plain_symbols_share_one_baseline() {
    let layout = layout_of("12 + 34 * 56");
    let baseline = layout.baseline();
    for g in glyphs(&layout) {
        assert!(close(g.baseline, baseline), "{g:?} off the shared baseline");
        assert!(close(g.stretch, 1.0));
    }
    assert!(close(layout.ascent, ROOT_PAD + TEXT_ASCENT));
    assert!(close(layout.descent, ROOT_PAD + TEXT_DESCENT));
}

#[test]
fn cursor_movement_never_changes_layout() {
    for text in CORPUS {
        let base = layout_of(text);
        for position in insertion_positions(text) {
            let moved = layout_at(text, &position);
            assert_layout_eq(&base, &moved);
            assert!(moved.caret.is_some(), "{text}: no caret at {position:?}");
        }
    }
}

#[test]
fn exponent_rises_above_its_base() {
    let layout = layout_of("2^3");
    let base = glyph(&layout, "2");
    let exponent = glyph(&layout, "3");
    assert!(exponent.baseline < base.baseline, "exponent must sit above the base baseline");
    assert!(exponent.size < base.size, "exponent must be script-sized");
    // The exponent's bottom (descent line) meets the base's top (ascent line): fully above.
    let exponent_bottom = exponent.baseline + TEXT_DESCENT * exponent.size;
    let base_top = base.baseline - TEXT_ASCENT * base.size;
    assert!(close(exponent_bottom, base_top), "exponent bottom must meet base top");
    assert!(layout.ascent > ROOT_PAD + TEXT_ASCENT + 0.2, "power must grow the ascent");
    assert!(close(layout.descent, ROOT_PAD + TEXT_DESCENT), "power must not deepen the row");
}

#[test]
fn exponent_with_operators_shares_its_own_baseline() {
    let layout = layout_of("2^(5+3)");
    let five = glyph(&layout, "5");
    let plus = glyph(&layout, "+");
    let three = glyph(&layout, "3");
    assert!(close(five.baseline, plus.baseline));
    assert!(close(plus.baseline, three.baseline));
    assert!(five.baseline < glyph(&layout, "2").baseline);
}

#[test]
fn nested_powers_stay_aligned_and_script_sizes_have_a_floor() {
    let layout = layout_of("2^((1/2)^(3/4))");
    assert_valid(&layout);
    assert_eq!(bars(&layout).len(), 2, "both nested fractions must keep their bars");
    assert!(
        glyph(&layout, "3").baseline < glyph(&layout, "1").baseline,
        "the inner exponent must sit above the inner base"
    );
    for g in glyphs(&layout) {
        assert!(g.size >= SCRIPT_MIN - 1e-9, "script shrank below the floor: {g:?}");
    }
}

#[test]
fn fraction_parts_centre_around_the_bar() {
    let layout = layout_of("1/2");
    let bar = bars(&layout)[0];
    let num = glyph(&layout, "1");
    let den = glyph(&layout, "2");
    assert!(ink(num).1 < bar.y, "numerator must clear the bar");
    assert!(ink(den).0 > bar.y + bar.height, "denominator must clear the bar");
    assert!(close(num.x_center, den.x_center), "parts must be centred on each other");
    assert!(bar.width >= ADVANCE, "bar must span at least the content");
    assert!(close(bar.height, crate::math_layout::BAR_THICKNESS));
}

#[test]
fn towering_fractions_grow_recursively() {
    let single = layout_of("1/2");
    let tower = layout_of("(1/2)/(3/4)");
    assert_valid(&tower);
    assert!(
        tower.height() > 1.9 * single.height(),
        "nested fractions must contribute their full height"
    );
    assert_eq!(bars(&tower).len(), 3);
}

#[test]
fn fraction_inside_exponent_keeps_a_stable_bar() {
    let text = "2^((1+2)/(3+4))";
    let base = layout_of(text);
    let bar = *bars(&base)[0];
    for position in insertion_positions(text) {
        let moved = layout_at(text, &position);
        assert_rect_close(&bar, bars(&moved)[0]);
    }
}

#[test]
fn function_name_and_argument_share_a_baseline() {
    let layout = layout_of("sin(x+1)");
    let name = glyph(&layout, "sin");
    assert!(close(name.baseline, glyph(&layout, "x").baseline));
    assert!(close(name.baseline, glyph(&layout, "1").baseline));
    assert!(close(name.baseline, layout.baseline()));
}

#[test]
fn function_parens_fit_their_arguments_real_height() {
    let tall = layout_of("sin((1+2)/(3+4))");
    let open = glyph(&tall, "(");
    let close_glyph = glyph(&tall, ")");
    assert!(open.stretch > 1.5, "tall argument must stretch the delimiters");
    assert!(close(open.stretch, close_glyph.stretch));
    let (top, bottom) = ink(open);
    assert!(bottom - top > 2.0, "delimiters must cover the fraction's height");
    let plain = layout_of("sin(x)");
    assert!(close(glyph(&plain, "(").stretch, 1.0));
}

#[test]
fn bigop_symbol_centres_on_the_math_axis() {
    let layout = layout_of("sum(k,1,10,k)");
    let symbol = glyph(&layout, "\u{2211}");
    let (top, bottom) = ink(symbol);
    assert!(close((top + bottom) / 2.0, layout.baseline() - AXIS));
}

#[test]
fn bigop_limits_never_overlap_the_symbol() {
    for text in ["sum(k,1,10,k^2+1)", "prod(k,1,10,(k+1)/(k+2))"] {
        let layout = layout_of(text);
        let symbol = glyphs(&layout)
            .into_iter()
            .find(|g| g.text == "\u{2211}" || g.text == "\u{220f}")
            .expect("big operator symbol");
        let (sym_top, sym_bottom) = ink(symbol);
        for g in glyphs(&layout) {
            // Only limit-scale glyphs are bounds; body content (full size, to the right) can
            // legitimately extend below the symbol (e.g. a fraction denominator).
            if !close(g.size, LIMIT_SCALE) {
                continue;
            }
            if g.baseline < sym_top {
                assert!(ink(g).1 <= sym_top - 0.05, "{text}: upper limit touches symbol: {g:?}");
            } else if g.baseline > sym_bottom {
                assert!(ink(g).0 >= sym_bottom + 0.05, "{text}: lower limit touches symbol: {g:?}");
            }
        }
    }
}

#[test]
fn bigop_long_bounds_widen_without_clipping() {
    let short = layout_of("sum(k,1,10,k)");
    let long = layout_of("sum(k,1,1000000,k)");
    assert_valid(&long);
    assert!(long.width > short.width, "long bounds must widen the scripts column");
}

#[test]
fn bigop_body_sits_on_the_parent_baseline() {
    let layout = layout_of("sum(k,1,10,k)");
    let body = glyphs(&layout)
        .into_iter()
        .filter(|g| g.text == "k")
        .max_by(|a, b| a.x_center.total_cmp(&b.x_center))
        .expect("body index reference");
    assert!(close(body.baseline, layout.baseline()));
}

#[test]
fn nested_bigops_do_not_lose_height_and_grow_in_width() {
    let single = layout_of("sum(k,1,3,k)");
    let nested = layout_of("sum(k,1,3,sum(j,1,k,k*j))");
    assert_valid(&nested);
    // A sum in a body is display-style (same size), so height is preserved, not increased.
    assert!(
        nested.height() + 1e-9 >= single.height(),
        "nesting must not lose height"
    );
    assert!(nested.width > single.width, "the nested body must widen the expression");
}

#[test]
fn empty_structures_keep_meaningful_geometry() {
    for (text, hole) in [("sin()", 4), ("2^", 2), ("5/", 2), ("sum(k,1,,)", 8)] {
        let layout = layout_at(text, &Cursor::at(hole));
        assert_valid(&layout);
        let outlines = outlines(&layout);
        let outline = outlines.first().unwrap_or_else(|| panic!("{text}: no slot box"));
        assert!(outline.width >= 0.5 && outline.height >= 0.8, "{text}: degenerate slot");
        let caret = layout.caret.unwrap_or_else(|| panic!("{text}: no caret in empty slot"));
        assert!(caret.height >= 0.8, "{text}: caret too small for its slot");
    }
}

#[test]
fn child_and_parent_carets_use_their_own_baselines() {
    // Denominator end (interior) vs after the whole fraction (parent edge): same offset,
    // different structural identity, different caret geometry.
    let text = "1/2+3";
    let positions = insertion_positions(text);
    let den_end = positions
        .iter()
        .find(|p| p.offset == 3 && p.edge.is_none())
        .expect("denominator end");
    let after = positions
        .iter()
        .find(|p| {
            p.offset == 3
                && p.edge.as_ref().is_some_and(|e| e.side == EdgeSide::After && e.span == Span::new(0, 3))
        })
        .expect("fraction after-edge");
    let inside = layout_at(text, den_end).caret.expect("denominator caret");
    let outside = layout_at(text, after).caret.expect("parent caret");
    assert!(inside.y > outside.y, "denominator caret must sit lower than the parent caret");
    assert!(inside.height < outside.height, "denominator caret must be sized to its own row");

    // Exponent end vs after the whole power.
    let text = "2^5";
    let positions = insertion_positions(text);
    let exp_end = positions
        .iter()
        .find(|p| p.offset == 3 && p.edge.is_none())
        .expect("exponent end");
    let after = positions
        .iter()
        .find(|p| {
            p.offset == 3
                && p.edge.as_ref().is_some_and(|e| e.side == EdgeSide::After && e.span == Span::new(0, 3))
        })
        .expect("power after-edge");
    let inside = layout_at(text, exp_end).caret.expect("exponent caret");
    let outside = layout_at(text, after).caret.expect("parent caret");
    assert!(
        inside.y + inside.height < outside.y + outside.height,
        "exponent caret must ride the exponent baseline"
    );
    assert!(inside.height < outside.height);
}

#[test]
fn caret_height_matches_its_editing_row() {
    let text = "1/2+3";
    let positions = insertion_positions(text);
    let after = positions
        .iter()
        .find(|p| p.offset == 3 && p.edge.is_some())
        .expect("fraction after-edge");
    let layout = layout_at(text, after);
    let caret = layout.caret.expect("caret");
    assert!(close(caret.height, layout.height() - 2.0 * ROOT_PAD));
    let den_end = positions
        .iter()
        .find(|p| p.offset == 3 && p.edge.is_none())
        .expect("denominator end");
    let inside = layout_at(text, den_end).caret.expect("caret");
    assert!(close(inside.height, TEXT_ASCENT + TEXT_DESCENT));
}

#[test]
fn hit_testing_consumes_the_rendered_geometry() {
    for text in ["sin(1/2)+x", "2^(5+3)", "sum(k,1,10,k^2)", "(1+2)/(3+4)"] {
        let layout = layout_of(text);
        for g in glyphs(&layout) {
            let Some(span) = g.span else { continue };
            let action = layout.hit_test(g.x_center, g.baseline - 0.2 * g.size);
            assert_eq!(action, HitAction::AfterSymbol(span), "{text}: tap on {:?} misrouted", g.text);
        }
    }
}

#[test]
fn tapping_an_empty_slot_targets_its_insertion_offset() {
    let layout = layout_at("sin()", &Cursor::at(4));
    let outline = outlines(&layout)[0];
    let action = layout.hit_test(outline.x + outline.width / 2.0, outline.y + outline.height / 2.0);
    assert_eq!(action, HitAction::Offset(4));
}

#[test]
fn hit_testing_is_total_over_the_canvas() {
    let layout = layout_of("2^(1/2)+3");
    let steps = 12;
    for ix in 0..=steps {
        for iy in 0..=steps {
            let x = layout.width * f64::from(ix) / f64::from(steps);
            let y = layout.height() * f64::from(iy) / f64::from(steps);
            let _ = layout.hit_test(x, y);
        }
    }
    let far_right = layout.hit_test(layout.width - 0.01, layout.height() / 2.0);
    assert!(matches!(far_right, HitAction::AfterSymbol(_) | HitAction::Offset(_)));
}

#[test]
fn tall_structures_report_their_full_height() {
    let plain = layout_of("1+2");
    for text in ["2^((1+2)/(3+4))", "sum(k,1,10,(k+1)/(k+2))", "(1/2)/(3/4)"] {
        let layout = layout_of(text);
        assert!(layout.height() > plain.height(), "{text} must be taller than plain text");
        assert_valid(&layout);
    }
}