//! Lowering from the parsed expression tree to the notation tree.
//!
//! Every leaf keeps its absolute source span so cursor placement and tap hit-testing can map
//! rendered glyphs back to byte offsets. Source text between lowered nodes (operators, commas,
//! whitespace, grouping parens) is preserved as per-character `Text` leaves, so the notation
//! is a lossless view of the source. Redundant grouping parentheses around structured operands
//! are stripped from display only — evaluation and precedence are untouched.

use crate::notation::tree::{notation_span, row};
use crate::notation::{Notation, StructKind, TokenClass};
use calc_domain::{BigOpKind, BinaryOp, DerivKind, Expr, Span};

/// Lower one expression node. The dispatcher matches the node family; each helper owns the
/// span arithmetic for that family.
pub(crate) fn lower(expr: &Expr, source: &str) -> Notation {
    let span = expr.span();
    match expr {
        Expr::Number { .. } => row(number_nodes(source, span)),
        Expr::Constant { constant, span } => {
            atomic_text(constant.glyph(), TokenClass::Constant, *span)
        }
        Expr::Infinity { span } => atomic_text("\u{221e}", TokenClass::Constant, *span),
        Expr::Variable { name, span } => {
            atomic_text(&name.to_string(), TokenClass::Variable, *span)
        }
        Expr::Hole { span } => Notation::Text {
            text: String::new(),
            class: TokenClass::Number,
            span: *span,
            atomic: false,
        },
        Expr::Invalid { span } => invalid_nodes(source, *span),
        Expr::Seq { items, span } => lower_seq(items, *span, source),
        Expr::Neg { operand, .. } => lower_neg(operand, span, source),
        Expr::Call {
            function,
            arg,
            span,
            ..
        } => structured_node(StructKind::Call(*function), &[arg.as_ref()], *span, source),
        Expr::BigOp {
            kind,
            index,
            lower: lo,
            upper,
            body,
            span,
            ..
        } => structured_node(
            if *kind == BigOpKind::Sum {
                StructKind::Sum
            } else {
                StructKind::Prod
            },
            &[index.as_ref(), lo.as_ref(), upper.as_ref(), body.as_ref()],
            *span,
            source,
        ),
        Expr::Derivative {
            kind,
            variable,
            order,
            operand,
            span,
            ..
        } => lower_derivative(*kind, variable, order.as_deref(), operand, *span, source),
        Expr::Differential { variable, span, .. } => structured_node(
            StructKind::Differential,
            &[variable.as_ref()],
            *span,
            source,
        ),
        Expr::Binary {
            op,
            lhs,
            rhs,
            op_span,
            ..
        } => lower_binary(*op, lhs, rhs, *op_span, span, source),
    }
}

/// A single indivisible leaf (constant glyph, infinity, variable).
fn atomic_text(text: &str, class: TokenClass, span: Span) -> Notation {
    Notation::Text {
        text: text.to_string(),
        class,
        span,
        atomic: true,
    }
}

/// A structured operator whose slots are the lowered children with redundant grouping removed.
fn structured_node(kind: StructKind, slots: &[&Expr], span: Span, source: &str) -> Notation {
    Notation::Structured {
        kind,
        slots: slots
            .iter()
            .map(|slot| strip_grouping(lower(slot, source), source))
            .collect(),
        span,
    }
}

/// Adjacent fragments with no grammatical join: lower each item, keeping the source between
/// items as text leaves.
fn lower_seq(items: &[Expr], span: Span, source: &str) -> Notation {
    let mut parts = Vec::new();
    let mut cursor = span.start;
    for item in items {
        let inner = item.span();
        parts.extend(text_nodes(source, Span::new(cursor, inner.start)));
        parts.push(lower(item, source));
        cursor = inner.end;
    }
    parts.extend(text_nodes(source, Span::new(cursor, span.end)));
    row(parts)
}

/// Prefix negation: keep the prefix source (minus sign, parens) around the lowered operand.
fn lower_neg(operand: &Expr, span: Span, source: &str) -> Notation {
    let inner = operand.span();
    let mut parts = text_nodes(source, Span::new(span.start, inner.start));
    parts.push(lower(operand, source));
    parts.extend(text_nodes(source, Span::new(inner.end, span.end)));
    row(parts)
}

/// Differentiation: slots are `[variable, operand]`, or `[variable, order, operand]` when an
/// explicit order is present.
fn lower_derivative(
    kind: DerivKind,
    variable: &Expr,
    order: Option<&Expr>,
    operand: &Expr,
    span: Span,
    source: &str,
) -> Notation {
    let mut slots = vec![variable];
    if let Some(order) = order {
        slots.push(order);
    }
    slots.push(operand);
    structured_node(
        StructKind::Derivative {
            partial: kind == DerivKind::Partial,
        },
        &slots,
        span,
        source,
    )
}

