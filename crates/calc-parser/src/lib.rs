//! Text -> `calc_domain::Expr` plus spans and diagnostics. Lexer + Pratt parser (ADR D2).
//!
//! Boundary: never evaluates, never resolves unit meaning, never knows about the UI.
//! The grammar is specified in `docs/grammar.md`.
//!
//! Two entry points with deliberately different contracts:
//!
//! * [`parse`] is the *strict* parser used for evaluation. It rejects incomplete or malformed
//!   input with a precise [`CalcError`].
//! * [`parse_editing`] is the *total* error-tolerant parser used for display and editing. It
//!   never fails and never drops a token: every intermediate editing state lowers to a
//!   structured tree built from real operands plus the editing-only nodes [`Expr::Hole`]
//!   (missing operand), [`Expr::Invalid`] (unattachable source, preserved verbatim) and
//!   [`Expr::Seq`] (adjacent fragments with no grammatical join). Rendering therefore never
//!   depends on the input being evaluable.
//!
//! Calculus notation is serialised as canonical function-like templates (`sin(…)`,
//! `sum(k,1,n,…)`, `diff(x,…)`, `d(x)`, …) which parse into the structural calculus nodes.
//! The notation layer renders them as two-dimensional mathematics; the text stays lossless.
#![forbid(unsafe_code)]

use calc_domain::{BigOpKind, BinaryOp, CalcError, Constant, DerivKind, Expr, Function, Span};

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
    const fn min_slots(self) -> usize {
        match self {
            Self::Diff | Self::PDiff => 2,
            Self::Sum | Self::Prod => 4,
            Self::Differential => 1,
        }
    }
}

/// Lexical classification. `InvalidNumber` and `Unknown` are produced instead of failing so
/// that the display tokenizer can still colour the offending text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Number,
    InvalidNumber,
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Comma,
    OpenParen,
    CloseParen,
    Constant(Constant),
    Function(Function),
    Template(TemplateKind),
    Variable(char),
    Infinity,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Binding power of prefix `-`: tighter than `*` and `/`, looser than `^`.
const NEG_BP: u8 = 5;
/// Guards against stack exhaustion on pathological nesting.
const MAX_DEPTH: u8 = 64;

/// Infallible tokenizer. Spans are byte offsets on character boundaries.
#[must_use]
pub fn lex(input: &str) -> Vec<Token> {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut tokens = Vec::new();
    let mut k = 0;

    while k < chars.len() {
        let (start, c) = chars[k];
        if c.is_whitespace() {
            k += 1;
            continue;
        }

        if c.is_ascii_digit() || c == '.' {
            let mut dots = 0usize;
            while k < chars.len() {
                let ch = chars[k].1;
                if ch.is_ascii_digit() {
                    k += 1;
                } else if ch == '.' {
                    dots += 1;
                    k += 1;
                } else {
                    break;
                }
            }
            let mut end = offset(&chars, k, input.len());
            let mut kind = if dots > 1 || &input[start..end] == "." {
                TokenKind::InvalidNumber
            } else {
                TokenKind::Number
            };

            // Optional exponent, so formatted results such as `1.25e-10` can be re-entered.
            if k < chars.len() && matches!(chars[k].1, 'e' | 'E') {
                let mut j = k + 1;
                if j < chars.len() && matches!(chars[j].1, '+' | '-') {
                    j += 1;
                }
                let digits_start = j;
                while j < chars.len() && chars[j].1.is_ascii_digit() {
                    j += 1;
                }
                if j == digits_start {
                    kind = TokenKind::InvalidNumber;
                } else {
                    k = j;
                    end = offset(&chars, k, input.len());
                }
            }

            tokens.push(Token {
                kind,
                span: Span::new(start, end),
            });
            continue;
        }

        if c.is_ascii_alphabetic() {
            let mut j = k;
            while j < chars.len() && chars[j].1.is_ascii_alphabetic() {
                j += 1;
            }
            let end = offset(&chars, j, input.len());
            let word = &input[start..end];
            tokens.push(Token {
                kind: classify_word(word),
                span: Span::new(start, end),
            });
            k = j;
            continue;
        }

        let kind = match c {
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '^' => TokenKind::Caret,
            ',' => TokenKind::Comma,
            '(' => TokenKind::OpenParen,
            ')' => TokenKind::CloseParen,
            _ => TokenKind::Unknown,
        };
        tokens.push(Token {
            kind,
            span: Span::new(start, start + c.len_utf8()),
        });
        k += 1;
    }

    tokens
}

