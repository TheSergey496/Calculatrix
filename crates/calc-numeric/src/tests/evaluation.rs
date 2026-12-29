//! Core evaluation: arithmetic and precedence, powers and their domain errors, division by
//! zero and overflow, rejection of editing-only nodes, free variables, and the explicit
//! refusals for deferred calculus operations.

use super::support::calc;
use crate::evaluate;
use calc_domain::{CalcError, Expr, Span};
use calc_parser::parse;

#[test]
fn arithmetic_and_precedence() {
    assert_eq!(calc("2+3*4").unwrap(), "14");
    assert_eq!(calc("(2+3)*4").unwrap(), "20");
    assert_eq!(calc("2+3*4-6/2").unwrap(), "11");
    assert_eq!(calc("2*(3+4*(5-1))").unwrap(), "38");
    assert_eq!(calc("8/2/2").unwrap(), "2");
    assert_eq!(calc("10-3-2").unwrap(), "5");
}

#[test]
fn unary_minus() {
    assert_eq!(calc("-2+3").unwrap(), "1");
    assert_eq!(calc("2*-3").unwrap(), "-6");
    assert_eq!(calc("-(2+3)*2").unwrap(), "-10");
    assert_eq!(calc("--5").unwrap(), "5");
    assert_eq!(calc("3.5*-2").unwrap(), "-7");
}

#[test]
fn powers_evaluate_with_correct_precedence() {
    assert_eq!(calc("2^10").unwrap(), "1024");
    assert_eq!(calc("-2^2").unwrap(), "-4");
    assert_eq!(calc("2^3^2").unwrap(), "512");
    assert_eq!(calc("9^0.5").unwrap(), "3");
    assert_eq!(calc("2^-2").unwrap(), "0.25");
}

#[test]
fn power_domain_errors() {
    assert_eq!(calc("(-8)^0.5"), Err(CalcError::Undefined));
    assert_eq!(calc("0^-1"), Err(CalcError::Overflow));
}

#[test]
fn division_by_zero_and_overflow() {
    assert_eq!(calc("1/0"), Err(CalcError::DivisionByZero { at: 1 }));
    assert_eq!(calc("2/0*3"), Err(CalcError::DivisionByZero { at: 1 }));
    assert_eq!(calc("1e308*10"), Err(CalcError::Overflow));
}

#[test]
fn editing_only_nodes_are_not_values() {
    let point = Span::new(0, 0);
    assert!(evaluate(&Expr::Hole { span: point }).is_err());
    assert!(evaluate(&Expr::Invalid { span: point }).is_err());
    assert!(
        evaluate(&Expr::Seq {
            items: vec![Expr::Number {
                value: 1.0,
                span: point
            }],
            span: point,
        })
        .is_err()
    );
}

#[test]
fn free_variables_are_unknown_until_bound() {
    assert!(matches!(
        evaluate(&parse("x+1").unwrap()),
        Err(CalcError::UnknownVariable { .. })
    ));
    assert_eq!(calc("sum(k,1,3,k)").unwrap(), "6");
}

#[test]
fn deferred_calculus_operations_are_explicitly_unsupported() {
    for input in ["diff(x,x^2)", "pdiff(y,f)", "d(x)", "i", "2*i"] {
        assert!(
            matches!(
                evaluate(&parse(input).unwrap()),
                Err(CalcError::Unsupported { .. })
            ),
            "{input:?} should be explicitly unsupported"
        );
    }
}
