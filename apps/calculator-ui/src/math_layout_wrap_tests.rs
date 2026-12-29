//! Geometry regressions for width-constrained mathematical wrapping. These run without a DOM:
//! rendering, caret placement and touch hit-testing all consume `MathLayout`, so verifying the
//! bounded geometry verifies the contract all three rely on.
//!
//! Coverage: short expressions fit one line unchanged; long expressions wrap to multiple lines
//! and adapt to the available width; operators sit at line boundaries; parenthesized expressions
//! wrap; a long fraction keeps one bar while numerator and denominator wrap independently;
//! nested fractions wrap recursively; a long exponent wraps while staying attached to its base
//! (and a long base wraps with its exponent attached); function arguments wrap inside their
//! delimiters; summation/product bodies wrap with limits attached; nested big operators and
//! comma/juxtaposition sequences wrap recursively; and the caret visits every wrapped line.
//! Matrix notation is not yet implemented on `wip`; the recursive engine covers the multi-item
//! structures that exist today and will cover matrices when they are added.

use crate::math_layout::{
    ADVANCE, CAP_HEIGHT, Draw, Glyph, HitAction, HitRegion, LIMIT_SCALE, MathLayout, Rect,
    TEXT_ASCENT, TEXT_DESCENT, VerticalDirection, layout_notation, layout_notation_within,
    vertical_step, visual_lines,
};
use calc_application::{
    Cursor, InputBuffer, Outcome, Precision, TokenClass, cursor_after_symbol, editable_notation_at,
    evaluate, insertion_positions, notation,
};
use std::collections::HashSet;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn wrap(text: &str, width: f64) -> MathLayout {
    layout_notation_within(&notation(text), width)
}

