//! Geometry regressions for the shared mathematical layout engine. These run without a DOM:
//! rendering, caret placement and hit-testing all consume `MathLayout`, so verifying the
//! geometry verifies the contract all three rely on.
//!
//! The tap-delivery section additionally verifies the editor's tap-target projection: the
//! hit-region tree rendered as transparent rects (parents first, children last, full-canvas
//! fallback first) must select exactly the action `hit_test` selects, and every symbol tap
//! must resolve — through the application layer — to the cursor immediately after that
//! symbol, inside its own structural region.

use crate::math_layout::{
    ADVANCE, AXIS, CAP_HEIGHT, Draw, Glyph, HitAction, HitRegion, LIMIT_SCALE, MathLayout,
    ROOT_PAD, Rect, SCRIPT_MIN, TEXT_ASCENT, TEXT_DESCENT, layout_notation,
};
use calc_application::{
    Cursor, EdgeSide, Span, TokenClass, cursor_after_symbol, editable_notation_at,
    insertion_positions, notation,
};

/// Regression corpus for the layout engine: every structured node kind (fraction, power, call,
/// summation/product, derivative, differential) plus the surrounding-operator cases that protect
/// fraction-end boundary ownership. All entries are hole-free, so the passive and editable
/// notations must produce identical geometry.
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
    assert!(
        layout.width.is_finite() && layout.width > 0.0,
        "width: {}",
        layout.width
    );
    assert!(
        layout.ascent.is_finite() && layout.ascent > 0.0,
        "ascent: {}",
        layout.ascent
    );
    assert!(
        layout.descent.is_finite() && layout.descent >= 0.0,
        "descent: {}",
        layout.descent
    );
    let height = layout.height();
    let slack = 0.02;
    for draw in &layout.draws {
        match draw {
            Draw::Glyph(g) => {
                let (top, bottom) = ink(g);
                let half = g.text.chars().count() as f64 * ADVANCE * g.size / 2.0;
                assert!(
                    top >= -slack && bottom <= height + slack,
                    "{g:?} exceeds height"
                );
                assert!(
                    g.x_center - half >= -slack && g.x_center + half <= layout.width + slack,
                    "{g:?} exceeds width"
                );
            }
            Draw::Bar(rect) | Draw::SlotOutline(rect) => {
                assert!(
                    rect.x >= -slack && rect.y >= -slack,
                    "{rect:?} negative origin"
                );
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
        assert!(
            caret.x >= -slack && caret.y >= -slack,
            "caret negative origin"
        );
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
    assert!(
        close(a.ascent, b.ascent),
        "ascent {} != {}",
        a.ascent,
        b.ascent
    );
    assert!(
        close(a.descent, b.descent),
        "descent {} != {}",
        a.descent,
        b.descent
    );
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
    assert!(
        exponent.baseline < base.baseline,
        "exponent must sit above the base baseline"
    );
    assert!(exponent.size < base.size, "exponent must be script-sized");
    // The exponent's bottom (descent line) meets the base's top (ascent line): fully above.
    let exponent_bottom = exponent.baseline + TEXT_DESCENT * exponent.size;
    let base_top = base.baseline - TEXT_ASCENT * base.size;
    assert!(
        close(exponent_bottom, base_top),
        "exponent bottom must meet base top"
    );
    assert!(
        layout.ascent > ROOT_PAD + TEXT_ASCENT + 0.2,
        "power must grow the ascent"
    );
    assert!(
        close(layout.descent, ROOT_PAD + TEXT_DESCENT),
        "power must not deepen the row"
    );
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
    assert_eq!(
        bars(&layout).len(),
        2,
        "both nested fractions must keep their bars"
    );
    assert!(
        glyph(&layout, "3").baseline < glyph(&layout, "1").baseline,
        "the inner exponent must sit above the inner base"
    );
    for g in glyphs(&layout) {
        assert!(
            g.size >= SCRIPT_MIN - 1e-9,
            "script shrank below the floor: {g:?}"
        );
    }
}

#[test]
fn fraction_parts_centre_around_the_bar() {
    let layout = layout_of("1/2");
    let bar = bars(&layout)[0];
    let num = glyph(&layout, "1");
    let den = glyph(&layout, "2");
    assert!(ink(num).1 < bar.y, "numerator must clear the bar");
    assert!(
        ink(den).0 > bar.y + bar.height,
        "denominator must clear the bar"
    );
    assert!(
        close(num.x_center, den.x_center),
        "parts must be centred on each other"
    );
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
    assert!(
        open.stretch > 1.5,
        "tall argument must stretch the delimiters"
    );
    assert!(close(open.stretch, close_glyph.stretch));
    let (top, bottom) = ink(open);
    assert!(
        bottom - top > 2.0,
        "delimiters must cover the fraction's height"
    );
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
                assert!(
                    ink(g).1 <= sym_top - 0.05,
                    "{text}: upper limit touches symbol: {g:?}"
                );
            } else if g.baseline > sym_bottom {
                assert!(
                    ink(g).0 >= sym_bottom + 0.05,
                    "{text}: lower limit touches symbol: {g:?}"
                );
            }
        }
    }
}