fn classify_word(word: &str) -> TokenKind {
    match word {
        "pi" => return TokenKind::Constant(Constant::Pi),
        "e" => return TokenKind::Constant(Constant::E),
        "i" => return TokenKind::Constant(Constant::ImaginaryUnit),
        "inf" => return TokenKind::Infinity,
        "diff" => return TokenKind::Template(TemplateKind::Diff),
        "pdiff" => return TokenKind::Template(TemplateKind::PDiff),
        "sum" => return TokenKind::Template(TemplateKind::Sum),
        "prod" => return TokenKind::Template(TemplateKind::Prod),
        "d" => return TokenKind::Template(TemplateKind::Differential),
        _ => {}
    }
    if let Some(function) = Function::from_name(word) {
        return TokenKind::Function(function);
    }
    let mut chars = word.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        return TokenKind::Variable(ch);
    }
    TokenKind::Unknown
}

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
/// Complete, valid input parses identically to [`parse`] (modulo the full-source root span).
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

fn offset(chars: &[(usize, char)], index: usize, len: usize) -> usize {
    chars.get(index).map_or(len, |&(byte, _)| byte)
}

const fn infix(kind: TokenKind) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::Plus => Some((BinaryOp::Add, 1, 2)),
        TokenKind::Minus => Some((BinaryOp::Sub, 1, 2)),
        TokenKind::Star => Some((BinaryOp::Mul, 3, 4)),
        TokenKind::Slash => Some((BinaryOp::Div, 3, 4)),
        // Right-associative and tighter than prefix `-`: `-2^2` is `-(2^2)`, `2^3^2` is
        // `2^(3^2)`.
        TokenKind::Caret => Some((BinaryOp::Pow, 7, 7)),
        _ => None,
    }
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

struct Parser<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    /// Number of grouping parentheses currently open; lets recovery tell a `)` that closes an
    /// enclosing group from a stray top-level `)`.
    groups: u8,
}