fn wrap_at(text: &str, caret: &Cursor, width: f64) -> MathLayout {
    layout_notation_within(&editable_notation_at(text, caret), width)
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

fn bars(layout: &MathLayout) -> Vec<&Rect> {
    layout
        .draws
        .iter()
        .filter_map(|draw| match draw {
            Draw::Bar(rect) => Some(rect),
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

fn assert_rect_close(a: &Rect, b: &Rect) {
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

/// Mirror of the editor's fallback projection (`expression_display::tap_targets`).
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

/// The action the platform delivers for a tap on the fallback layer: the topmost painted rect
/// containing the point.
fn topmost(targets: &[(Rect, HitAction)], x: f64, y: f64) -> HitAction {
    let mut action = targets.first().expect("fallback target").1;
    for (rect, candidate) in targets {
        if rect.contains(x, y) {
            action = *candidate;
        }
    }
    action
}

fn line_index(layout: &MathLayout, y: f64) -> usize {
    let bands = visual_lines(layout);
    for (index, band) in bands.iter().enumerate() {
        if y >= band.y - 0.01 && y <= band.y + band.height + 0.01 {
            return index;
        }
    }
    bands
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (a.y + a.height / 2.0 - y).abs();
            let db = (b.y + b.height / 2.0 - y).abs();
            da.total_cmp(&db)
        })
        .map(|(index, _)| index)
        .unwrap_or(0)
}

fn glyphs_in_band<'a>(layout: &'a MathLayout, band: &Rect) -> Vec<&'a Glyph> {
    glyphs(layout)
        .into_iter()
        .filter(|g| g.baseline >= band.y - 0.01 && g.baseline <= band.y + band.height + 0.01)
        .collect()
}

fn spread(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - values.iter().copied().fold(f64::INFINITY, f64::min)
}

const LONG_ARITHMETIC: &str = "123 + 456 * 789 - 1234 / 5678 + 90";

// 1 -------------------------------------------------------------------------
#[test]
fn short_expressions_fit_one_line_unchanged() {
    for text in ["1+2", "12 + 34 * 56", "1/2", "2^3", "sin(x)"] {
        let bounded = wrap(text, 40.0);
        assert_layout_eq(&bounded, &layout_notation(&notation(text)));
        assert!(bounded.width <= 40.0);
    }
    assert_eq!(visual_lines(&wrap("12 + 34 * 56", 40.0)).len(), 1);
}

// 2 -------------------------------------------------------------------------
#[test]
fn long_expressions_wrap_to_multiple_lines() {
    let layout = wrap(LONG_ARITHMETIC, 12.0);
    assert!(layout.width <= 12.0 + 1e-9);
    assert!(visual_lines(&layout).len() >= 2);
    assert_valid(&layout);
    assert!(layout.height() > layout_notation(&notation(LONG_ARITHMETIC)).height());
}

// 3 -------------------------------------------------------------------------
#[test]
fn wrapping_adapts_to_available_width() {
    let counts: Vec<usize> = [8.0, 12.0, 20.0, 40.0]
        .iter()
        .map(|&width| {
            let layout = wrap(LONG_ARITHMETIC, width);
            assert!(layout.width <= width + 1e-9);
            visual_lines(&layout).len()
        })
        .collect();
    assert!(counts[0] >= counts[1] && counts[1] >= counts[2] && counts[2] >= counts[3]);
    assert_eq!(counts[3], 1);
    assert!(counts[0] >= 2);
}

// 4 -------------------------------------------------------------------------
#[test]
fn operators_sit_at_line_boundaries() {
    let layout = wrap(LONG_ARITHMETIC, 12.0);
    let bands = visual_lines(&layout);
    assert!(bands.len() >= 2);
    for pair in bands.windows(2) {
        let prev = glyphs_in_band(&layout, &pair[0]);
        let next = glyphs_in_band(&layout, &pair[1]);
        if prev.is_empty() || next.is_empty() {
            continue;
        }
        let prev_last = prev
            .iter()
            .max_by(|a, b| a.x_center.total_cmp(&b.x_center))
            .unwrap();
        let next_first = next
            .iter()
            .min_by(|a, b| a.x_center.total_cmp(&b.x_center))
            .unwrap();
        assert!(
            prev_last.class == Some(TokenClass::Operator)
                || next_first.class == Some(TokenClass::Operator),
            "line boundary without an operator: {:?} -> {:?}",
            prev_last.text,
            next_first.text
        );
    }
}

// 5 -------------------------------------------------------------------------
#[test]
fn parenthesized_expressions_wrap() {
    let text = "(123 + 456) * (789 + 1234)";
    let layout = wrap(text, 10.0);
    assert_valid(&layout);
    assert!(layout.width <= 10.0 + 1e-9);
    assert!(visual_lines(&layout).len() >= 2);
    assert!(glyphs(&layout).iter().any(|g| g.text == "("));
    assert!(glyphs(&layout).iter().any(|g| g.text == ")"));
    let targets = tap_target_list(&layout);
    for g in glyphs(&layout) {
        let Some(span) = g.span else { continue };
        assert_eq!(
            topmost(&targets, g.x_center, g.baseline - 0.2 * g.size),
            HitAction::AfterSymbol(span),
            "tap on {:?} misrouted",
            g.text
        );
    }
}

// 6 -------------------------------------------------------------------------
#[test]
fn long_fraction_wraps_numerator_above_one_bar() {
    let text = "(123+456+789)/(12+34)";
    let layout = wrap(text, 8.0);
    assert_valid(&layout);
    assert!(layout.width <= 8.0 + 1e-9);
    assert_eq!(bars(&layout).len(), 1);
    let bar = bars(&layout)[0];
    let mut above = Vec::new();
    let mut below = Vec::new();
    for g in glyphs(&layout) {
        let (top, bottom) = ink(g);
        if bottom < bar.y {
            above.push(g.baseline);
        } else if top > bar.y + bar.height {
            below.push(g.baseline);
        } else {
            panic!("glyph {:?} straddles the fraction bar", g.text);
        }
    }
    assert!(!above.is_empty() && !below.is_empty());
    assert!(
        spread(&above) > 0.5,
        "numerator must wrap to multiple lines"
    );
}

// 7 -------------------------------------------------------------------------
#[test]
fn long_numerator_and_denominator_wrap_independently() {
    let text = "(123+456+789+1234)/(987+654+321+1098)";
    let layout = wrap(text, 8.0);
    assert_valid(&layout);
    assert!(layout.width <= 8.0 + 1e-9);
    assert_eq!(bars(&layout).len(), 1);
    let bar = bars(&layout)[0];
    let mut above = Vec::new();
    let mut below = Vec::new();
    for g in glyphs(&layout) {
        let (top, bottom) = ink(g);
        if bottom < bar.y {
            above.push(g.baseline);
        } else if top > bar.y + bar.height {
            below.push(g.baseline);
        } else {
            panic!("glyph {:?} straddles the fraction bar", g.text);
        }
    }
    assert!(spread(&above) > 0.5, "numerator wraps");
    assert!(spread(&below) > 0.5, "denominator wraps");
}

// 8 -------------------------------------------------------------------------
#[test]
fn nested_fractions_wrap_recursively() {
    let text = "((123+456)/(789+1234))/(567+890)";
    let layout = wrap(text, 9.0);
    assert_valid(&layout);
    assert!(layout.width <= 9.0 + 1e-9);
    assert_eq!(bars(&layout).len(), 3);
}

// 9 -------------------------------------------------------------------------
#[test]
fn long_exponent_wraps_and_stays_attached() {
    let text = "2^(123+456+789+1234)";
    let layout = wrap(text, 8.0);
    assert_valid(&layout);
    assert!(layout.width <= 8.0 + 1e-9);
    let base = glyph(&layout, "2");
    let exponent: Vec<&Glyph> = glyphs(&layout)
        .into_iter()
        .filter(|g| g.size < 1.0 - 1e-6)
        .collect();
    assert!(!exponent.is_empty());
    for g in &exponent {
        assert!(
            g.x_center > base.x_center,
            "exponent stays right of the base"
        );
        assert!(g.baseline < base.baseline, "exponent sits above the base");
    }
    let baselines: Vec<f64> = exponent.iter().map(|g| g.baseline).collect();
    assert!(spread(&baselines) > 0.3, "exponent wraps to multiple lines");
}

#[test]
fn long_base_wraps_and_exponent_stays_attached() {
    let text = "(123+456+789)^2";
    let layout = wrap(text, 8.0);
    assert_valid(&layout);
    assert!(layout.width <= 8.0 + 1e-9);
    assert!(visual_lines(&layout).len() >= 2);
    let exponent = glyphs(&layout)
        .into_iter()
        .find(|g| g.size < 1.0 - 1e-6 && g.text == "2")
        .expect("script exponent");
    let full_max = glyphs(&layout)
        .into_iter()
        .filter(|g| g.size >= 1.0 - 1e-6)
        .map(|g| g.baseline)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        exponent.baseline < full_max,
        "exponent above the base block"
    );
}

