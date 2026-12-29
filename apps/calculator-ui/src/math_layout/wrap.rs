//! Width-constrained measurement: the wrapping engine.
//!
//! [`node_piece_within`] tries the natural measurement first and only wraps when it overflows.
//! Rows break at legal mathematical boundaries (never inside an indivisible token); fractions,
//! powers, calls, big operators and calculus structures wrap their interior slots while keeping
//! tightly coupled glyphs attached. Every decision is caret-neutral: cluster widths and break
//! flags ignore the zero-width caret, so moving the cursor cannot change a line break.
//!
//! This module depends on [`super::natural`] for the natural measurement and the shared
//! structure builders; the natural engine never depends back on it.

use super::geometry::{HitAction, HitRegion, Rect};
use super::metrics::{
    ADVANCE, BIGOP_BODY_GAP, BIGOP_SCALE, CALL_GAP, CARET_WIDTH, EQ_SPACING, FRAC_PAD_X, FRAC_SIDE,
    LINE_GAP, SUP_KERN, WRAP_EPS,
};
use super::natural::{
    assemble_bigop, attach_script, bigop_column, call_piece, compose_call, compose_derivative,
    compose_differential, derivative_fraction, derivative_piece, differential_piece,
    fraction_from_pieces, measure_row_parts, node_piece, power_piece, slot_piece, slot_piece_from,
    stretch_parens_segment,
};
use super::piece::{
    Piece, hstack, limit_size, ordered_slot_points, row_fallback, script_size, slot_at,
    structure_span,
};
use calc_application::{Function, Notation, Span, StructKind, TokenClass};

/// Uniformly fit a piece into `budget` (last-resort safety net; preserves proportions).
pub(super) fn fit(piece: Piece, budget: f64) -> Piece {
    if piece.width > budget + WRAP_EPS && piece.width > 0.0 {
        let piece_width = piece.width;
        piece.scaled(budget / piece_width)
    } else {
        piece
    }
}

/// Measure a node against an available width (root em at the current scale). If the natural
/// measurement fits, it is returned unchanged; otherwise the node wraps structurally.
pub(super) fn node_piece_within(node: &Notation, size: f64, budget: f64) -> Piece {
    let natural = node_piece(node, size);
    if natural.width <= budget + WRAP_EPS {
        return natural;
    }
    match node {
        Notation::Row(parts) => wrap_row(parts, size, budget),
        Notation::Fraction {
            numerator,
            denominator,
            span,
            slash,
        } => {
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

fn slot_piece_within(slot: &Notation, size: f64, fallback: Span, budget: f64) -> Piece {
    slot_piece_from(node_piece_within(slot, size, budget), slot, size, fallback)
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
    PartInfo {
        first,
        last,
        pure,
        has_structure,
    }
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
    let structure: Vec<usize> = (start..end)
        .filter(|&index| infos[index].has_structure)
        .collect();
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
            let cut = if breakable[index] {
                index
            } else {
                last_break.unwrap_or(index)
            };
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
    let width = lines
        .iter()
        .fold(0.0, |acc: f64, piece| acc.max(piece.width));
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
        hit: HitRegion {
            rect: Rect::at(0.0, 0.0, width, total),
            action,
            children,
        },
    }
}

/// Wrap a row onto visual lines at legal mathematical boundaries. Deterministic and
/// caret-neutral: cluster widths and break flags ignore the zero-width caret.
fn wrap_row(parts: &[Notation], size: f64, budget: f64) -> Piece {
    let (mut pieces, parens, caret_index) = measure_row_parts(parts, size);
    if pieces.is_empty() {
        return hstack(pieces, size, row_fallback(parts));
    }
    let leaves: Vec<&Notation> = parts
        .iter()
        .filter(|part| !matches!(part, Notation::Caret))
        .collect();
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
            if index == 0 {
                false
            } else {
                can_break(&infos, clusters[index - 1].1 - 1, start)
            }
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