/// Binary operators: division becomes a fraction, `^` a power, everything else stays inline
/// with its operator source between the lowered operands.
fn lower_binary(
    op: BinaryOp,
    lhs: &Expr,
    rhs: &Expr,
    op_span: Span,
    span: Span,
    source: &str,
) -> Notation {
    let left = lhs.span();
    let right = rhs.span();
    let mut prefix = Span::new(span.start, left.start);
    let mut suffix = Span::new(right.end, span.end);
    // Redundant grouping parens around a fraction/power are made invisible by the 2-D
    // layout; drop them from display so they contribute no phantom cursor stops. The
    // source keeps them (evaluation/precedence unchanged); the node span still covers
    // them so outside edges sit outside the parens.
    if matches!(op, BinaryOp::Div | BinaryOp::Pow)
        && prefix.start < prefix.end
        && suffix.start < suffix.end
        && outer_parens_match(&source[span.start..span.end])
    {
        prefix.start += 1;
        suffix.end -= 1;
    }
    let mut parts = text_nodes(source, prefix);
    match op {
        BinaryOp::Div => {
            parts.push(Notation::Fraction {
                numerator: Box::new(strip_grouping(lower(lhs, source), source)),
                denominator: Box::new(strip_grouping(lower(rhs, source), source)),
                span,
                slash: op_span.start,
            });
        }
        BinaryOp::Pow => {
            parts.push(Notation::Structured {
                kind: StructKind::Power,
                slots: vec![
                    strip_grouping(lower(lhs, source), source),
                    strip_grouping(lower(rhs, source), source),
                ],
                span,
            });
        }
        _ => {
            parts.push(lower(lhs, source));
            parts.extend(text_nodes(source, Span::new(left.end, right.start)));
            parts.push(lower(rhs, source));
        }
    }
    parts.extend(text_nodes(source, suffix));
    row(parts)
}

/// Unattachable source, preserved verbatim and classified as invalid.
fn invalid_nodes(source: &str, span: Span) -> Notation {
    let mut parts = text_nodes(source, span);
    for part in &mut parts {
        if let Notation::Text { class, .. } = part {
            *class = TokenClass::Invalid;
        }
    }
    row(parts)
}

/// Drop parentheses that wrap the *whole* child and are made redundant by the surrounding
/// structure. The source text keeps them; only display leaves are removed.
fn strip_grouping(mut node: Notation, source: &str) -> Notation {
    while let Notation::Row(parts) = &node {
        if parts.len() < 2 {
            break;
        }
        let first_is_open =
            matches!(parts.first(), Some(Notation::Text { text, .. }) if text == "(");
        let last_is_close =
            matches!(parts.last(), Some(Notation::Text { text, .. }) if text == ")");
        if !first_is_open || !last_is_close {
            break;
        }
        let Some(span) = notation_span(&node) else {
            break;
        };
        if span.end <= span.start + 1 {
            break;
        }
        let text = &source[span.start..span.end];
        if !outer_parens_match(text) {
            break;
        }
        let mut stripped = parts.clone();
        stripped.remove(0);
        stripped.pop();
        node = row(stripped);
    }
    node
}

/// Whether the first `(` in `text` is closed only by its final character — i.e. the outer
/// parentheses wrap the entire text and can be treated as one redundant grouping.
pub(crate) fn outer_parens_match(text: &str) -> bool {
    let total = text.chars().count();
    let mut depth = 0i32;
    for (index, ch) in text.chars().enumerate() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
        if depth == 0 {
            return index == total - 1;
        }
    }
    false
}

/// Per-character text leaves for source between lowered nodes, classified for display.
fn text_nodes(source: &str, span: Span) -> Vec<Notation> {
    let mut parts = Vec::new();
    let mut offset = span.start;
    for ch in source[span.start..span.end].chars() {
        let next = offset + ch.len_utf8();
        let class = if ch.is_whitespace() {
            TokenClass::Whitespace
        } else if ch.is_ascii_digit() || ch == '.' {
            TokenClass::Number
        } else if ch == '(' || ch == ')' {
            TokenClass::Paren
        } else if matches!(ch, '+' | '-' | '*' | '/' | '^' | ',') {
            TokenClass::Operator
        } else {
            TokenClass::Invalid
        };
        parts.push(Notation::Text {
            text: ch.to_string(),
            class,
            span: Span::new(offset, next),
            atomic: false,
        });
        offset = next;
    }
    parts
}

/// Per-character leaves of a numeric literal; every character (including `e`, `-` in the
/// exponent) is part of the number, never an operator or invalid text.
fn number_nodes(source: &str, span: Span) -> Vec<Notation> {
    let mut parts = Vec::new();
    let mut offset = span.start;
    for ch in source[span.start..span.end].chars() {
        let next = offset + ch.len_utf8();
        parts.push(Notation::Text {
            text: ch.to_string(),
            class: TokenClass::Number,
            span: Span::new(offset, next),
            atomic: false,
        });
        offset = next;
    }
    parts
}
