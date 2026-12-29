//! Summation/product bound indices: scope resolution, context reporting, rename and restore.
//!
//! Indices are bound by *scope*, not by raw letter: a variable reference in a body resolves to
//! the innermost enclosing binder of the same name, exactly as the evaluator binds it. Renaming
//! rewrites precisely the references that resolve to the target binder (skipping shadowed inner
//! scopes) and refuses a rename that would capture another binder's references. Binding identity
//! is re-established by scope resolution on every parse; the source text stays the serialization.

use crate::expr_tree::{child_exprs, contains};
use calc_domain::{Expr, Span};

/// Where the caret sits relative to the summation/product index machinery. Drives the dedicated
/// Calculus index key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexContext {
    /// Inside a body; `name` is the innermost bound index (absent if its index was deleted).
    Body { name: Option<char>, op: Span },
    /// Inside a lower/upper limit; `name` is an enclosing bound index, if any.
    Limit { name: Option<char>, op: Span },
    /// Inside the index slot itself; `name` is the current letter (absent if it is a hole).
    IndexSlot { name: Option<char>, op: Span },
    /// No enclosing summation/product.
    None,
}

impl IndexContext {
    /// The letter the index key should display.
    #[must_use]
    pub fn letter(self) -> char {
        match self {
            Self::Body { name, .. } | Self::Limit { name, .. } | Self::IndexSlot { name, .. } => {
                name.unwrap_or('k')
            }
            Self::None => 'k',
        }
    }

    /// Whether the index key is relevant in this context.
    #[must_use]
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// The index variable bound at `offset` (innermost enclosing body scope), if any.
#[must_use]
pub fn bound_index_at(text: &str, offset: usize) -> Option<char> {
    big_op_index(&calc_parser::parse_editing(text), offset)
}

fn big_op_index(expr: &Expr, offset: usize) -> Option<char> {
    match expr {
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            ..
        } => {
            if let Some(inner) = big_op_index(body, offset) {
                return Some(inner);
            }
            let body_span = body.span();
            if offset >= body_span.start
                && offset <= body_span.end
                && let Expr::Variable { name, .. } = index.as_ref()
            {
                return Some(*name);
            }
            big_op_index(index, offset)
                .or_else(|| big_op_index(lower, offset))
                .or_else(|| big_op_index(upper, offset))
        }
        Expr::Binary { lhs, rhs, .. } => {
            big_op_index(lhs, offset).or_else(|| big_op_index(rhs, offset))
        }
        Expr::Neg { operand, .. } => big_op_index(operand, offset),
        Expr::Seq { items, .. } => items.iter().find_map(|item| big_op_index(item, offset)),
        Expr::Call { arg, .. } => big_op_index(arg, offset),
        Expr::Derivative {
            variable,
            order,
            operand,
            ..
        } => big_op_index(variable, offset)
            .or_else(|| order.as_deref().and_then(|o| big_op_index(o, offset)))
            .or_else(|| big_op_index(operand, offset)),
        Expr::Differential { variable, .. } => big_op_index(variable, offset),
        _ => None,
    }
}

/// The innermost big operator whose span contains `offset`.
fn innermost_big_op(expr: &Expr, offset: usize) -> Option<&Expr> {
    fn rec<'a>(expr: &'a Expr, offset: usize, best: &mut Option<&'a Expr>) {
        if let Expr::BigOp { span, .. } = expr
            && contains(*span, offset)
        {
            let better = best.is_none_or(|b| span.end - span.start < b.span().end - b.span().start);
            if better {
                *best = Some(expr);
            }
        }
        for child in child_exprs(expr) {
            rec(child, offset, best);
        }
    }
    let mut best: Option<&Expr> = None;
    rec(expr, offset, &mut best);
    best
}

/// The index context at `offset`, for the dedicated index key.
#[must_use]
pub fn index_context(text: &str, offset: usize) -> IndexContext {
    let tree = calc_parser::parse_editing(text);
    let Some(Expr::BigOp {
        index, body, span, ..
    }) = innermost_big_op(&tree, offset)
    else {
        return IndexContext::None;
    };
    let op = *span;
    let name_of = |e: &Expr| match e {
        Expr::Variable { name, .. } => Some(*name),
        _ => None,
    };
    if contains(index.span(), offset) {
        IndexContext::IndexSlot {
            name: name_of(index),
            op,
        }
    } else if contains(body.span(), offset) {
        IndexContext::Body {
            name: big_op_index(&tree, offset),
            op,
        }
    } else {
        IndexContext::Limit {
            name: big_op_index(&tree, offset),
            op,
        }
    }
}