// 10 ------------------------------------------------------------------------
#[test]
fn long_function_argument_wraps_inside_delimiters() {
    let text = "sin(123+456+789+1234)";
    let layout = wrap(text, 8.0);
    assert_valid(&layout);
    assert!(layout.width <= 8.0 + 1e-9);
    let name = glyph(&layout, "sin");
    assert!(
        glyph(&layout, "(").stretch > 1.0,
        "multi-line argument stretches the open delim"
    );
    assert!(
        glyph(&layout, ")").stretch > 1.0,
        "multi-line argument stretches the close delim"
    );
    let arg: Vec<f64> = glyphs(&layout)
        .into_iter()
        .filter(|g| g.text != "sin" && g.text != "(" && g.text != ")")
        .map(|g| g.baseline)
        .collect();
    assert!(spread(&arg) > 0.5, "argument wraps to multiple lines");
    let first = arg.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(
        close(name.baseline, first),
        "name sits on the argument's first baseline"
    );
}

// 11 ------------------------------------------------------------------------
#[test]
fn long_summation_body_wraps_with_limits_attached() {
    let text = "sum(k,1,10,k^2+2*k+3+4+5)";
    let layout = wrap(text, 9.0);
    assert_valid(&layout);
    assert!(layout.width <= 9.0 + 1e-9);
    let symbol = glyphs(&layout)
        .into_iter()
        .find(|g| g.text == "\u{2211}")
        .expect("sigma");
    let (sym_top, sym_bottom) = ink(symbol);
    let limits: Vec<&Glyph> = glyphs(&layout)
        .into_iter()
        .filter(|g| close(g.size, LIMIT_SCALE))
        .collect();
    assert!(
        limits.iter().any(|g| ink(g).1 <= sym_top + 0.01),
        "upper limit above symbol"
    );
    assert!(
        limits.iter().any(|g| ink(g).0 >= sym_bottom - 0.01),
        "lower limit below symbol"
    );
    let body: Vec<f64> = glyphs(&layout)
        .into_iter()
        .filter(|g| g.size >= 1.0 - 1e-6 && g.x_center > symbol.x_center)
        .map(|g| g.baseline)
        .collect();
    assert!(spread(&body) > 0.5, "body wraps to multiple lines");
}

