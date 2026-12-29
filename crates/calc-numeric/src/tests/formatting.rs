//! The rounding policy: default and configured precision, scientific notation round trips,
//! special values, and the invariant that the shown text and the rounded value agree (so
//! chaining from the displayed answer is lossless at that precision).

use super::support::{at, calc};
use crate::{evaluate, format_real, round_real};
use calc_domain::Precision;
use calc_parser::parse;

#[test]
fn decimals_and_default_rounding() {
    assert_eq!(calc("0.1+0.2").unwrap(), "0.3");
    assert_eq!(calc("10/4").unwrap(), "2.5");
    assert_eq!(calc(".5+.25").unwrap(), "0.75");
    assert_eq!(calc("5.").unwrap(), "5");
    assert_eq!(calc("1/3").unwrap(), "0.3333333333");
    assert_eq!(calc("1/8").unwrap(), "0.125");
    assert_eq!(calc("0-0").unwrap(), "0");
}

#[test]
fn precision_setting_changes_every_result() {
    assert_eq!(at("1/3", 0), "0");
    assert_eq!(at("1/3", 2), "0.33");
    assert_eq!(at("1/3", 6), "0.333333");
    assert_eq!(at("2/3", 4), "0.6667");
    assert_eq!(at("1/8", 2), "0.12");
    assert_eq!(at("123456789*1000000000", 3), "1.235e17");
    assert_eq!(at("1/8000000000", 4), "1.25e-10");
}

#[test]
fn rounded_value_and_shown_text_agree() {
    for input in ["0.1+0.2", "1/3", "2/3", "125*8", "1/8000000000"] {
        for decimals in [0u8, 2, 6, 10, 15] {
            let precision = Precision::new(decimals);
            let raw = evaluate(&parse(input).unwrap()).unwrap();
            let shown = format_real(raw, precision);
            let rounded = round_real(raw, precision);
            assert_eq!(
                format_real(rounded, precision),
                shown,
                "{input} @ {decimals}"
            );
            assert_eq!(evaluate(&parse(&shown).unwrap()).unwrap(), rounded);
        }
    }
}

#[test]
fn scientific_notation_round_trips() {
    assert_eq!(calc("1e3").unwrap(), "1000");
    assert_eq!(calc("2e-3").unwrap(), "0.002");
    let shown = calc("1/8000000000").unwrap();
    assert_eq!(calc(&shown).unwrap(), shown);
}

#[test]
fn formats_special_values() {
    let p = Precision::default();
    assert_eq!(format_real(f64::NAN, p), "undefined");
    assert_eq!(format_real(f64::INFINITY, p), "\u{221e}");
    assert_eq!(format_real(f64::NEG_INFINITY, p), "-\u{221e}");
    assert_eq!(format_real(-0.0, p), "0");
}
