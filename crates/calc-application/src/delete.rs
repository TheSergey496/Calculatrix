//! Atomic deletion policy for backspace and forward delete.
//!
//! Function names and operator skeletons are atomic: a delete at a structure's boundary either
//! removes the whole structure (`Range`), steps over the skeleton to the adjacent slot
//! (`Move`), or falls through to ordinary character deletion (`Char`) inside a slot. Deleting
//! from a structure's outside edge removes the whole node. Nothing here mutates text; the
//! buffer applies the returned action.

use crate::cursor::{Cursor, EdgeSide};
use crate::expr_tree::child_exprs;
use calc_domain::{BinaryOp, Expr, Span};

/// What a structural backspace/delete should do at the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeleteAction {
    Range(usize, usize),
    Move(usize),
    Char,
}

pub(crate) fn delete_action(expr: &Expr, caret: &Cursor, forward: bool) -> DeleteAction {
    // An outside edge deletes the whole node it belongs to (atomic structure removal).
    if let Some(edge) = &caret.edge {
        let node = find_node(expr, edge.span);
        if let Some(node) = node {
            let span = node.span();
            if (!forward && edge.side == EdgeSide::After)
                || (forward && edge.side == EdgeSide::Before)
            {
                return DeleteAction::Range(span.start, span.end);
            }
        }
    }
    delete_action_at(expr, caret.offset, forward)
}

fn find_node(expr: &Expr, span: Span) -> Option<&Expr> {
    if expr.span() == span
        && matches!(
            expr,
            Expr::Binary {
                op: BinaryOp::Div | BinaryOp::Pow,
                ..
            } | Expr::Call { .. }
                | Expr::BigOp { .. }
                | Expr::Derivative { .. }
                | Expr::Differential { .. }
        )
    {
        return Some(expr);
    }
    child_exprs(expr)
        .into_iter()
        .find_map(|c| find_node(c, span))
}

fn delete_action_at(expr: &Expr, cursor: usize, forward: bool) -> DeleteAction {
    match expr {
        Expr::Constant { span, .. } | Expr::Infinity { span } => {
            if (!forward && cursor == span.end) || (forward && cursor == span.start) {
                DeleteAction::Range(span.start, span.end)
            } else {
                DeleteAction::Char
            }
        }
        Expr::Call {
            arg,
            name_span,
            span,
            ..
        } => template_action(*span, *name_span, &[arg.as_ref()], true, cursor, forward),
        Expr::Differential {
            variable,
            name_span,
            span,
        } => template_action(
            *span,
            *name_span,
            &[variable.as_ref()],
            true,
            cursor,
            forward,
        ),
        Expr::Derivative {
            variable,
            order,
            operand,
            name_span,
            span,
            ..
        } => {
            let mut slots: Vec<&Expr> = vec![variable.as_ref()];
            if let Some(order) = order {
                slots.push(order.as_ref());
            }
            slots.push(operand.as_ref());
            template_action(*span, *name_span, &slots, false, cursor, forward)
        }
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            name_span,
            span,
            ..
        } => template_action(
            *span,
            *name_span,
            &[
                index.as_ref(),
                lower.as_ref(),
                upper.as_ref(),
                body.as_ref(),
            ],
            false,
            cursor,
            forward,
        ),
        Expr::Binary {
            op: BinaryOp::Pow,
            lhs,
            rhs,
            ..
        } => {
            // The `^` skeleton is atomic at its immediate boundaries: step over it rather than
            // corrupting the power; interior edits recurse into the base/exponent.
            let left = lhs.span();
            let right = rhs.span();
            if !forward && cursor == right.start {
                return DeleteAction::Move(left.end);
            }
            if forward && cursor == left.end {
                return DeleteAction::Move(right.start);
            }
            let a = delete_action_at(lhs, cursor, forward);
            if a == DeleteAction::Char {
                delete_action_at(rhs, cursor, forward)
            } else {
                a
            }
        }
        Expr::Neg { operand, .. } => delete_action_at(operand, cursor, forward),
        Expr::Binary { lhs, rhs, .. } => {
            let left = delete_action_at(lhs, cursor, forward);
            if left != DeleteAction::Char {
                left
            } else {
                delete_action_at(rhs, cursor, forward)
            }
        }
        Expr::Seq { items, .. } => {
            for item in items {
                let action = delete_action_at(item, cursor, forward);
                if action != DeleteAction::Char {
                    return action;
                }
            }
            DeleteAction::Char
        }
        _ => DeleteAction::Char,
    }
}

/// Deletion inside a function-like template. Deleting against the name or the closing boundary
/// removes the whole template; at a slot boundary, backspace steps to the previous slot (or out
/// of the structure), while a single-argument call with an empty argument is removed whole.
fn template_action(
    span: Span,
    name_span: Span,
    slots: &[&Expr],
    single_arg: bool,
    cursor: usize,
    forward: bool,
) -> DeleteAction {
    if forward {
        if cursor == span.start || cursor <= name_span.end {
            return DeleteAction::Range(span.start, span.end);
        }
    } else if cursor == span.end || cursor <= name_span.end {
        return DeleteAction::Range(span.start, span.end);
    }
    for (index, slot) in slots.iter().enumerate() {
        let s = slot.span();
        if forward {
            if cursor == s.end {
                return DeleteAction::Range(span.start, span.end);
            }
            if s.start <= cursor && cursor < s.end {
                return delete_action_at(slot, cursor, forward);
            }
        } else {
            if cursor == s.start {
                if single_arg && matches!(slot, Expr::Hole { .. }) {
                    return DeleteAction::Range(span.start, span.end);
                }
                if index == 0 {
                    return DeleteAction::Move(span.start);
                }
                return DeleteAction::Move(slots[index - 1].span().end);
            }
            if s.start < cursor && cursor <= s.end {
                return delete_action_at(slot, cursor, forward);
            }
        }
    }
    DeleteAction::Range(span.start, span.end)
}
