//! Trigonometry: radian evaluation, the exact special-angle engine (table values, large
//! multiples, quadrant signs, precise domain errors), and the critical preservation rules —
//! genuinely tiny values and nearby non-special angles are never snapped.

use super::support::{calc, value};
use crate::evaluate;
use calc_domain::CalcError;
use calc_parser::parse;

#[test]
fn constants_and_trig_evaluate_in_radians() {
    assert!((value("pi") - std::f64::consts::PI).abs() < 1e-12);
    assert!((value("e") - std::f64::consts::E).abs() < 1e-12);
    assert!(value("sin(0)").abs() < 1e-12);
    assert!((value("cos(0)") - 1.0).abs() < 1e-12);
    assert!((value("sin(pi/2)") - 1.0).abs() < 1e-9);
    assert!((value("tan(pi/4)") - 1.0).abs() < 1e-9);
    assert!((value("asin(1)") - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert!((value("atan(1)") - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
}

#[test]
fn reciprocal_trig_and_domain_errors() {
    assert!((value("sec(0)") - 1.0).abs() < 1e-12);
    assert!((value("csc(pi/2)") - 1.0).abs() < 1e-9);
    assert!(matches!(
        evaluate(&parse("cot(0)").unwrap()),
        Err(CalcError::DivisionByZero { .. })
    ));
    assert_eq!(calc("asin(2)"), Err(CalcError::Undefined));
    assert_eq!(calc("asec(0.5)"), Err(CalcError::Undefined));
}

#[test]
fn sin_pi_is_exactly_zero() {
    assert_eq!(calc("sin(pi)").unwrap(), "0");
    assert_eq!(value("sin(pi)"), 0.0);
    assert_eq!(calc("sin(0)").unwrap(), "0");
    assert_eq!(calc("cos(pi)").unwrap(), "-1");
    assert_eq!(calc("cos(0)").unwrap(), "1");
}

#[test]
fn classic_special_angles_are_exact() {
    assert_eq!(value("sin(pi/2)"), 1.0);
    assert_eq!(value("cos(pi/2)"), 0.0);
    assert_eq!(value("sin(pi/6)"), 0.5);
    assert_eq!(value("cos(pi/3)"), 0.5);
    assert_eq!(value("tan(pi/4)"), 1.0);
    assert_eq!(value("sin(2*pi)"), 0.0);
    assert_eq!(value("cos(2*pi)"), 1.0);
    assert_eq!(value("sin(-pi)"), 0.0);
    assert_eq!(value("cos(-pi)"), -1.0);
    assert!((value("sin(pi/4)") - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-15);
    assert!((value("cos(pi/6)") - 0.866_025_403_784_438_6).abs() < 1e-15);
}

#[test]
fn large_multiples_reduce_exactly() {
    assert_eq!(value("sin(100*pi)"), 0.0);
    assert_eq!(value("cos(1000*pi)"), 1.0);
    assert_eq!(value("sin(100*pi+pi/2)"), 1.0);
    assert_eq!(value("sin(pi+pi)"), 0.0);
}

#[test]
fn undefined_and_zero_reciprocal_angles_are_exact() {
    assert!(matches!(
        evaluate(&parse("tan(pi/2)").unwrap()),
        Err(CalcError::Undefined)
    ));
    assert!(matches!(
        evaluate(&parse("cot(pi)").unwrap()),
        Err(CalcError::DivisionByZero { .. })
    ));
    assert!(matches!(
        evaluate(&parse("sec(pi/2)").unwrap()),
        Err(CalcError::DivisionByZero { .. })
    ));
    assert_eq!(value("csc(pi/2)"), 1.0);
}

#[test]
fn genuinely_tiny_values_are_preserved() {
    let tiny = value("sin(1e-16)");
    assert!(tiny > 0.0 && tiny < 1e-15, "sin(1e-16) = {tiny}");
    assert_eq!(value("sin(1e-300)"), 1e-300);
    let tiny_pi = value("sin(1e-300*pi)");
    assert!(tiny_pi > 0.0, "sin(1e-300*pi) = {tiny_pi}");
    assert_ne!(calc("1/8000000000").unwrap(), "0");
}

#[test]
fn nearby_non_special_angles_are_not_snapped() {
    let v = value("sin(3.14159)");
    assert!(v > 1e-6, "sin(3.14159) = {v}");
    let w = value("sin(0.33*pi)");
    assert!((w - (0.33 * std::f64::consts::PI).sin()).abs() < 1e-12);
    assert_ne!(value("cos(3.14)"), -1.0);
}

#[test]
fn inverse_special_values_are_exact() {
    assert_eq!(value("asin(0)"), 0.0);
    assert_eq!(value("asin(1)"), std::f64::consts::FRAC_PI_2);
    assert_eq!(value("acos(1)"), 0.0);
    assert_eq!(value("atan(0)"), 0.0);
    assert!((value("asin(0.5)") - std::f64::consts::FRAC_PI_6).abs() < 1e-15);
    assert!((value("acos(0.5)") - std::f64::consts::FRAC_PI_3).abs() < 1e-15);
    assert!((value("atan(1)") - std::f64::consts::FRAC_PI_4).abs() < 1e-15);
    let v = value("asin(0.5000000001)");
    assert!((v - 0.500_000_000_1_f64.asin()).abs() < 1e-15);
}