impl Parser<'_> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }

    fn point(&self) -> Span {
        let at = self
            .peek()
            .map_or(self.source.len(), |token| token.span.start);
        Span::new(at, at)
    }

    /// Strict Pratt parser (evaluation). Every malformed state is an error.
    fn expr(&mut self, min_bp: u8, depth: u8) -> Result<Expr, CalcError> {
        if depth > MAX_DEPTH {
            return Err(CalcError::NestingTooDeep);
        }
        let Some(token) = self.peek() else {
            return Err(CalcError::UnexpectedEnd);
        };
        let at = token.span.start;

        let mut lhs = match token.kind {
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
        };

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
        // Preserve any surplus content before the close instead of dropping it.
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

/// Assemble a template node from its parsed slots (source order). Derivatives interpret a
/// third slot as the order; a missing order means first order.
fn build_template(kind: TemplateKind, name_span: Span, slots: Vec<Expr>, span: Span) -> Expr {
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

#[cfg(test)]
mod tests {
    use super::{TemplateKind, TokenKind, lex, parse, parse_editing};
    use calc_domain::{BigOpKind, BinaryOp, CalcError, Constant, DerivKind, Expr, Function, Span};

    /// Number of binary nodes on the left spine. Iterative, so the check itself cannot
    /// overflow the stack on a long chain.
    fn left_spine_len(mut expr: &Expr) -> usize {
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

    fn assert_lossless(input: &str) {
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

    #[test]
    fn lexes_numbers_operators_and_parens() {
        let kinds: Vec<TokenKind> = lex("12+(3.5)").iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Number,
                TokenKind::Plus,
                TokenKind::OpenParen,
                TokenKind::Number,
                TokenKind::CloseParen
            ]
        );
    }

    #[test]
    fn lexes_exponents_and_flags_malformed_numbers() {
        assert_eq!(lex("1.25e-10")[0].kind, TokenKind::Number);
        assert_eq!(lex("2e")[0].kind, TokenKind::InvalidNumber);
        assert_eq!(lex("2..3")[0].kind, TokenKind::InvalidNumber);
        assert_eq!(lex(".")[0].kind, TokenKind::InvalidNumber);
    }

    #[test]
    fn spans_stay_on_character_boundaries() {
        let tokens = lex("\u{00e9}+1");
        assert_eq!(tokens[0].kind, TokenKind::Unknown);
        assert_eq!(tokens[0].span.end, 2);
        assert_eq!(tokens[1].kind, TokenKind::Plus);
    }

    #[test]
    fn lexes_words_into_constants_functions_templates_and_variables() {
        assert_eq!(lex("pi")[0].kind, TokenKind::Constant(Constant::Pi));
        assert_eq!(lex("e")[0].kind, TokenKind::Constant(Constant::E));
        assert_eq!(
            lex("i")[0].kind,
            TokenKind::Constant(Constant::ImaginaryUnit)
        );
        assert_eq!(lex("inf")[0].kind, TokenKind::Infinity);
        assert_eq!(lex("sin")[0].kind, TokenKind::Function(Function::Sin));
        assert_eq!(lex("asin")[0].kind, TokenKind::Function(Function::Asin));
        assert_eq!(lex("sum")[0].kind, TokenKind::Template(TemplateKind::Sum));
        assert_eq!(
            lex("d")[0].kind,
            TokenKind::Template(TemplateKind::Differential)
        );
        assert_eq!(lex("x")[0].kind, TokenKind::Variable('x'));
        assert_eq!(lex("abc")[0].kind, TokenKind::Unknown);
        // A digit-led exponent stays a number, not the constant `e`.
        assert_eq!(lex("2e3")[0].kind, TokenKind::Number);
    }

    #[test]
    fn multiplication_binds_tighter_than_addition() {
        let Expr::Binary { op, rhs, .. } = parse("2+3*4").unwrap() else {
            panic!("expected a binary expression");
        };
        assert_eq!(op, BinaryOp::Add);
        assert!(matches!(
            *rhs,
            Expr::Binary {
                op: BinaryOp::Mul,
                ..
            }
        ));
    }

    #[test]
    fn subtraction_is_left_associative() {
        let Expr::Binary { lhs, .. } = parse("10-3-2").unwrap() else {
            panic!("expected a binary expression");
        };
        assert!(matches!(
            *lhs,
            Expr::Binary {
                op: BinaryOp::Sub,
                ..
            }
        ));
    }

    #[test]
    fn power_is_right_associative_and_binds_tighter_than_unary_minus() {
        // -2^2 == -(2^2)
        let Expr::Neg { operand, .. } = parse("-2^2").unwrap() else {
            panic!("expected unary minus at the root");
        };
        assert!(matches!(
            *operand,
            Expr::Binary {
                op: BinaryOp::Pow,
                ..
            }
        ));
        // 2^3^2 == 2^(3^2)
        let Expr::Binary { op, rhs, .. } = parse("2^3^2").unwrap() else {
            panic!("expected a power at the root");
        };
        assert_eq!(op, BinaryOp::Pow);
        assert!(matches!(
            *rhs,
            Expr::Binary {
                op: BinaryOp::Pow,
                ..
            }
        ));
    }

    #[test]
    fn node_spans_cover_the_whole_subexpression() {
        let expr = parse("125/8").unwrap();
        assert_eq!(expr.span().start, 0);
        assert_eq!(expr.span().end, 5);
        let Expr::Binary {
            lhs, rhs, op_span, ..
        } = expr
        else {
            panic!("expected a binary expression");
        };
        assert_eq!(lhs.span().start, 0);
        assert_eq!(lhs.span().end, 3);
        assert_eq!(rhs.span().start, 4);
        assert_eq!(rhs.span().end, 5);
        assert_eq!(op_span.start, 3);
    }

    #[test]
    fn parentheses_widen_the_span_they_wrap() {
        let expr = parse("(2+3)/4").unwrap();
        let Expr::Binary { lhs, .. } = expr else {
            panic!("expected a binary expression");
        };
        assert_eq!(lhs.span().start, 0);
        assert_eq!(lhs.span().end, 5);
        assert!(matches!(
            *lhs,
            Expr::Binary {
                op: BinaryOp::Add,
                ..
            }
        ));
    }

    #[test]
    fn reports_precise_errors() {
        assert_eq!(parse(""), Err(CalcError::Empty));
        assert_eq!(parse("   "), Err(CalcError::Empty));
        assert_eq!(parse("2+"), Err(CalcError::UnexpectedEnd));
        assert_eq!(parse("(2+3"), Err(CalcError::UnmatchedParen { at: 0 }));
        assert_eq!(parse("2+3)"), Err(CalcError::UnmatchedParen { at: 3 }));
        assert_eq!(parse(")"), Err(CalcError::UnmatchedParen { at: 0 }));
        assert_eq!(parse("2+*3"), Err(CalcError::ExpectedNumber { at: 2 }));
        assert_eq!(parse("2 3"), Err(CalcError::ExpectedOperator { at: 2 }));
        assert_eq!(parse("2(3)"), Err(CalcError::ExpectedOperator { at: 1 }));
        assert_eq!(parse("abc"), Err(CalcError::UnexpectedCharacter { at: 0 }));
        assert_eq!(parse("2..3"), Err(CalcError::InvalidNumber { at: 0 }));
    }

    #[test]
    fn consecutive_operators_are_rejected_by_the_strict_parser() {
        assert_eq!(parse("1++1"), Err(CalcError::ExpectedNumber { at: 2 }));
        assert_eq!(parse("1+/1"), Err(CalcError::ExpectedNumber { at: 2 }));
        assert!(
            parse("1+-1").is_ok(),
            "unary minus after an operator is valid"
        );
    }

    #[test]
    fn long_flat_chains_are_allowed_but_deep_nesting_is_not() {
        let flat = format!("1{}", "+1".repeat(199));
        let expr = parse(&flat).expect("a flat chain must parse");
        assert_eq!(left_spine_len(&expr), 199);

        let deep = format!("{}5{}", "(".repeat(100), ")".repeat(100));
        assert_eq!(parse(&deep), Err(CalcError::NestingTooDeep));

        let shallow = format!("{}5{}", "(".repeat(60), ")".repeat(60));
        assert!(parse(&shallow).is_ok());
    }

    #[test]
    fn parses_functions_constants_and_powers_strictly() {
        assert!(matches!(
            parse("sin(0)").unwrap(),
            Expr::Call {
                function: Function::Sin,
                ..
            }
        ));
        assert!(matches!(
            parse("pi").unwrap(),
            Expr::Constant {
                constant: Constant::Pi,
                ..
            }
        ));
        assert!(parse("sin()").is_err());
        assert!(parse("sin(1").is_err());
        assert!(parse("2^3").is_ok());
    }

    #[test]
    fn parses_summation_and_derivative_templates_strictly() {
        let Expr::BigOp {
            kind,
            index,
            lower,
            upper,
            body,
            ..
        } = parse("sum(k,1,n,k^2)").unwrap()
        else {
            panic!("expected a summation");
        };
        assert_eq!(kind, BigOpKind::Sum);
        assert!(matches!(*index, Expr::Variable { name: 'k', .. }));
        assert!(matches!(*lower, Expr::Number { .. }));
        assert!(matches!(*upper, Expr::Variable { name: 'n', .. }));
        assert!(matches!(
            *body,
            Expr::Binary {
                op: BinaryOp::Pow,
                ..
            }
        ));

        let Expr::Derivative {
            kind,
            order,
            variable,
            ..
        } = parse("diff(x,2,x^3)").unwrap()
        else {
            panic!("expected a derivative");
        };
        assert_eq!(kind, DerivKind::Ordinary);
        assert!(matches!(*variable, Expr::Variable { name: 'x', .. }));
        assert!(order.is_some());

        let Expr::Derivative { kind, order, .. } = parse("pdiff(y,f)").unwrap() else {
            panic!("expected a partial derivative");
        };
        assert_eq!(kind, DerivKind::Partial);
        assert!(order.is_none());

        assert!(matches!(parse("d(x)").unwrap(), Expr::Differential { .. }));
    }

    #[test]
    fn editing_parse_matches_strict_parse_on_complete_input() {
        for input in [
            "2+3*4",
            "(2+3)/4",
            "125/8",
            "1/2/3",
            "-2+3",
            "2*-3",
            "(6+7)/(9*8)",
            "6/(9/(1/2))",
            "1.25e-10",
            "10-3-2",
            "2^3^2",
            "-2^2",
            "sin(0)",
            "cos(pi/2)",
            "sum(k,1,n,k^2)",
            "prod(k,1,inf,1/k^2)",
            "diff(x,x^2)",
            "diff(x,2,x^3)",
            "pdiff(y,f)",
            "d(y)/d(x)",
            "2*pi",
        ] {
            assert_eq!(parse_editing(input), parse(input).unwrap(), "{input:?}");
        }
    }

    #[test]
    fn editing_parse_is_total_and_lossless_for_every_intermediate_state() {
        for input in [
            "",
            "   ",
            "+",
            "5+",
            "+5",
            "5/",
            "/5",
            "5/6 ++++",
            "5 * /",
            "(5+6",
            "()",
            "5/(6+",
            "(5/6)/(+)",
            "2 3",
            "2(3)",
            "2..3",
            "abc",
            "2+3)",
            ")",
            "(",
            "(-)",
            "(/)",
            "5//6",
            "6/(9/(/))",
            "1++2++3",
            "5?3",
            "  12 + 34/  ",
            "(((",
            ")))",
            "1/0",
            "-(2+3",
            "3..14/2",
            "1e",
            "2e+3-4",
            // Calculus intermediate states.
            "sin(",
            "sin()",
            "sin(5",
            "sin(cos(",
            "sum(",
            "sum(k,1,,)",
            "sum(k,1,n,)",
            "prod(k,0,inf,1/k)",
            "diff(x,)",
            "diff(x,2,)",
            "pdiff(y,",
            "d(",
            "d(x",
            "d(y)/d(x)",
            "2^",
            "2^3+",
            "pi",
            "2pi",
            "x+y",
            "1,2",
            "sin(,)",
            "sum(k,1,n,k^2",
        ] {
            assert_lossless(input);
        }
    }

    #[test]
    fn editing_parse_keeps_the_fraction_in_a_malformed_tail() {
        fn walk(e: &Expr, found: &mut bool) {
            match e {
                Expr::Binary { op, lhs, rhs, .. } => {
                    if *op == BinaryOp::Div {
                        *found = true;
                    }
                    walk(lhs, found);
                    walk(rhs, found);
                }
                Expr::Neg { operand, .. } => walk(operand, found),
                Expr::Seq { items, .. } => {
                    for item in items {
                        walk(item, found);
                    }
                }
                Expr::Call { arg, .. } => walk(arg, found),
                Expr::BigOp {
                    index,
                    lower,
                    upper,
                    body,
                    ..
                } => {
                    walk(index, found);
                    walk(lower, found);
                    walk(upper, found);
                    walk(body, found);
                }
                Expr::Derivative {
                    variable,
                    order,
                    operand,
                    ..
                } => {
                    walk(variable, found);
                    if let Some(order) = order {
                        walk(order, found);
                    }
                    walk(operand, found);
                }
                Expr::Differential { variable, .. } => walk(variable, found),
                _ => {}
            }
        }
        let expr = parse_editing("5/6 ++++");
        let mut found_div = false;
        walk(&expr, &mut found_div);
        assert!(found_div, "the 5/6 fraction must remain a division node");
    }

    #[test]
    fn empty_group_keeps_its_parentheses_with_an_editable_slot() {
        let expr = parse_editing("()");
        let Expr::Seq { items, span } = expr else {
            panic!("() must be a Seq wrapping a hole, got {expr:?}");
        };
        assert_eq!(span, Span::new(0, 2));
        assert!(matches!(items.as_slice(), [Expr::Hole { .. }]));
    }

    #[test]
    fn stray_close_paren_and_invalid_number_are_preserved_as_invalid() {
        assert!(matches!(parse_editing(")"), Expr::Invalid { .. }));
        assert!(matches!(parse_editing("2..3"), Expr::Invalid { .. }));
        let expr = parse_editing("2+3)");
        let Expr::Binary { op, rhs, .. } = &expr else {
            panic!("2+3) must keep the addition at the root, got {expr:?}");
        };
        assert_eq!(*op, BinaryOp::Add);
        let Expr::Seq { items, .. } = rhs.as_ref() else {
            panic!("the right operand must juxtapose 3 and the stray ), got {rhs:?}");
        };
        let [number, invalid] = items.as_slice() else {
            panic!("expected [3, Invalid())], got {items:?}");
        };
        assert!(matches!(number, Expr::Number { .. }));
        let Expr::Invalid { span } = invalid else {
            panic!("the stray ) must be preserved as Invalid, got {invalid:?}");
        };
        assert_eq!(*span, Span::new(3, 4));
    }

    #[test]
    fn juxtaposed_operands_become_a_seq() {
        assert!(matches!(parse_editing("2 3"), Expr::Seq { .. }));
        assert!(matches!(parse_editing("2(3)"), Expr::Seq { .. }));
    }

    #[test]
    fn missing_denominator_is_a_hole() {
        let Expr::Binary { op, rhs, .. } = parse_editing("12+34/") else {
            panic!("expected addition at the root");
        };
        assert_eq!(op, BinaryOp::Add);
        let Expr::Binary { op, rhs, .. } = *rhs else {
            panic!("expected a division as the right operand");
        };
        assert_eq!(op, BinaryOp::Div);
        assert!(matches!(*rhs, Expr::Hole { .. }));
    }

    #[test]
    fn incomplete_templates_keep_their_slots_editable() {
        // sin() has an empty argument hole.
        let Expr::Call { arg, .. } = parse_editing("sin()") else {
            panic!("expected a call");
        };
        assert!(matches!(*arg, Expr::Hole { .. }));
        // sum(k,1,,) keeps index and lower, with empty upper and body holes.
        let Expr::BigOp {
            index,
            lower,
            upper,
            body,
            ..
        } = parse_editing("sum(k,1,,)")
        else {
            panic!("expected a summation");
        };
        assert!(matches!(*index, Expr::Variable { name: 'k', .. }));
        assert!(matches!(*lower, Expr::Number { .. }));
        assert!(matches!(*upper, Expr::Hole { .. }));
        assert!(matches!(*body, Expr::Hole { .. }));
    }

    #[test]
    fn deep_nesting_stays_total_in_editing_mode() {
        let deep = format!("{}5{}", "(".repeat(200), ")".repeat(200));
        assert_lossless(&deep);
        let flat_junk = "1 ".repeat(500);
        assert_lossless(flat_junk.trim_end());
    }
}
