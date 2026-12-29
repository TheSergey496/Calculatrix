//! Evaluation outcomes through the application seam: supported calculus computes, deferred
//! operations report explicit errors instead of pretending to produce a value.

use crate::{Outcome, Precision, evaluate};

#[test]
fn evaluate_reports_unsupported_for_derivatives() {
    let outcome = evaluate("diff(x,x^2)", Precision::default());
    assert!(outcome.is_error());
    assert!(outcome.text().contains("not supported"));
}

#[test]
fn evaluate_computes_finite_sum() {
    assert_eq!(
        evaluate("sum(k,1,10,k)", Precision::default()),
        Outcome::Value("55".to_string())
    );
}

#[test]
fn power_and_trig_evaluate_through_application() {
    assert_eq!(
        evaluate("2^10", Precision::default()),
        Outcome::Value("1024".to_string())
    );
    assert_eq!(
        evaluate("sin(0)", Precision::default()),
        Outcome::Value("0".to_string())
    );
    assert_eq!(
        evaluate("sin(pi)", Precision::default()),
        Outcome::Value("0".to_string())
    );
}