#[test]
fn bigop_long_bounds_widen_without_clipping() {
    let short = layout_of("sum(k,1,10,k)");
    let long = layout_of("sum(k,1,1000000,k)");
    assert_valid(&long);
    assert!(
        long.width > short.width,
        "long bounds must widen the scripts column"
    );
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
    assert!(
        nested.width > single.width,
        "the nested body must widen the expression"
    );
}

#[test]
fn empty_structures_keep_meaningful_geometry() {
    for (text, hole) in [("sin()", 4), ("2^", 2), ("5/", 2), ("sum(k,1,,)", 8)] {
        let layout = layout_at(text, &Cursor::at(hole));
        assert_valid(&layout);
        let outlines = outlines(&layout);
        let outline = outlines
            .first()
            .unwrap_or_else(|| panic!("{text}: no slot box"));
        assert!(
            outline.width >= 0.5 && outline.height >= 0.8,
            "{text}: degenerate slot"
        );
        let caret = layout
            .caret
            .unwrap_or_else(|| panic!("{text}: no caret in empty slot"));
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
                && p.edge
                    .as_ref()
                    .is_some_and(|e| e.side == EdgeSide::After && e.span == Span::new(0, 3))
        })
        .expect("fraction after-edge");
    let inside = layout_at(text, den_end).caret.expect("denominator caret");
    let outside = layout_at(text, after).caret.expect("parent caret");
    assert!(
        inside.y > outside.y,
        "denominator caret must sit lower than the parent caret"
    );
    assert!(
        inside.height < outside.height,
        "denominator caret must be sized to its own row"
    );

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
                && p.edge
                    .as_ref()
                    .is_some_and(|e| e.side == EdgeSide::After && e.span == Span::new(0, 3))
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
            assert_eq!(
                action,
                HitAction::AfterSymbol(span),
                "{text}: tap on {:?} misrouted",
                g.text
            );
        }
    }
}

#[test]
fn tapping_an_empty_slot_targets_its_insertion_offset() {
    let layout = layout_at("sin()", &Cursor::at(4));
    let outline = outlines(&layout)[0];
    let action = layout.hit_test(
        outline.x + outline.width / 2.0,
        outline.y + outline.height / 2.0,
    );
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
    assert!(matches!(
        far_right,
        HitAction::AfterSymbol(_) | HitAction::Offset(_)
    ));
}

#[test]
fn tall_structures_report_their_full_height() {
    let plain = layout_of("1+2");
    for text in ["2^((1+2)/(3+4))", "sum(k,1,10,(k+1)/(k+2))", "(1/2)/(3/4)"] {
        let layout = layout_of(text);
        assert!(
            layout.height() > plain.height(),
            "{text} must be taller than plain text"
        );
        assert_valid(&layout);
    }
}

// ---------------------------------------------------------------------------
// Tap delivery regressions: the editor makes every painted spanned glyph its own tap target
// and renders the hit-region tree as a fallback layer beneath. These tests verify — without a
// DOM — that the fallback projection selects exactly what `hit_test` selects, and that every
// symbol tap resolves to the cursor immediately AFTER the tapped symbol, inside its own
// structural region.
// ---------------------------------------------------------------------------

/// The eight expressions from the tap-placement regression report, plus the plain-number
/// repro from follow-up testing.
const TAP_CORPUS: &[&str] = &[
    "123456",
    "15 + 16",
    "1 + 1/2 + 1",
    "2^(5+3)",
    "2^(1/2)",
    "sin(2+3)",
    "sum(k,1,10,k^2)",
    "prod(k,1,4,k)",
    "2^(sin(1/2))",
];

