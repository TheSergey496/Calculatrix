//! Finite summation/product expansion: values, bound validation, the term-count guard, and
//! nested binders with distinct indices.

use super::support::calc;
use crate::evaluate;
use calc_domain::CalcError;
use calc_parser::parse;

#[test]
fn finite_summation_and_product_evaluate() {
    assert_eq!(calc("sum(k,1,10,k)").unwrap(), "55");
    assert_eq!(calc("sum(k,1,4,k^2)").unwrap(), "30");
    assert_eq!(calc("prod(k,1,5,k)").unwrap(), "120");
    assert_eq!(calc("sum(k,0,3,2^k)").unwrap(), "15");
    assert_eq!(calc("sum(k,1,100,1/k^2)").unwrap(), "1.6349839002");
}

#[test]
fn summation_bounds_are_validated() {
    assert_eq!(calc("sum(k,1,0,k)"), Err(CalcError::InvalidBounds));
    assert_eq!(calc("sum(k,1.5,3,k)"), Err(CalcError::InvalidBounds));
    assert_eq!(calc("sum(k,1,1000000,k)"), Err(CalcError::TooManyTerms));
    assert!(matches!(
        evaluate(&parse("sum(k,1,inf,k)").unwrap()),
        Err(CalcError::Unsupported { .. })
    ));
}

#[test]
fn nested_sums_with_distinct_indices_evaluate() {
    assert_eq!(calc("sum(k,1,10,sum(n,1,k,k*n))").unwrap(), "1705");
    assert_eq!(calc("prod(k,1,4,prod(n,1,2,k+n))").unwrap(), "43200");
}