#[test]
fn long_product_body_wraps() {
    let text = "prod(k,1,4,k*k+k+1+2+3)";
    let layout = wrap(text, 9.0);
    assert_valid(&layout);
    assert!(layout.width <= 9.0 + 1e-9);
    assert!(glyphs(&layout).iter().any(|g| g.text == "\u{220f}"));
    assert!(visual_lines(&layout).len() >= 2);
}

// 12 ------------------------------------------------------------------------
#[test]
fn nested_big_operators_wrap_recursively() {
    let text = "sum(k,1,3,sum(j,1,k,k*j+1+2+3))";
    let layout = wrap(text, 9.0);
    assert_valid(&layout);
    assert!(layout.width <= 9.0 + 1e-9);
    assert_eq!(
        glyphs(&layout)
            .iter()
            .filter(|g| g.text == "\u{2211}")
            .count(),
        2
    );
}

#[test]
fn comma_and_juxtaposition_sequences_wrap() {
    let layout = wrap("123 456 789 1234 5678", 8.0);
    assert_valid(&layout);
    assert!(layout.width <= 8.0 + 1e-9);
    assert!(visual_lines(&layout).len() >= 2);
}

// 13 ------------------------------------------------------------------------
#[test]
fn caret_visits_every_wrapped_line_in_order() {
    let width = 12.0;
    let positions = insertion_positions(LONG_ARITHMETIC);
    let mut last_line = 0;
    let mut seen = HashSet::new();
    for position in &positions {
        let layout = wrap_at(LONG_ARITHMETIC, position, width);
        assert_valid(&layout);
        let caret = layout.caret.expect("caret at every position");
        let line = line_index(&layout, caret.y + caret.height / 2.0);
        assert!(
            line >= last_line,
            "caret line index must not decrease in document order"
        );
        last_line = line;
        seen.insert(line);
    }
    assert!(seen.len() >= 2, "caret must visit multiple wrapped lines");
}

// 14 ------------------------------------------------------------------------
#[test]
fn touch_hit_testing_works_on_every_wrapped_line() {
    for text in [
        LONG_ARITHMETIC,
        "(123+456+789)/(12+34)",
        "sin(123+456+789+1234)",
        "sum(k,1,10,k^2+2*k+3+4+5)",
    ] {
        let layout = wrap(text, 9.0);
        let targets = tap_target_list(&layout);
        let steps = 14;
        for ix in 0..=steps {
            for iy in 0..=steps {
                let x = layout.width * f64::from(ix) / f64::from(steps);
                let y = layout.height() * f64::from(iy) / f64::from(steps);
                assert_eq!(
                    topmost(&targets, x, y),
                    layout.hit_test(x, y),
                    "{text}: rendered targets diverge at ({x}, {y})"
                );
            }
        }
        for g in glyphs(&layout) {
            let Some(span) = g.span else { continue };
            if g.class == Some(TokenClass::Function) {
                continue;
            }
            let action = topmost(&targets, g.x_center, g.baseline - 0.2 * g.size);
            assert_eq!(
                action,
                HitAction::AfterSymbol(span),
                "{text}: tap on {:?} misrouted",
                g.text
            );
            let cursor = cursor_after_symbol(text, span);
            assert_eq!(
                cursor.offset, span.end,
                "{text}: tap on {:?} not after symbol",
                g.text
            );
        }
    }
}