/// Mirror of the editor's fallback projection (`expression_display::tap_targets`): the shared
/// hit-region tree in paint order, preceded by a full-canvas fallback carrying the root
/// action. Kept in lockstep with the component by the agreement test below.
fn tap_target_list(layout: &MathLayout) -> Vec<(Rect, HitAction)> {
    fn collect(region: &HitRegion, out: &mut Vec<(Rect, HitAction)>) {
        out.push((region.rect, region.action));
        for child in &region.children {
            collect(child, out);
        }
    }
    let mut out = vec![(
        Rect::at(0.0, 0.0, layout.width, layout.height()),
        layout.hit.action,
    )];
    collect(&layout.hit, &mut out);
    out
}

/// The action the platform delivers for a tap on the fallback layer: the last (topmost)
/// painted rect containing the point.
fn topmost(targets: &[(Rect, HitAction)], x: f64, y: f64) -> HitAction {
    let mut action = targets.first().expect("fallback target").1;
    for (rect, candidate) in targets {
        if rect.contains(x, y) {
            action = *candidate;
        }
    }
    action
}

/// What a tap at (x, y) resolves to using the rendered geometry.
fn rendered_tap(layout: &MathLayout, x: f64, y: f64) -> HitAction {
    topmost(&tap_target_list(layout), x, y)
}

/// The editor's exact resolution step: `AfterSymbol` through the application layer's
/// documented tap-after-target rule, `Offset` as a plain insertion position.
fn resolve_tap(text: &str, action: HitAction) -> Cursor {
    match action {
        HitAction::AfterSymbol(span) => cursor_after_symbol(text, span),
        HitAction::Offset(offset) => Cursor::at(offset),
    }
}

/// Tap the nth *drawn* occurrence of a glyph at its ink centre and resolve the cursor.
/// Draw order is the display-list order (e.g. a big operator draws its upper limit before
/// its lower row), so occurrences are counted the way the glyphs are actually painted.
fn tap_glyph(text: &str, glyph_text: &str, nth: usize) -> Cursor {
    let layout = layout_of(text);
    let target = glyphs(&layout)
        .into_iter()
        .filter(|g| g.text == glyph_text && g.span.is_some())
        .nth(nth)
        .unwrap_or_else(|| panic!("{text}: drawn glyph {glyph_text:?} #{nth} not found"));
    resolve_tap(
        text,
        rendered_tap(
            &layout,
            target.x_center,
            target.baseline - 0.2 * target.size,
        ),
    )
}

#[test]
fn rendered_tap_targets_reproduce_hit_test_everywhere() {
    for text in CORPUS.iter().chain(TAP_CORPUS.iter()) {
        let layout = layout_of(text);
        let targets = tap_target_list(&layout);
        let steps = 16;
        for ix in 0..=steps {
            for iy in 0..=steps {
                let x = layout.width * f64::from(ix) / f64::from(steps);
                let y = layout.height() * f64::from(iy) / f64::from(steps);
                assert_eq!(
                    topmost(&targets, x, y),
                    layout.hit_test(x, y),
                    "{text}: rendered targets diverge from hit_test at ({x}, {y})"
                );
            }
        }
        for g in glyphs(&layout) {
            let (x, y) = (g.x_center, g.baseline - 0.2 * g.size);
            assert_eq!(
                topmost(&targets, x, y),
                layout.hit_test(x, y),
                "{text}: rendered targets diverge on glyph {:?}",
                g.text
            );
        }
    }
}

#[test]
fn every_symbol_tap_lands_after_the_symbol_not_before_or_outside_it() {
    for text in TAP_CORPUS {
        let layout = layout_of(text);
        for g in glyphs(&layout) {
            let Some(span) = g.span else { continue };
            if g.class == Some(TokenClass::Function) {
                // Name taps enter the argument (documented rule); covered by dedicated tests.
                continue;
            }
            let action = rendered_tap(&layout, g.x_center, g.baseline - 0.2 * g.size);
            assert_eq!(
                action,
                HitAction::AfterSymbol(span),
                "{text}: tap on {:?} misrouted",
                g.text
            );
            let cursor = resolve_tap(text, action);
            assert_eq!(
                cursor.offset, span.end,
                "{text}: tap on {:?} was not placed after the symbol",
                g.text
            );
            assert!(
                cursor.edge.is_none(),
                "{text}: tap on {:?} escaped to a structure edge",
                g.text
            );
        }
    }
}

