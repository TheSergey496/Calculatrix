//! Structure-preserving insertion.
//!
//! An operator typed inside a fraction component, power operand or structured slot must stay
//! in that subtree instead of being re-associated into the parent by precedence; the insertion
//! wraps the active region in grouping parens when needed. Regions already bounded by
//! parentheses (explicit grouping or a call's own delimiters) are edited in place so no
//! redundant double wrapping accumulates. Templates that follow a completed operand
//! auto-multiply. On a structure's outside edge the insert stays outside the node.

use crate::cursor::{Cursor, EdgeSide};
use crate::expr_tree::child_exprs;
use crate::notation::outer_parens_match;
use calc_domain::{BinaryOp, Expr, Span};

fn is_operand_start(ch: char) -> bool {
    ch.is_ascii_digit() || ch == '.' || ch.is_ascii_alphabetic() || ch == '('
}

fn is_operand_end(ch: char) -> bool {
    ch.is_ascii_digit() || ch == '.' || ch.is_ascii_alphabetic() || ch == ')'
}

/// Insert `payload` at the caret, protecting structure. Returns the new text, the new caret
/// offset, and the length of the inserted payload (excluding any wrapping parens).
///
/// * Interior caret: an operator anywhere inside an open region (start, middle or end) wraps that
///   region so the operator stays inside it (`1234/4567` + `+` after `2` → `(12+34)/4567`,
///   `2^3` + `+` → `2^(3+)`). A region already wrapped in parentheses is edited in place, and a
///   call argument is already bounded by the call's parentheses, so neither is wrapped again
///   (`sin(5)` + `+` → `sin(5+)`).
/// * Outside edge: the insert stays outside the node — auto-multiplying an operand, wrapping the
///   node for `^`, or wrapping the parent slot when the node is last in it.
pub(crate) fn splice(
    text: &str,
    caret: &Cursor,
    payload: &str,
    is_template: bool,
) -> (String, usize, usize) {
    let tree = calc_parser::parse_editing(text);
    let starts_operand = payload.chars().next().is_some_and(is_operand_start);
    match &caret.edge {
        None => splice_interior(
            text,
            caret.offset,
            payload,
            is_template,
            starts_operand,
            &tree,
        ),
        Some(edge) => {
            let region = containing_region(&tree, edge.span);
            match edge.side {
                EdgeSide::Before => splice_before_edge(
                    text,
                    caret.offset,
                    edge.span,
                    region,
                    payload,
                    starts_operand,
                ),
                EdgeSide::After => splice_after_edge(
                    text,
                    caret.offset,
                    edge.span,
                    region,
                    payload,
                    starts_operand,
                ),
            }
        }
    }
}

/// Interior caret: auto-multiply templates after an operand, protect the innermost open region
/// for operator payloads, otherwise insert verbatim at the offset.
fn splice_interior(
    text: &str,
    offset: usize,
    payload: &str,
    is_template: bool,
    starts_operand: bool,
    tree: &Expr,
) -> (String, usize, usize) {
    let mut payload = payload.to_string();
    if is_template
        && starts_operand
        && offset > 0
        && text[..offset]
            .chars()
            .next_back()
            .is_some_and(is_operand_end)
    {
        payload.insert(0, '*');
    }
    if payload.contains(['+', '-', '*', '/', '^'])
        && let Some(region) = innermost_region(tree, offset)
        && !call_arg_regions(tree).contains(&region)
    {
        let region_text = &text[region.start..region.end];
        if region_text.starts_with('(')
            && region_text.ends_with(')')
            && outer_parens_match(region_text)
        {
            // The component is already grouped: insert inside the existing parentheses so
            // no redundant grouping is added and the caret does not shift.
            let at = offset.clamp(region.start + 1, region.end - 1);
            let mut next = text.to_string();
            next.insert_str(at, &payload);
            return (next, at + payload.len(), payload.len());
        }
        let mut next = wrap(text, region.start, region.end);
        let at = offset + 1;
        next.insert_str(at, &payload);
        return (next, at + payload.len(), payload.len());
    }
    let mut next = text.to_string();
    next.insert_str(offset, &payload);
    (next, offset + payload.len(), payload.len())
}

/// Before-edge of a node: when the node opens its parent slot, the insert belongs inside that
/// slot (wrapping it if it is not already grouped); an operand payload then auto-multiplies
/// against the node. Otherwise the insert lands just before the node.
fn splice_before_edge(
    text: &str,
    offset: usize,
    node: Span,
    region: Option<Span>,
    payload: &str,
    starts_operand: bool,
) -> (String, usize, usize) {
    let mut payload = payload.to_string();
    if let Some(region) = region
        && region.start == offset
    {
        let (mut next, at) = if text.as_bytes().get(region.start) == Some(&b'(') {
            (text.to_string(), region.start + 1)
        } else {
            (wrap(text, region.start, region.end), region.start + 1)
        };
        let node_start = node.start + usize::from(next.len() != text.len());
        if starts_operand
            && next[node_start..]
                .chars()
                .next()
                .is_some_and(is_operand_start)
        {
            payload.push('*');
        }
        next.insert_str(at, &payload);
        return (next, at + payload.len(), payload.len());
    }
    if starts_operand
        && text[node.start..]
            .chars()
            .next()
            .is_some_and(is_operand_start)
    {
        payload.push('*');
    }
    let mut next = text.to_string();
    next.insert_str(offset, &payload);
    (next, offset + payload.len(), payload.len())
}