// 15 ------------------------------------------------------------------------
#[test]
fn insertion_and_deletion_at_wrapping_boundaries_rewrap_correctly() {
    let width = 12.0;
    let positions = insertion_positions(LONG_ARITHMETIC);
    let mut boundary = None;
    for position in &positions {
        let layout = wrap_at(LONG_ARITHMETIC, position, width);
        let caret = layout.caret.unwrap();
        if line_index(&layout, caret.y + caret.height / 2.0) >= 1 {
            boundary = Some(position.clone());
            break;
        }
    }
    let boundary = boundary.expect("a wrapped-line boundary position");
    assert!(boundary.offset > 0);

    let mut inserted = InputBuffer::new();
    inserted.replace(LONG_ARITHMETIC);
    inserted.set_caret(boundary.clone());
    inserted.insert("7");
    assert_eq!(inserted.text().len(), LONG_ARITHMETIC.len() + 1);
    let after = layout_notation_within(
        &editable_notation_at(inserted.text(), &inserted.caret()),
        width,
    );
    assert_valid(&after);
    assert!(after.width <= width + 1e-9);
    assert!(after.caret.is_some());

    let mut deleted = InputBuffer::new();
    deleted.replace(LONG_ARITHMETIC);
    deleted.set_caret(boundary);
    deleted.backspace();
    assert_eq!(deleted.text().len(), LONG_ARITHMETIC.len() - 1);
    let after = layout_notation_within(
        &editable_notation_at(deleted.text(), &deleted.caret()),
        width,
    );
    assert_valid(&after);
    assert!(after.width <= width + 1e-9);
}

// 16 ------------------------------------------------------------------------
#[test]
fn cursor_movement_never_changes_wrapped_layout() {
    for text in [
        LONG_ARITHMETIC,
        "(123+456+789)/(12+34)",
        "2^(123+456+789)",
        "sin(123+456+789+1234)",
        "sum(k,1,10,k^2+2*k+3)",
    ] {
        for width in [6.0, 10.0] {
            let base = wrap(text, width);
            let base_lines = visual_lines(&base).len();
            for position in insertion_positions(text) {
                let moved = wrap_at(text, &position, width);
                assert_layout_eq(&base, &moved);
                assert!(moved.caret.is_some(), "{text}: no caret at {position:?}");
                assert_eq!(visual_lines(&moved).len(), base_lines);
            }
        }
    }
}

// 17 ------------------------------------------------------------------------
#[test]
fn resizing_the_viewport_reflows() {
    let narrow = wrap(LONG_ARITHMETIC, 8.0);
    let mid = wrap(LONG_ARITHMETIC, 16.0);
    let wide = wrap(LONG_ARITHMETIC, 60.0);
    assert!(narrow.width <= 8.0 + 1e-9);
    assert!(mid.width <= 16.0 + 1e-9);
    assert!(wide.width <= 60.0 + 1e-9);
    let nl = visual_lines(&narrow).len();
    let ml = visual_lines(&mid).len();
    let wl = visual_lines(&wide).len();
    assert!(nl >= ml && ml >= wl);
    assert_eq!(wl, 1);
    assert_layout_eq(&wide, &layout_notation(&notation(LONG_ARITHMETIC)));
}

