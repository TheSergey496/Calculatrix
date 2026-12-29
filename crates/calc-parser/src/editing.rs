//! The total, error-tolerant parser for display and editing. Never fails, never drops input.
//!
//! Recovery is systematic, not a list of special cases: missing operands become holes,
//! unattachable tokens become `Invalid` runs preserving their source, and unjoined fragments
//! become `Seq`s. The root always spans the whole source. On complete, valid input the tree
//! matches the strict parser's (modulo the full-source root span).

use crate::grammar::{MAX_DEPTH, NEG_BP, Parser, infix};
use crate::lexer::{TokenKind, lex};
use crate::templates::{TemplateKind, build_template};
use calc_domain::{Expr, Span};

/// Total, error-tolerant parse for display and editing. Never fails and never drops input.
///
/// Recovery is systematic, not a list of special cases:
///
/// * A missing operand (end of input, before `)` or `,`, or before an infix operator that has
///   no left operand yet) becomes a zero-width [`Expr::Hole`] — an editable empty slot.
/// * A token that cannot start an operand and cannot be attached (invalid number, unknown
///   character, a stray top-level `)` or `,`, an over-deep tail) is consumed into
///   [`Expr::Invalid`], preserving its source verbatim.
/// * Two operands with no operator between them (`2 3`, `2(3)`) are joined with [`Expr::Seq`],
///   keeping both fragments and the gap between them.
/// * An unclosed `(` keeps its parenthesis visible through the widened-span mechanism; a group
///   whose only content is a hole is wrapped in a [`Expr::Seq`] so `()` and `(+)` render their
///   parentheses with an editable slot inside. Calculus templates likewise keep their slots
///   editable when incomplete (`sin(`, `sum(k,1,,)`).
///
/// The root always spans the whole source, so leading/trailing whitespace is preserved too.
/// Complete, valid input parses identically to [`crate::parse`] (modulo the full-source root span).
#[must_use]
pub fn parse_editing(input: &str) -> Expr {
    let full = Span::new(0, input.len());
    let tokens = lex(input);
    if tokens.is_empty() {
        let end = input.len();
        return widen(
            Expr::Hole {
                span: Span::new(end, end),
            },
            full,
        );
    }
    let mut parser = Parser {
        source: input,
        tokens,
        pos: 0,
        groups: 0,
    };
    let mut expr = parser.edit_expr(0, 0);
    while let Some(token) = parser.peek() {
        parser.pos += 1;
        expr = juxtapose(expr, Expr::Invalid { span: token.span });
    }
    widen(expr, full)
}

/// Join two adjacent fragments that have no grammatical connection, flattening nested `Seq`s
/// so the items stay a flat, source-ordered run.
fn juxtapose(lhs: Expr, rhs: Expr) -> Expr {
    let span = Span::new(lhs.span().start, rhs.span().end);
    match (lhs, rhs) {
        (Expr::Seq { mut items, .. }, Expr::Seq { items: more, .. }) => {
            items.extend(more);
            Expr::Seq { items, span }
        }
        (Expr::Seq { mut items, .. }, rhs) => {
            items.push(rhs);
            Expr::Seq { items, span }
        }
        (lhs, Expr::Seq { mut items, .. }) => {
            items.insert(0, lhs);
            Expr::Seq { items, span }
        }
        (lhs, rhs) => Expr::Seq {
            items: vec![lhs, rhs],
            span,
        },
    }
}

/// Widen a node's rendered range. A bare hole cannot carry grouping parentheses in its own
/// (point) span, so it is wrapped in a `Seq` whose gaps render the parentheses while the hole
/// keeps its insertion point.
fn widen(expr: Expr, span: Span) -> Expr {
    match expr {
        Expr::Hole { .. } => Expr::Seq {
            items: vec![expr],
            span,
        },
        other => other.widened(span),
    }
}

