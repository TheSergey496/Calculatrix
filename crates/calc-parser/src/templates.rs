//! Template vocabulary and assembly: the structured operators that own comma-separated
//! editable slots, their canonical arity, and the conversion from parsed slots to calculus
//! nodes. Both parsers fill slots (real operands or holes) and then assemble through
//! [`build_template`], so strict and editing parses produce the same node shapes.

use calc_domain::{BigOpKind, DerivKind, Expr, Span};

/// The structured operators that own comma-separated editable slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateKind {
    Diff,
    PDiff,
    Sum,
    Prod,
    Differential,
}

impl TemplateKind {
    /// Number of editable slots in the canonical form. `Diff`/`PDiff` accept an optional order
    /// slot (2 or 3); the minimum is reported here and the parser detects the extra slot.
    pub(crate) const fn min_slots(self) -> usize {
        match self {
            Self::Diff | Self::PDiff => 2,
            Self::Sum | Self::Prod => 4,
            Self::Differential => 1,
        }
    }
}

/// Assemble a template node from its parsed slots (source order). Derivatives interpret a
/// third slot as the order; a missing order means first order.
pub(crate) fn build_template(
    kind: TemplateKind,
    name_span: Span,
    slots: Vec<Expr>,
    span: Span,
) -> Expr {
    let count = slots.len();
    let mut iter = slots.into_iter();
    let mut next = || iter.next().expect("template slots are always filled");
    match kind {
        TemplateKind::Differential => Expr::Differential {
            variable: Box::new(next()),
            name_span,
            span,
        },
        TemplateKind::Sum | TemplateKind::Prod => Expr::BigOp {
            kind: if kind == TemplateKind::Sum {
                BigOpKind::Sum
            } else {
                BigOpKind::Prod
            },
            index: Box::new(next()),
            lower: Box::new(next()),
            upper: Box::new(next()),
            body: Box::new(next()),
            name_span,
            span,
        },
        TemplateKind::Diff | TemplateKind::PDiff => {
            let variable = Box::new(next());
            let (order, operand) = if count >= 3 {
                (Some(Box::new(next())), Box::new(next()))
            } else {
                (None, Box::new(next()))
            };
            Expr::Derivative {
                kind: if kind == TemplateKind::Diff {
                    DerivKind::Ordinary
                } else {
                    DerivKind::Partial
                },
                variable,
                order,
                operand,
                name_span,
                span,
            }
        }
    }
}
