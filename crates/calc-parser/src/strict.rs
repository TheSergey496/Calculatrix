//! The strict evaluation parser. Every malformed state is a precise [`CalcError`]; trailing
//! content is an error, never silently dropped. Structure and spans match the editing parser
//! on complete input (asserted by the agreement test).

use crate::grammar::{MAX_DEPTH, NEG_BP, Parser, infix};
use crate::lexer::{TokenKind, lex};
use crate::templates::{TemplateKind, build_template};
use calc_domain::{CalcError, Expr, Span};

/// Parses a complete expression for evaluation. Trailing content is an error, never silently
/// dropped. Incomplete or malformed input is rejected with a precise diagnostic.
pub fn parse(input: &str) -> Result<Expr, CalcError> {
    if input.trim().is_empty() {
        return Err(CalcError::Empty);
    }
    let tokens = lex(input);
    if tokens.is_empty() {
        return Err(CalcError::Empty);
    }
    let mut parser = Parser {
        source: input,
        tokens,
        pos: 0,
        groups: 0,
    };
    let expr = parser.expr(0, 0)?;
    if let Some(token) = parser.peek() {
        return Err(if token.kind == TokenKind::CloseParen {
            CalcError::UnmatchedParen {
                at: token.span.start,
            }
        } else {
            CalcError::ExpectedOperator {
                at: token.span.start,
            }
        });
    }
    Ok(expr)
}

impl Parser<'_> {
    /// Strict Pratt parser (evaluation). Every malformed state is an error.
    fn expr(&mut self, min_bp: u8, depth: u8) -> Result<Expr, CalcError> {
        if depth > MAX_DEPTH {
            return Err(CalcError::NestingTooDeep);
        }
        let mut lhs = self.strict_prefix(depth)?;

        while let Some(token) = self.peek() {
            let Some((op, l_bp, r_bp)) = infix(token.kind) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }
            self.pos += 1;
            let rhs = self.expr(r_bp, depth)?;
            let span = Span::new(lhs.span().start, rhs.span().end);
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
                op_span: token.span,
            };
        }

        Ok(lhs)
    }

    /// Operand position for the strict parser: literals, constants, variables, calls,
    /// templates, prefix minus and parenthesised groups.
    fn strict_prefix(&mut self, depth: u8) -> Result<Expr, CalcError> {
        let Some(token) = self.peek() else {
            return Err(CalcError::UnexpectedEnd);
        };
        let at = token.span.start;

        Ok(match token.kind {
            TokenKind::Number => {
                self.pos += 1;
                let text = &self.source[token.span.start..token.span.end];
                let value = text
                    .parse::<f64>()
                    .map_err(|_| CalcError::InvalidNumber { at })?;
                Expr::Number {
                    value,
                    span: token.span,
                }
            }
            TokenKind::InvalidNumber => return Err(CalcError::InvalidNumber { at }),
            TokenKind::Unknown => return Err(CalcError::UnexpectedCharacter { at }),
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
                let arg = self.strict_group(at, depth)?;
                Expr::Call {
                    function,
                    arg: Box::new(arg),
                    name_span: token.span,
                    span: Span::new(at, self.last_end()),
                }
            }
            TokenKind::Template(kind) => {
                self.pos += 1;
                self.strict_template(kind, token.span, depth)?
            }
            TokenKind::Minus => {
                self.pos += 1;
                let operand = self.expr(NEG_BP, depth + 1)?;
                let span = Span::new(at, operand.span().end);
                Expr::Neg {
                    operand: Box::new(operand),
                    span,
                }
            }
            TokenKind::OpenParen => {
                self.pos += 1;
                let inner = self.expr(0, depth + 1)?;
                let close = match self.peek() {
                    Some(next) if next.kind == TokenKind::CloseParen => next.span,
                    _ => return Err(CalcError::UnmatchedParen { at }),
                };
                self.pos += 1;
                inner.widened(Span::new(at, close.end))
            }
            TokenKind::CloseParen => return Err(CalcError::UnmatchedParen { at }),
            _ => return Err(CalcError::ExpectedNumber { at }),
        })
    }

    fn last_end(&self) -> usize {
        if self.pos == 0 {
            0
        } else {
            self.tokens[self.pos - 1].span.end
        }
    }

    /// `( expr )` for a function argument (strict).
    fn strict_group(&mut self, name_at: usize, depth: u8) -> Result<Expr, CalcError> {
        match self.peek() {
            Some(token) if token.kind == TokenKind::OpenParen => self.pos += 1,
            _ => return Err(CalcError::ExpectedNumber { at: name_at }),
        }
        let inner = self.expr(0, depth + 1)?;
        match self.peek() {
            Some(token) if token.kind == TokenKind::CloseParen => {
                self.pos += 1;
                Ok(inner)
            }
            _ => Err(CalcError::UnmatchedParen { at: name_at }),
        }
    }

    fn strict_template(
        &mut self,
        kind: TemplateKind,
        name_span: Span,
        depth: u8,
    ) -> Result<Expr, CalcError> {
        let at = name_span.start;
        match self.peek() {
            Some(token) if token.kind == TokenKind::OpenParen => self.pos += 1,
            _ => return Err(CalcError::ExpectedNumber { at }),
        }
        let mut slots = Vec::new();
        let min = kind.min_slots();
        for index in 0..min {
            let slot = self.expr(0, depth + 1)?;
            slots.push(slot);
            if index + 1 < min {
                match self.peek() {
                    Some(token) if token.kind == TokenKind::Comma => self.pos += 1,
                    _ => return Err(CalcError::UnmatchedParen { at }),
                }
            }
        }
        // Optional order slot for derivatives.
        if matches!(kind, TemplateKind::Diff | TemplateKind::PDiff)
            && let Some(token) = self.peek()
            && token.kind == TokenKind::Comma
        {
            self.pos += 1;
            let order = self.expr(0, depth + 1)?;
            slots.push(order);
        }
        let close = match self.peek() {
            Some(token) if token.kind == TokenKind::CloseParen => token.span,
            _ => return Err(CalcError::UnmatchedParen { at }),
        };
        self.pos += 1;
        let span = Span::new(at, close.end);
        Ok(build_template(kind, name_span, slots, span))
    }
}