impl Parser<'_> {
    fn point(&self) -> Span {
        let at = self
            .peek()
            .map_or(self.source.len(), |token| token.span.start);
        Span::new(at, at)
    }

    /// Total editing Pratt parser. Every branch either consumes a token or returns a hole that
    /// the enclosing infix loop / group / template will consume, so it always terminates.
    fn edit_expr(&mut self, min_bp: u8, depth: u8) -> Expr {
        if depth > MAX_DEPTH {
            return self.invalid_rest();
        }
        let mut lhs = self.edit_prefix(depth);

        while let Some(token) = self.peek() {
            if let Some((op, l_bp, r_bp)) = infix(token.kind) {
                if l_bp < min_bp {
                    break;
                }
                self.pos += 1;
                let rhs = self.edit_expr(r_bp, depth);
                let span = Span::new(lhs.span().start, rhs.span().end);
                lhs = Expr::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    span,
                    op_span: token.span,
                };
                continue;
            }
            match token.kind {
                // A `)` that closes an enclosing group is left for that group to consume.
                TokenKind::CloseParen if self.groups > 0 => break,
                // A slot separator is left for the enclosing template to consume.
                TokenKind::Comma => break,
                // A stray top-level `)` is preserved verbatim and editing continues.
                TokenKind::CloseParen => {
                    self.pos += 1;
                    lhs = juxtapose(lhs, Expr::Invalid { span: token.span });
                }
                // Juxtaposed operand with no operator between (`2 3`, `2(3)`, `2 abc`).
                _ => {
                    let rhs = self.edit_prefix(depth);
                    lhs = juxtapose(lhs, rhs);
                }
            }
        }

        lhs
    }

    /// Operand position for the editing parser. Missing operands become holes; unattachable
    /// tokens become `Invalid`; everything else parses normally.
    fn edit_prefix(&mut self, depth: u8) -> Expr {
        let Some(token) = self.peek() else {
            let end = self.source.len();
            return Expr::Hole {
                span: Span::new(end, end),
            };
        };
        let at = token.span.start;
        match token.kind {
            TokenKind::Number => {
                self.pos += 1;
                let text = &self.source[token.span.start..token.span.end];
                match text.parse::<f64>() {
                    Ok(value) => Expr::Number {
                        value,
                        span: token.span,
                    },
                    Err(_) => Expr::Invalid { span: token.span },
                }
            }
            TokenKind::Constant(constant) => {
                self.pos += 1;
                Expr::Constant {
                    constant,
                    span: token.span,
                }
            }
            TokenKind::Infinity => {
                self.pos += 1;
                Expr::Infinity { span: token.span }
            }
            TokenKind::Variable(name) => {
                self.pos += 1;
                Expr::Variable {
                    name,
                    span: token.span,
                }
            }
            TokenKind::Function(function) => {
                self.pos += 1;
                let (arg, end) = self.edit_group(depth);
                Expr::Call {
                    function,
                    arg: Box::new(arg),
                    name_span: token.span,
                    span: Span::new(at, end),
                }
            }
            TokenKind::Template(kind) => {
                self.pos += 1;
                self.edit_template(kind, token.span, depth)
            }
            TokenKind::Minus => {
                self.pos += 1;
                let operand = self.edit_expr(NEG_BP, depth + 1);
                let span = Span::new(at, operand.span().end);
                Expr::Neg {
                    operand: Box::new(operand),
                    span,
                }
            }
            TokenKind::OpenParen => {
                self.pos += 1;
                self.groups += 1;
                let inner = self.edit_expr(0, depth + 1);
                self.groups -= 1;
                let end = match self.peek() {
                    Some(next) if next.kind == TokenKind::CloseParen => {
                        self.pos += 1;
                        next.span.end
                    }
                    _ => inner.span().end,
                };
                widen(inner, Span::new(at, end))
            }
            // Missing operand right before a group's `)`: an empty slot, `)` left for the group.
            TokenKind::CloseParen if self.groups > 0 => Expr::Hole {
                span: Span::new(at, at),
            },
            // Stray top-level `)`, invalid number or unknown text: preserved verbatim.
            TokenKind::InvalidNumber | TokenKind::Unknown | TokenKind::CloseParen => {
                self.pos += 1;
                Expr::Invalid { span: token.span }
            }
            // Missing left operand: leave the operator for the infix loop to consume.
            TokenKind::Plus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Caret
            | TokenKind::Comma => Expr::Hole {
                span: Span::new(at, at),
            },
        }
    }

    /// `( expr )` for a function argument, tolerant of a missing close or empty argument.
    fn edit_group(&mut self, depth: u8) -> (Expr, usize) {
        let has_open = matches!(self.peek(), Some(token) if token.kind == TokenKind::OpenParen);
        if !has_open {
            let point = self.point();
            return (Expr::Hole { span: point }, point.end);
        }
        self.pos += 1;
        self.groups += 1;
        let inner = self.edit_expr(0, depth + 1);
        self.groups -= 1;
        let end = match self.peek() {
            Some(next) if next.kind == TokenKind::CloseParen => {
                self.pos += 1;
                next.span.end
            }
            _ => inner.span().end,
        };
        (inner, end)
    }

    fn edit_template(&mut self, kind: TemplateKind, name_span: Span, depth: u8) -> Expr {
        let at = name_span.start;
        let has_open = matches!(self.peek(), Some(token) if token.kind == TokenKind::OpenParen);
        if !has_open {
            let point = self.point();
            let slots = (0..kind.min_slots())
                .map(|_| Expr::Hole { span: point })
                .collect();
            return build_template(kind, name_span, slots, Span::new(at, point.end));
        }
        self.pos += 1;
        self.groups += 1;
        let min = kind.min_slots();
        let mut slots: Vec<Expr> = Vec::new();
        for index in 0..min {
            let slot = self.edit_expr(0, depth + 1);
            slots.push(slot);
            if index + 1 < min {
                if matches!(self.peek(), Some(token) if token.kind == TokenKind::Comma) {
                    self.pos += 1;
                } else {
                    let point = self.point();
                    while slots.len() < min {
                        slots.push(Expr::Hole { span: point });
                    }
                    break;
                }
            }
        }
        if matches!(kind, TemplateKind::Diff | TemplateKind::PDiff)
            && let Some(token) = self.peek()
            && token.kind == TokenKind::Comma
        {
            self.pos += 1;
            let order = self.edit_expr(0, depth + 1);
            slots.push(order);
        }
        self.preserve_surplus(&mut slots);
        self.groups -= 1;
        let end = match self.peek() {
            Some(next) if next.kind == TokenKind::CloseParen => {
                self.pos += 1;
                next.span.end
            }
            _ => slots.last().map_or(at, |slot| slot.span().end),
        };
        build_template(kind, name_span, slots, Span::new(at, end))
    }

    /// Preserve any surplus content before the close instead of dropping it: consume the
    /// tokens up to the closing paren (or end of input) as one `Invalid` run and juxtapose it
    /// onto the last slot, keeping that slot's prior content editable.
    fn preserve_surplus(&mut self, slots: &mut [Expr]) {
        if !matches!(self.peek(), Some(token) if token.kind == TokenKind::CloseParen)
            && self.peek().is_some()
        {
            let start = self.point().start;
            while let Some(token) = self.peek() {
                if token.kind == TokenKind::CloseParen {
                    break;
                }
                self.pos += 1;
            }
            let end = self
                .peek()
                .map_or(self.source.len(), |token| token.span.start);
            if end > start
                && let Some(last) = slots.last_mut()
            {
                let invalid = Expr::Invalid {
                    span: Span::new(start, end),
                };
                let placeholder = Expr::Hole {
                    span: invalid.span(),
                };
                *last = juxtapose(std::mem::replace(last, placeholder), invalid);
            }
        }
    }

    /// Consume all remaining tokens as one preserved `Invalid` run. Used when nesting exceeds
    /// the depth guard so display stays total without recursing further.
    fn invalid_rest(&mut self) -> Expr {
        let start = self.peek().map_or(self.source.len(), |t| t.span.start);
        let end = self.tokens.last().map_or(start, |t| t.span.end);
        self.pos = self.tokens.len();
        Expr::Invalid {
            span: Span::new(start, end),
        }
    }
}