// 18 ------------------------------------------------------------------------
#[test]
fn layout_width_never_exceeds_available_width() {
    let corpus = [
        LONG_ARITHMETIC,
        "1+2",
        "(123+456+789)/(12+34)",
        "(123+456+789+1234)/(987+654+321+1098)",
        "((123+456)/(789+1234))/(567+890)",
        "(1/2)/(3/4)/(5/6)",
        "2^(123+456+789+1234)",
        "(123+456+789)^2",
        "2^(2^(2^(2^2)))",
        "sin(123+456+789+1234)",
        "sin(cos(123+456+789))",
        "sum(k,1,10,k^2+2*k+3+4+5)",
        "prod(k,1,4,k*k+k+1+2+3)",
        "sum(k,1,3,sum(j,1,k,k*j+1+2+3))",
        "sum(k,1,10,prod(j,1,k,k*j))",
        "diff(x,x^2+2*x+3)",
        "pdiff(x,x^2+1)",
        "123 456 789 1234 5678",
        "12..34 + 56..78 + 90",
        "1234567890123456789012345678901234567890",
        "12345 + 67890 + 111213 + 141516",
    ];
    for text in corpus {
        for width in [2.0, 3.0, 5.0, 8.0, 12.0, 20.0, 40.0] {
            let layout = wrap(text, width);
            assert!(
                layout.width <= width + 1e-9,
                "{text} at {width}: width {} exceeds the available width",
                layout.width
            );
            assert_valid(&layout);
        }
    }
}

// Extra: indivisible tokens --------------------------------------------------
#[test]
fn numbers_are_never_split_across_lines() {
    let layout = wrap("12345 + 67890 + 111213 + 141516", 8.0);
    assert_valid(&layout);
    assert!(layout.width <= 8.0 + 1e-9);
    let mut digits: Vec<&Glyph> = glyphs(&layout)
        .into_iter()
        .filter(|g| g.class == Some(TokenClass::Number) && g.span.is_some())
        .collect();
    digits.sort_by_key(|g| g.span.unwrap().start);
    let mut groups: Vec<Vec<&Glyph>> = Vec::new();
    for g in digits {
        if let Some(group) = groups.last_mut() {
            let previous = group.last().unwrap();
            if previous.span.unwrap().end == g.span.unwrap().start {
                group.push(g);
                continue;
            }
        }
        groups.push(vec![g]);
    }
    assert!(groups.len() >= 4, "each multi-digit number is one group");
    for group in &groups {
        let baseline = group[0].baseline;
        for g in group {
            assert!(
                close(g.baseline, baseline),
                "a number was split across lines"
            );
        }
    }
}

// Extra: vertical navigation -------------------------------------------------
#[test]
fn vertical_navigation_moves_between_wrapped_lines() {
    let width = 12.0;
    let positions = insertion_positions(LONG_ARITHMETIC);
    let last = positions.last().unwrap();
    let layout = wrap_at(LONG_ARITHMETIC, last, width);
    let up = vertical_step(&layout, VerticalDirection::Up).expect("an upper line exists");
    let target = match up {
        HitAction::AfterSymbol(span) => cursor_after_symbol(LONG_ARITHMETIC, span),
        HitAction::Offset(offset) => Cursor::at(offset),
    };
    let moved = wrap_at(LONG_ARITHMETIC, &target, width);
    assert!(
        moved.caret.unwrap().y < layout.caret.unwrap().y,
        "Up moves to a higher visual line"
    );
    let first = positions.first().unwrap();
    let first_layout = wrap_at(LONG_ARITHMETIC, first, width);
    assert!(
        vertical_step(&first_layout, VerticalDirection::Down).is_some(),
        "a lower line exists from the first line"
    );
}

// Extra: display-only --------------------------------------------------------
#[test]
fn wrapping_is_display_only_and_evaluation_is_unchanged() {
    let precision = Precision::default();
    let before = evaluate(LONG_ARITHMETIC, precision);
    assert!(matches!(before, Outcome::Value(_)));
    for width in [8.0, 12.0, 40.0] {
        let _ = wrap(LONG_ARITHMETIC, width);
        assert_eq!(evaluate(LONG_ARITHMETIC, precision), before);
    }
}
