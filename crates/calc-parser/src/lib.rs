//! Text -> `calc_domain::Expr` plus spans and diagnostics. Lexer + Pratt parser (ADR D2).
//!
//! Boundary: never evaluates, never resolves unit meaning, never knows about the UI.
//! The grammar is specified in `docs/grammar.md`.
#![forbid(unsafe_code)]

use calc_domain::{BinaryOp, CalcError, Expr, Span};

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
    OpenParen,
    CloseParen,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Binding power of prefix `-`: tighter than `*` and `/`.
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

        let kind = match c {
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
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

/// Parses a complete expression. Trailing content is an error, never silently dropped.
pub fn parse(input: &str) -> Result<Expr, CalcError> {
    parse_with(input, false)
}

/// Display-tolerant parse: identical to [`parse`] except that a *missing operand* becomes
/// [`Expr::Hole`] instead of an error, so the notation tree can render a freshly typed `/` as a
/// real fraction with an empty denominator while the user is still typing. A missing operand is
/// tolerated at the end of input and immediately before a closing parenthesis (an empty slot
/// inside a group being edited). Every other diagnostic (unmatched parens, malformed numbers,
/// trailing tokens, unknown characters) is unchanged, and evaluation always uses the strict
/// [`parse`], so the mathematical meaning of complete input is untouched.
pub fn parse_incomplete(input: &str) -> Result<Expr, CalcError> {
    parse_with(input, true)
}

fn parse_with(input: &str, tolerant: bool) -> Result<Expr, CalcError> {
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
        tolerant,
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

fn offset(chars: &[(usize, char)], index: usize, len: usize) -> usize {
    chars.get(index).map_or(len, |&(byte, _)| byte)
}

const fn infix(kind: TokenKind) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::Plus => Some((BinaryOp::Add, 1, 2)),
        TokenKind::Minus => Some((BinaryOp::Sub, 1, 2)),
        TokenKind::Star => Some((BinaryOp::Mul, 3, 4)),
        TokenKind::Slash => Some((BinaryOp::Div, 3, 4)),
        _ => None,
    }
}

struct Parser<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    tolerant: bool,
}

impl Parser<'_> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }

    fn expr(&mut self, min_bp: u8, depth: u8) -> Result<Expr, CalcError> {
        if depth > MAX_DEPTH {
            return Err(CalcError::NestingTooDeep);
        }
        let Some(token) = self.peek() else {
            if self.tolerant {
                let end = self.source.len();
                return Ok(Expr::Hole {
                    span: Span::new(end, end),
                });
            }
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
                // The tree shape is unchanged; only the rendered range grows so that the
                // parentheses the user typed are preserved on screen.
                inner.widened(Span::new(at, close.end))
            }
            TokenKind::CloseParen => {
                if self.tolerant {
                    // Display tolerance: a missing operand right before `)` (e.g. an empty
                    // denominator being edited, or a fresh nested fraction `(/)`) becomes an
                    // empty slot. The `)` is left unconsumed for the enclosing group; a stray
                    // `)` at top level is still rejected by the trailing-token check above.
                    Expr::Hole {
                        span: Span::new(at, at),
                    }
                } else {
                    return Err(CalcError::UnmatchedParen { at });
                }
            }
            // Display tolerance: a division with no left operand yet ("/8") gets an empty
            // numerator slot. The slash is left for the infix loop to consume.
            TokenKind::Slash if self.tolerant => Expr::Hole {
                span: Span::new(at, at),
            },
            _ => return Err(CalcError::ExpectedNumber { at }),
        };

        // Left-associative infix loop. Depth is not incremented here: a flat chain of two
        // hundred additions is not "deeply nested".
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
}

#[cfg(test)]
mod tests {
    use super::{TokenKind, lex, parse, parse_incomplete};
    use calc_domain::{BinaryOp, CalcError, Expr};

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

    /// Regression: unary plus is not in the grammar, so two operators in a row are a syntax
    /// error. An earlier version of the flat-chain test accidentally built "1+++…+1" and
    /// asserted it parsed; the parser was correct to reject it.
    #[test]
    fn consecutive_operators_are_rejected() {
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
    fn incomplete_parse_fills_a_missing_denominator_with_a_hole() {
        let expr = parse_incomplete("12+34/").unwrap();
        let Expr::Binary { op, rhs, .. } = expr else {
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
    fn incomplete_parse_keeps_strict_diagnostics() {
        assert_eq!(
            parse_incomplete("(2+3"),
            Err(CalcError::UnmatchedParen { at: 0 })
        );
        assert_eq!(
            parse_incomplete("2..3"),
            Err(CalcError::InvalidNumber { at: 0 })
        );
        assert_eq!(
            parse_incomplete("abc"),
            Err(CalcError::UnexpectedCharacter { at: 0 })
        );
        // Complete input parses identically to the strict parser.
        assert_eq!(parse_incomplete("2+3*4").unwrap(), parse("2+3*4").unwrap());
    }

    #[test]
    fn incomplete_parse_fills_a_missing_operand_before_a_close_paren() {
        // (2+) renders as 2 + an empty slot, not an error.
        let expr = parse_incomplete("(2+)").unwrap();
        assert!(matches!(
            expr,
            Expr::Binary {
                op: BinaryOp::Add,
                ..
            }
        ));
        // A fresh nested fraction inside parentheses: (/) is an empty fraction.
        let expr = parse_incomplete("(/)").unwrap();
        assert!(matches!(
            expr,
            Expr::Binary {
                op: BinaryOp::Div,
                ..
            }
        ));
        // Multi-level nesting inside groups parses with nested holes.
        assert!(parse_incomplete("6/(9/(/))").is_ok());
        assert!(parse_incomplete("(6+7)/(9*8)").is_ok());
    }

    #[test]
    fn stray_close_paren_is_still_rejected_when_tolerant() {
        assert_eq!(
            parse_incomplete(")"),
            Err(CalcError::UnmatchedParen { at: 0 })
        );
        assert_eq!(
            parse_incomplete("2+3)"),
            Err(CalcError::UnmatchedParen { at: 3 })
        );
        assert_eq!(
            parse_incomplete("(2+3"),
            Err(CalcError::UnmatchedParen { at: 0 })
        );
        // The strict parser is unchanged: a missing operand before ')' is still an error.
        assert_eq!(parse("(2+)"), Err(CalcError::UnmatchedParen { at: 3 }));
    }
}