#[test]
fn symbol_taps_are_independent_of_the_current_caret_position() {
    for text in TAP_CORPUS {
        for position in insertion_positions(text) {
            let layout = layout_at(text, &position);
            for g in glyphs(&layout) {
                let Some(span) = g.span else { continue };
                if g.class == Some(TokenClass::Function) {
                    continue;
                }
                let action = rendered_tap(&layout, g.x_center, g.baseline - 0.2 * g.size);
                assert_eq!(
                    action,
                    HitAction::AfterSymbol(span),
                    "{text} with caret {position:?}: tap on {:?} misrouted",
                    g.text
                );
                let cursor = resolve_tap(text, action);
                assert_eq!(cursor.offset, span.end, "{text} with caret {position:?}");
                assert!(cursor.edge.is_none(), "{text} with caret {position:?}");
            }
        }
    }
}

#[test]
fn tap_each_digit_of_a_plain_number_lands_after_that_digit() {
    // Follow-up repro: pressing `4` must place the caret after `4`, not after `5`.
    let text = "123456";
    for (i, ch) in text.chars().enumerate() {
        let cursor = tap_glyph(text, &ch.to_string(), 0);
        assert_eq!(cursor, Cursor::at(i + 1), "tap on {ch:?} landed elsewhere");
        assert!(cursor.edge.is_none());
    }
}

#[test]
fn tap_in_plain_row_places_caret_immediately_after_the_symbol() {
    // The canonical example from the regression report: `15 + 16`.
    let text = "15 + 16";
    assert_eq!(tap_glyph(text, "1", 0), Cursor::at(1)); // 1|5 + 16
    assert_eq!(tap_glyph(text, "5", 0), Cursor::at(2)); // 15| + 16
    assert_eq!(tap_glyph(text, "+", 0), Cursor::at(4)); // 15 +| 16
    assert_eq!(tap_glyph(text, "1", 1), Cursor::at(6)); // 15 + 1|6
    assert_eq!(tap_glyph(text, "6", 0), Cursor::at(7)); // 15 + 16|
}

#[test]
fn tap_in_fraction_parts_stays_inside_the_part() {
    let text = "1 + 1/2 + 1";
    // Surrounding operands are ordinary stops.
    assert_eq!(tap_glyph(text, "1", 0), Cursor::at(1));
    assert_eq!(tap_glyph(text, "1", 2), Cursor::at(11));
    // Numerator '1' (second drawn '1'): its end is the slash offset, inside the numerator.
    assert_eq!(tap_glyph(text, "1", 1), Cursor::at(5));
    // Denominator '2': end of the denominator — NOT the fraction's after-edge, which shares
    // the offset but is a different structural identity.
    let den = tap_glyph(text, "2", 0);
    assert_eq!(den, Cursor::at(7));
    assert_ne!(den, Cursor::edge(Span::new(4, 7), EdgeSide::After));
    // The operator after the fraction lands after itself, outside the fraction.
    assert_eq!(tap_glyph(text, "+", 1), Cursor::at(9));
}

#[test]
fn tap_in_exponent_stays_inside_the_exponent() {
    let text = "2^(5+3)";
    assert_eq!(tap_glyph(text, "2", 0), Cursor::at(1)); // base
    assert_eq!(tap_glyph(text, "5", 0), Cursor::at(4));
    assert_eq!(tap_glyph(text, "+", 0), Cursor::at(5));
    let last = tap_glyph(text, "3", 0);
    assert_eq!(last, Cursor::at(6)); // exponent end, interior
    assert_ne!(last, Cursor::edge(Span::new(0, 7), EdgeSide::After)); // not after the power
}

#[test]
fn tap_in_fraction_inside_exponent_stays_inside_the_denominator() {
    let text = "2^(1/2)";
    assert_eq!(tap_glyph(text, "2", 0), Cursor::at(1)); // base
    assert_eq!(tap_glyph(text, "1", 0), Cursor::at(4)); // numerator end (the slash)
    let den = tap_glyph(text, "2", 1);
    assert_eq!(den, Cursor::at(6)); // denominator end, inside the exponent
    // The inner fraction's span excludes the grouping parens: (3,6). Its after-edge shares
    // offset 6 with the denominator end but is a different structural identity.
    assert_ne!(den, Cursor::edge(Span::new(3, 6), EdgeSide::After)); // fraction after-edge
    assert_ne!(den, Cursor::edge(Span::new(0, 7), EdgeSide::After)); // power after-edge
}

