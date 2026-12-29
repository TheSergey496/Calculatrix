//! The strict evaluation contract: precedence, associativity, span coverage, precise
//! diagnostics, and the depth guard (flat chains allowed, deep nesting refused).

use super::support::left_spine_len;
use crate::parse;
use calc_domain::{BigOpKind, BinaryOp, CalcError, Constant, DerivKind, Expr, Function};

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
