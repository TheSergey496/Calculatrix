//! Shared traversal primitives over the parsed expression tree (`calc_domain::Expr`).
//!
//! Scope analysis, insertion-region protection and atomic deletion all need to enumerate a
//! node's children in source order and test span containment; these two primitives keep those
//! walks consistent with one another.

use calc_domain::{Expr, Span};

/// The direct children of a node, in source order. Editing-only and leaf nodes have none.
pub(crate) fn child_exprs(expr: &Expr) -> Vec<&Expr> {
    match expr {
        Expr::Binary { lhs, rhs, .. } => vec![lhs.as_ref(), rhs.as_ref()],
        Expr::Neg { operand, .. } => vec![operand.as_ref()],
        Expr::Call { arg, .. } => vec![arg.as_ref()],
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            ..
        } => {
            vec![
                index.as_ref(),
                lower.as_ref(),
                upper.as_ref(),
                body.as_ref(),
            ]
        }
        Expr::Derivative {
            variable,
            order,
            operand,
            ..
        } => {
            let mut v = vec![variable.as_ref()];
            if let Some(order) = order {
                v.push(order.as_ref());
            }
            v.push(operand.as_ref());
            v
        }
        Expr::Differential { variable, .. } => vec![variable.as_ref()],
        Expr::Seq { items, .. } => items.iter().collect(),
        _ => vec![],
    }
}

/// Whether `offset` lies within `span`, boundaries included (a caret at either edge of a
/// region is considered inside it).
pub(crate) fn contains(span: Span, offset: usize) -> bool {
    offset >= span.start && offset <= span.end
}