#[test]
fn tap_in_function_argument_stays_inside_the_argument() {
    let text = "sin(2+3)";
    assert_eq!(tap_glyph(text, "2", 0), Cursor::at(5));
    assert_eq!(tap_glyph(text, "+", 0), Cursor::at(6));
    let last = tap_glyph(text, "3", 0);
    assert_eq!(last, Cursor::at(7)); // argument end, interior
    assert_ne!(last, Cursor::edge(Span::new(0, 8), EdgeSide::After)); // not after the call
    // Tapping the name enters the argument (documented rule): the first stop inside it.
    assert_eq!(tap_glyph(text, "sin", 0), Cursor::at(4));
}

#[test]
fn tap_in_summation_body_stays_inside_the_body() {
    let text = "sum(k,1,10,k^2)";
    // Bounds keep their own interior stops. Draw order paints the upper limit first, so the
    // lower bound's '1' is the second drawn '1'.
    assert_eq!(tap_glyph(text, "k", 0), Cursor::at(5)); // bound index
    assert_eq!(tap_glyph(text, "1", 1), Cursor::at(7)); // lower bound
    assert_eq!(tap_glyph(text, "0", 0), Cursor::at(10)); // upper bound end
    // Body base 'k' (second drawn k) and the body's exponent.
    let body = tap_glyph(text, "k", 1);
    assert_eq!(body, Cursor::at(12));
    assert!(body.edge.is_none(), "body tap escaped the body");
    let exp = tap_glyph(text, "2", 0);
    assert_eq!(exp, Cursor::at(14)); // inside the body's exponent
    assert_ne!(exp, Cursor::edge(Span::new(11, 14), EdgeSide::After)); // body power after-edge
    assert_ne!(exp, Cursor::edge(Span::new(0, 15), EdgeSide::After)); // sum after-edge
}

#[test]
fn tap_in_product_body_stays_inside_the_body() {
    let text = "prod(k,1,4,k)";
    assert_eq!(tap_glyph(text, "k", 0), Cursor::at(6)); // bound index
    assert_eq!(tap_glyph(text, "1", 0), Cursor::at(8)); // lower bound
    assert_eq!(tap_glyph(text, "4", 0), Cursor::at(10)); // upper bound
    let body = tap_glyph(text, "k", 1);
    assert_eq!(body, Cursor::at(12));
    assert!(body.edge.is_none(), "body tap escaped the body");
    assert_ne!(body, Cursor::edge(Span::new(0, 13), EdgeSide::After)); // not after the product
}

#[test]
fn tap_in_deeply_nested_fraction_stays_inside_the_denominator() {
    // A fraction inside a function argument inside an exponent: three structural levels.
    // Source offsets: 2@0 ^@1 (@2 s@3 i@4 n@5 (@6 1@7 /@8 2@9 )@10 )@11.
    // The inner fraction's span excludes its grouping parens: (7,10); the call is (3,11);
    // the power is (0,12).
    let text = "2^(sin(1/2))";
    assert_eq!(tap_glyph(text, "2", 0), Cursor::at(1)); // power base
    assert_eq!(tap_glyph(text, "1", 0), Cursor::at(8)); // numerator end
    let den = tap_glyph(text, "2", 1);
    assert_eq!(den, Cursor::at(10)); // denominator end, three levels deep
    assert!(den.edge.is_none(), "deep tap escaped to a structure edge");
    assert_ne!(den, Cursor::edge(Span::new(7, 10), EdgeSide::After)); // fraction after-edge
    assert_ne!(den, Cursor::edge(Span::new(3, 11), EdgeSide::After)); // call after-edge
    assert_ne!(den, Cursor::edge(Span::new(0, 12), EdgeSide::After)); // power after-edge
    // The name enters its argument: the argument's first insertion stop, which is the inner
    // fraction's before-edge at offset 7 — never a position outside the call.
    assert_eq!(
        tap_glyph(text, "sin", 0),
        Cursor::edge(Span::new(7, 10), EdgeSide::Before)
    );
}
