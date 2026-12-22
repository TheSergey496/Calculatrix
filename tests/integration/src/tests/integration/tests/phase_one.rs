//! End-to-end tests through the application layer only, exactly as the UI uses it.

use calc_application::{InputBuffer, Outcome, display_tokens, evaluate, submit};

fn shown(input: &str) -> String {
    calc_application::evaluate(input)
        .map(|value| format!("{value}"))
        .unwrap_or_else(|error| error.to_string())
}

#[test]
fn basic_arithmetic_through_the_application_layer() {
    assert!((evaluate("2+3").unwrap() - 5.0).abs() < f64::EPSILON);
    assert!((evaluate("10-4").unwrap() - 6.0).abs() < f64::EPSILON);
    assert!((evaluate("6*7").unwrap() - 42.0).abs() < f64::EPSILON);
    assert!((evaluate("9/3").unwrap() - 3.0).abs() < f64::EPSILON);
}

#[test]
fn operator_precedence_and_parentheses() {
    assert!((evaluate("2+3*4").unwrap() - 14.0).abs() < f64::EPSILON);
    assert!((evaluate("(2+3)*4").unwrap() - 20.0).abs() < f64::EPSILON);
    assert!((evaluate("2*(3+4*(5-1))").unwrap() - 38.0).abs() < f64::EPSILON);
    assert!((evaluate("100/5/2").unwrap() - 10.0).abs() < f64::EPSILON);
}

#[test]
fn unary_minus_and_decimals() {
    assert!((evaluate("-7").unwrap() + 7.0).abs() < f64::EPSILON);
    assert!((evaluate("2*-3").unwrap() + 6.0).abs() < f64::EPSILON);
    assert!((evaluate("-(2+3)*2").unwrap() + 10.0).abs() < f64::EPSILON);
    assert!((evaluate("0.1+0.2").unwrap() - 0.3).abs() < 1e-12);
    assert!((evaluate(".5*4").unwrap() - 2.0).abs() < f64::EPSILON);
}

#[test]
fn invalid_expressions_and_division_by_zero_are_errors_not_panics() {
    for input in ["", "2+", "(1+2", "1+2)", "2+*3", "abc", "2..3", "2 3"] {
        assert!(evaluate(input).is_err(), "{input:?} should be rejected");
    }
    assert!(evaluate("1/0").is_err());
    assert!(evaluate("5/(3-3)").is_err());
    assert!(shown("1/0").contains("Division by zero"));
}

#[test]
fn history_records_successes_and_failures_in_order() {
    let mut buffer = InputBuffer::new();
    let mut history = Vec::new();

    buffer.insert("2+3");
    assert_eq!(submit(&mut buffer, &mut history), None);
    buffer.insert("*2");
    assert_eq!(submit(&mut buffer, &mut history), None);
    buffer.clear();
    buffer.insert("1/0");
    assert!(submit(&mut buffer, &mut history).is_some());

    assert_eq!(history.len(), 3);
    assert_eq!(history[0].input, "2+3");
    assert_eq!(history[0].outcome, Outcome::Value("5".to_string()));
    assert_eq!(history[1].input, "5*2");
    assert_eq!(history[1].outcome, Outcome::Value("10".to_string()));
    assert_eq!(history[2].input, "1/0");
    assert!(history[2].outcome.is_error());
}

#[test]
fn editing_preserves_the_expression() {
    let mut buffer = InputBuffer::new();
    for key in ["1", "2", "+", "3"] {
        buffer.insert(key);
    }
    assert_eq!(buffer.text(), "12+3");
    buffer.backspace();
    assert_eq!(buffer.text(), "12+");
    buffer.toggle_sign();
    assert_eq!(buffer.text(), "-(12+)");
    buffer.clear();
    assert!(buffer.is_empty());
}

#[test]
fn display_tokens_round_trip_the_source_text() {
    let source = "12 + 3.5*(4-1)";
    let rebuilt: String = display_tokens(source)
        .iter()
        .map(|token| token.text.as_str())
        .collect();
    assert_eq!(rebuilt, source);
}