/// The binder a rename/restore at `offset` targets: the big op whose index slot contains the
/// offset (editing the declaration), else the innermost big op whose body contains it.
fn target_binder(expr: &Expr, offset: usize) -> Option<&Expr> {
    fn rec<'a>(
        expr: &'a Expr,
        offset: usize,
        idx: &mut Option<&'a Expr>,
        body: &mut Option<&'a Expr>,
    ) {
        if let Expr::BigOp {
            index,
            body: b,
            span,
            ..
        } = expr
        {
            let width = span.end - span.start;
            if contains(index.span(), offset)
                && idx.is_none_or(|c| width < c.span().end - c.span().start)
            {
                *idx = Some(expr);
            }
            if contains(b.span(), offset)
                && body.is_none_or(|c| width < c.span().end - c.span().start)
            {
                *body = Some(expr);
            }
        }
        for child in child_exprs(expr) {
            rec(child, offset, idx, body);
        }
    }
    let mut idx: Option<&Expr> = None;
    let mut body: Option<&Expr> = None;
    rec(expr, offset, &mut idx, &mut body);
    idx.or(body)
}

/// Whether `c` may be used as a bound index letter (not a reserved constant/template).
fn is_index_letter(c: char) -> bool {
    c.is_ascii_alphabetic() && !matches!(c.to_ascii_lowercase(), 'e' | 'i' | 'd')
}

/// Collect the variable spans inside `body` that resolve to the target binder, plus the names of
/// references that resolve elsewhere (used for capture avoidance). Nested index declarations are
/// skipped; nested bodies push their own binder.
fn collect_refs(
    expr: &Expr,
    target_body: Span,
    scope: &mut Vec<(char, Span)>,
    refs: &mut Vec<Span>,
    others: &mut Vec<char>,
) {
    match expr {
        Expr::Variable { name, span } => {
            let resolved = scope.iter().rev().find(|(n, _)| n == name);
            match resolved {
                Some((_, body)) if *body == target_body => refs.push(*span),
                _ => others.push(*name),
            }
        }
        Expr::BigOp {
            index,
            lower,
            upper,
            body,
            ..
        } => {
            collect_refs(lower, target_body, scope, refs, others);
            collect_refs(upper, target_body, scope, refs, others);
            let inner = match index.as_ref() {
                Expr::Variable { name, .. } => Some(*name),
                _ => None,
            };
            if let Some(n) = inner {
                scope.push((n, body.span()));
            }
            collect_refs(body, target_body, scope, refs, others);
            if inner.is_some() {
                scope.pop();
            }
        }
        _ => {
            for child in child_exprs(expr) {
                collect_refs(child, target_body, scope, refs, others);
            }
        }
    }
}

/// Enclosing binders (outermost first) whose body contains the target's span. Collected in
/// traversal order (parents before children), then stably ordered by body start.
fn enclosing_binders(tree: &Expr, target: Span) -> Vec<(char, Span)> {
    fn enc(expr: &Expr, target: Span, out: &mut Vec<(char, Span)>) {
        if let Expr::BigOp {
            index, body, span, ..
        } = expr
            && *span != target
            && contains(body.span(), target.start)
            && let Expr::Variable { name, .. } = index.as_ref()
        {
            out.push((*name, body.span()));
        }
        for child in child_exprs(expr) {
            enc(child, target, out);
        }
    }
    let mut outer: Vec<(char, Span)> = Vec::new();
    enc(tree, target, &mut outer);
    outer.sort_by_key(|(_, b)| b.start);
    outer
}

/// Rename the bound index targeted at `offset`, rewriting exactly the references that resolve to
/// it. Returns the new text, or `None` if there is no binder, the letter is reserved, or the
/// rename would capture another binder's references.
#[must_use]
pub fn rename_bound_index(text: &str, offset: usize, new: char) -> Option<String> {
    if !is_index_letter(new) {
        return None;
    }
    let tree = calc_parser::parse_editing(text);
    let target = target_binder(&tree, offset)?;
    let Expr::BigOp {
        index, body, span, ..
    } = target
    else {
        return None;
    };
    let Expr::Variable { name: old, .. } = index.as_ref() else {
        return None;
    };
    if *old == new {
        return Some(text.to_string());
    }
    let mut scope = enclosing_binders(&tree, *span);
    scope.push((*old, body.span()));
    let mut refs = Vec::new();
    let mut others = Vec::new();
    collect_refs(body, body.span(), &mut scope, &mut refs, &mut others);
    if others.contains(&new) {
        return None;
    }

    let mut edits: Vec<Span> = vec![index.span()];
    edits.extend(refs);
    edits.sort_by_key(|s| std::cmp::Reverse(s.start));
    let mut next = text.to_string();
    for s in edits {
        next.replace_range(s.start..s.end, &new.to_string());
    }
    Some(next)
}

/// Fill a deleted (hole) index slot targeted at `offset` with `letter`. Returns the new text and
/// the insertion offset, or `None` if the target index is not a hole.
#[must_use]
pub fn restore_index(text: &str, offset: usize, letter: char) -> Option<(String, usize)> {
    if !is_index_letter(letter) {
        return None;
    }
    let tree = calc_parser::parse_editing(text);
    let target = target_binder(&tree, offset)?;
    let Expr::BigOp { index, .. } = target else {
        return None;
    };
    if let Expr::Hole { span } = index.as_ref() {
        let at = span.start;
        let mut next = text.to_string();
        next.insert(at, letter);
        Some((next, at))
    } else {
        None
    }
}
