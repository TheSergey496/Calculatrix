//! Shared test oracles: the left-spine depth probe and the span-based source reconstruction
//! that proves the editing tree drops nothing.

use crate::parse_editing;
use calc_domain::{Expr, Span};

/// Number of binary nodes on the left spine. Iterative, so the check itself cannot
/// overflow the stack on a long chain.
pub(super) fn left_spine_len(mut expr: &Expr) -> usize {
    let mut count = 0;
    while let Expr::Binary { lhs, .. } = expr {
        count += 1;
        expr = lhs.as_ref();
    }
    count
}

/// Reconstruct the source purely from the tree's spans and the gaps between children —
/// exactly the ranges the renderer slices. Equality with the original proves that no
/// character is dropped, duplicated or reordered, and (because Rust slicing panics on a
/// reversed range) that every child span is ordered and non-overlapping.
fn reconstruct(expr: &Expr, source: &str, out: &mut String) {
    let span = expr.span();
    match expr {
        Expr::Number { .. }
        | Expr::Invalid { .. }
        | Expr::Constant { .. }
        | Expr::Infinity { .. }
        | Expr::Variable { .. } => {
            out.push_str(&source[span.start..span.end]);
        }
        Expr::Hole { .. } => {}
        Expr::Neg { operand, .. } => {
            let inner = operand.span();
            out.push_str(&source[span.start..inner.start]);
            reconstruct(operand, source, out);
            out.push_str(&source[inner.end..span.end]);
        }
        Expr::Binary { lhs, rhs, .. } => {
            let left = lhs.span();
            let right = rhs.span();
            out.push_str(&source[span.start..left.start]);
            reconstruct(lhs, source, out);
            out.push_str(&source[left.end..right.start]);
            reconstruct(rhs, source, out);
            out.push_str(&source[right.end..span.end]);
        }
        Expr::Call { arg, .. } => {
            let inner = arg.span();
            out.push_str(&source[span.start..inner.start]);
            reconstruct(arg, source, out);
            out.push_str(&source[inner.end..span.end]);
        }
        Expr::Differential { variable, .. } => {
            let inner = variable.span();
            out.push_str(&source[span.start..inner.start]);
            reconstruct(variable, source, out);
            out.push_str(&source[inner.end..span.end]);
        }
        Expr::Derivative {
            variable,
            order,
            operand,
            ..
        } => {
            let mut cursor = span.start;
            for child in std::iter::once(variable.as_ref())
                .chain(order.as_deref())
                .chain(std::iter::once(operand.as_ref()))
            {
                let s = child.span();
                out.push_str(&source[cursor..s.start]);
                reconstruct(child, source, out);
                cursor = s.end;
            }
            out.push_str(&source[cursor..span.end]);
        }
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            ..
        } => {
            let mut cursor = span.start;
            for child in [
                index.as_ref(),
                lower.as_ref(),
                upper.as_ref(),
                body.as_ref(),
            ] {
                let s = child.span();
                out.push_str(&source[cursor..s.start]);
                reconstruct(child, source, out);
                cursor = s.end;
            }
            out.push_str(&source[cursor..span.end]);
        }
        Expr::Seq { items, .. } => {
            let mut cursor = span.start;
            for item in items {
                let s = item.span();
                out.push_str(&source[cursor..s.start]);
                reconstruct(item, source, out);
                cursor = s.end;
            }
            out.push_str(&source[cursor..span.end]);
        }
    }
}

pub(super) fn assert_lossless(input: &str) {
    let expr = parse_editing(input);
    assert_eq!(
        expr.span(),
        Span::new(0, input.len()),
        "{input:?} root span"
    );
    let mut out = String::new();
    reconstruct(&expr, input, &mut out);
    assert_eq!(out, input, "{input:?} must round-trip through the tree");
}