/// After-edge of a node: when the node closes its parent slot, wrap the slot so the insert
/// stays inside it; `^` wraps the node itself so the power applies to the whole structure;
/// otherwise the insert lands just after the node, auto-multiplying an operand payload.
fn splice_after_edge(
    text: &str,
    offset: usize,
    node: Span,
    region: Option<Span>,
    payload: &str,
    starts_operand: bool,
) -> (String, usize, usize) {
    let mut payload = payload.to_string();
    if let Some(region) = region
        && region.end == offset
    {
        let mut next = wrap(text, region.start, region.end);
        let at = offset + 1;
        if starts_operand && next[..at].chars().next_back().is_some_and(is_operand_end) {
            payload.insert(0, '*');
        }
        next.insert_str(at, &payload);
        return (next, at + payload.len(), payload.len());
    }
    if payload.starts_with('^') {
        let mut next = wrap(text, node.start, node.end);
        let at = node.end + 2;
        next.insert_str(at, &payload);
        return (next, at + payload.len(), payload.len());
    }
    if starts_operand
        && offset > 0
        && text[..offset]
            .chars()
            .next_back()
            .is_some_and(is_operand_end)
    {
        payload.insert(0, '*');
    }
    let mut next = text.to_string();
    next.insert_str(offset, &payload);
    (next, offset + payload.len(), payload.len())
}

/// All proper slot-region spans (fraction operands, power base/exponent, call argument, big-op
/// slots, derivative slots). Used to protect insertion at region boundaries.
fn regions(expr: &Expr) -> Vec<Span> {
    fn rec(expr: &Expr, out: &mut Vec<Span>) {
        match expr {
            Expr::Binary { op, lhs, rhs, .. } => {
                if matches!(op, BinaryOp::Div | BinaryOp::Pow) {
                    out.push(lhs.span());
                    out.push(rhs.span());
                }
                rec(lhs, out);
                rec(rhs, out);
            }
            Expr::Call { arg, .. } => {
                out.push(arg.span());
                rec(arg, out);
            }
            Expr::BigOp {
                index,
                lower,
                upper,
                body,
                ..
            } => {
                for c in [index, lower, upper, body] {
                    out.push(c.span());
                    rec(c, out);
                }
            }
            Expr::Derivative {
                variable,
                order,
                operand,
                ..
            } => {
                out.push(variable.span());
                rec(variable, out);
                if let Some(order) = order {
                    out.push(order.span());
                    rec(order, out);
                }
                out.push(operand.span());
                rec(operand, out);
            }
            Expr::Differential { variable, .. } => {
                out.push(variable.span());
                rec(variable, out);
            }
            _ => {
                for child in child_exprs(expr) {
                    rec(child, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    rec(expr, &mut out);
    out
}

/// Spans of call arguments. An operator inserted at the end of a call argument is already
/// protected by the call's own parentheses, so it must not be wrapped again — wrapping would
/// produce redundant double parentheses like `sin((5+6))` instead of `sin(5+6)`. A fraction
/// numerator/denominator *inside* the argument is a different (inner) region and is still wrapped.
fn call_arg_regions(expr: &Expr) -> Vec<Span> {
    fn rec(expr: &Expr, out: &mut Vec<Span>) {
        if let Expr::Call { arg, .. } = expr {
            out.push(arg.span());
        }
        for child in child_exprs(expr) {
            rec(child, out);
        }
    }
    let mut out = Vec::new();
    rec(expr, &mut out);
    out
}

/// The innermost region containing `cursor` (operator insertion protection). A caret anywhere
/// inside a fraction component, power operand or structured slot — at its start, in its middle
/// or at its end — selects that region, so an inserted operator stays in the active subtree
/// instead of being re-associated into the parent expression by precedence. Regions containing
/// the caret are nested; the smallest (tie: rightmost start) is the active one, which keeps an
/// operator typed at a component's end inside that component.
fn innermost_region(expr: &Expr, cursor: usize) -> Option<Span> {
    regions(expr)
        .into_iter()
        .filter(|s| s.start <= cursor && cursor <= s.end)
        .min_by_key(|s| (s.end - s.start, std::cmp::Reverse(s.start)))
}

/// The smallest region containing `node` (its parent slot), used for edge-aware insertion.
fn containing_region(expr: &Expr, node: Span) -> Option<Span> {
    regions(expr)
        .into_iter()
        .filter(|s| s.start <= node.start && node.end <= s.end)
        .min_by_key(|s| s.end - s.start)
}

/// Wrap `text[a..b]` in parentheses (insert the closing paren first so `a` stays valid).
fn wrap(text: &str, a: usize, b: usize) -> String {
    let mut next = text.to_string();
    next.insert(b, ')');
    next.insert(a, '(');
    next
}

/// The first empty slot (hole) within `[lo, hi]`, used to place the caret after a template.
pub(crate) fn first_hole_in(expr: &Expr, lo: usize, hi: usize) -> Option<usize> {
    if let Expr::Hole { span } = expr
        && span.start >= lo
        && span.start <= hi
    {
        return Some(span.start);
    }
    let mut best: Option<usize> = None;
    for child in child_exprs(expr) {
        if let Some(at) = first_hole_in(child, lo, hi) {
            best = Some(best.map_or(at, |b: usize| b.min(at)));
        }
    }
    best
}
