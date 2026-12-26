//! End-to-end tests through the application layer only, exactly as the UI uses it.

use calc_application::{
    Cursor, HistoryEntry, InputBuffer, Notation, Outcome, Precision, Span, cursor_after_symbol,
    editable_notation, evaluate_value, notation, recall, recall_result, submit,
};

const LIMIT: usize = 200;
const P: Precision = Precision::DEFAULT;

/// `evaluate_value` rounds to `P` (10 decimal places by default). A non-terminating exact value
/// can therefore differ from the rounded result by up to half a unit in the last place (5e-11).
/// This tolerance absorbs that rounding plus float slack, while staying far below any real
/// arithmetic/precedence mistake. Exact/terminating values still compare within `f64::EPSILON`.
const ROUNDING_TOL: f64 = 1e-9;

fn flatten(node: &Notation, out: &mut String) {
    match node {
        Notation::Text { text, .. } => out.push_str(text),
        Notation::Caret => out.push('|'),
        Notation::Row(parts) => {
            for part in parts {
                flatten(part, out);
            }
        }
        Notation::Fraction {
            numerator,
            denominator,
            ..
        } => {
            out.push('(');
            flatten(numerator, out);
            out.push_str(")/(");
            flatten(denominator, out);
            out.push(')');
        }
        Notation::Structured { slots, .. } => {
            for slot in slots {
                flatten(slot, out);
            }
        }
    }
}

fn rendered(node: &Notation) -> String {
    let mut out = String::new();
    flatten(node, &mut out);
    out
}

/// Compare the rounded `evaluate_value` result against an exact value, allowing for the default
/// precision's rounding (see `ROUNDING_TOL`).
fn assert_value(input: &str, exact: f64) {
    let actual = evaluate_value(input, P).unwrap();
    assert!(
        (actual - exact).abs() < ROUNDING_TOL,
        "{input:?}: got {actual}, exact {exact}"
    );
}

#[test]
fn arithmetic_precedence_parentheses_and_unary_minus() {
    assert!((evaluate_value("2+3*4", P).unwrap() - 14.0).abs() < f64::EPSILON);
    assert!((evaluate_value("(2+3)*4", P).unwrap() - 20.0).abs() < f64::EPSILON);
    assert!((evaluate_value("2*(3+4*(5-1))", P).unwrap() - 38.0).abs() < f64::EPSILON);
    assert!((evaluate_value("-7", P).unwrap() + 7.0).abs() < f64::EPSILON);
    assert!((evaluate_value("2*-3", P).unwrap() + 6.0).abs() < f64::EPSILON);
    assert!((evaluate_value(".5*4", P).unwrap() - 2.0).abs() < f64::EPSILON);
}

#[test]
fn invalid_expressions_and_division_by_zero_are_errors() {
    for input in [
        "", "2+", "(1+2", "1+2)", "2+*3", "abc", "2..3", "2 3", "1/0", "5/(3-3)",
    ] {
        assert!(
            evaluate_value(input, P).is_err(),
            "{input:?} should be rejected"
        );
    }
    assert!(
        evaluate_value("1/0", P)
            .unwrap_err()
            .to_string()
            .contains("Division by zero")
    );
}

#[test]
fn every_result_is_rounded_to_the_configured_precision() {
    let two = Precision::new(2);
    assert!((evaluate_value("1/3", two).unwrap() - 0.33).abs() < 1e-12);
    assert!((evaluate_value("2/3", two).unwrap() - 0.67).abs() < 1e-12);
    assert!((evaluate_value("1/3", Precision::new(0)).unwrap() - 0.0).abs() < f64::EPSILON);

    let mut buffer = InputBuffer::new();
    let mut history = Vec::new();
    buffer.insert("1/3");
    submit(&mut buffer, &mut history, LIMIT, two);
    assert_eq!(buffer.text(), "0.33");
    buffer.insert("*3");
    submit(&mut buffer, &mut history, LIMIT, two);
    assert_eq!(buffer.text(), "0.99");
}

#[test]
fn copying_an_answer_copies_its_visible_form() {
    let mut buffer = InputBuffer::new();
    let mut history = Vec::new();
    buffer.insert("125*8");
    submit(&mut buffer, &mut history, LIMIT, P);
    buffer.clear();
    recall_result(&mut buffer, &history, 0);
    assert_eq!(buffer.text(), history[0].outcome.text());
    assert_eq!(buffer.text(), "1000");
    buffer.insert("+250");
    submit(&mut buffer, &mut history, LIMIT, P);
    assert_eq!(buffer.text(), "1250");

    buffer.clear();
    buffer.insert("1/3");
    submit(&mut buffer, &mut history, LIMIT, P);
    let shown = history.last().unwrap().outcome.text().to_string();
    buffer.clear();
    recall_result(&mut buffer, &history, history.len() - 1);
    assert_eq!(buffer.text(), shown);
    assert_eq!(shown, "0.3333333333");
}

#[test]
fn clicking_an_expression_still_loads_the_expression() {
    let mut buffer = InputBuffer::new();
    let mut history = Vec::new();
    buffer.insert("125*8");
    submit(&mut buffer, &mut history, LIMIT, P);
    buffer.clear();
    recall(&mut buffer, &history, 0);
    assert_eq!(buffer.text(), "125*8");
}

#[test]
fn cursor_can_be_placed_anywhere_and_edits_follow_it() {
    let mut buffer = InputBuffer::new();
    buffer.insert("125*8");
    buffer.set_cursor(3);
    assert_eq!(buffer.cursor(), 3);
    buffer.insert("+1");
    assert_eq!(buffer.text(), "125+1*8");
    buffer.move_left();
    buffer.move_left();
    buffer.backspace();
    assert_eq!(buffer.text(), "12+1*8");
    buffer.home();
    assert_eq!(buffer.cursor(), 0);
    buffer.end();
    assert_eq!(buffer.cursor(), buffer.text().len());
    assert_eq!(rendered(&editable_notation("12+3", 2)), "12|+3");
}

#[test]
fn history_limit_keeps_newest_and_never_trims_the_active_expression() {
    let mut history = Vec::new();
    let mut buffer = InputBuffer::new();
    for index in 1..=10 {
        buffer.clear();
        buffer.insert(&format!("{index}*1"));
        submit(&mut buffer, &mut history, 4, P);
        assert_eq!(buffer.text(), index.to_string());
    }
    let inputs: Vec<&str> = history.iter().map(|entry| entry.input.as_str()).collect();
    assert_eq!(inputs, vec!["7*1", "8*1", "9*1", "10*1"]);
}

#[test]
fn error_entries_have_no_copyable_answer() {
    let history = vec![HistoryEntry {
        input: "1/0".to_string(),
        outcome: Outcome::Error("Division by zero at position 2".to_string()),
    }];
    let mut buffer = InputBuffer::new();
    buffer.insert("9");
    recall_result(&mut buffer, &history, 0);
    assert_eq!(buffer.text(), "9");
}

#[test]
fn fractions_render_vertically_for_short_and_long_operands() {
    assert!(matches!(notation("1/2"), Notation::Fraction { .. }));
    assert_eq!(rendered(&notation("1/2")), "(1)/(2)");
    // Redundant grouping parentheses are stripped for display; the source keeps them.
    assert_eq!(
        rendered(&notation("(123456+7)/(89*10)")),
        "(123456+7)/(89*10)"
    );
    assert_eq!(rendered(&notation("1/2/3")), "((1)/(2))/(3)");
    // Expected value is already rounded to the default precision; 1e-8 covers it.
    assert!((evaluate_value("(123456+7)/(89*10)", P).unwrap() - 138.722_471_910_1).abs() < 1e-8);
}

#[test]
fn fraction_is_created_immediately_with_empty_denominator() {
    assert!(matches!(notation("125/"), Notation::Fraction { .. }));
    assert_eq!(rendered(&notation("125/")), "(125)/()");
    assert_eq!(rendered(&editable_notation("125/", 4)), "(125)/(|)");
    assert_eq!(rendered(&notation("12+34/")), "12+(34)/()");
    assert_eq!(rendered(&editable_notation("12+34/", 6)), "12+(34)/(|)");
}

#[test]
fn cursor_traverses_every_fraction_position_and_can_leave() {
    let mut buffer = InputBuffer::new();
    buffer.replace("123/456");
    buffer.home();
    assert!(buffer.at_start());
    // before fraction, before 1, 1|2, 2|3, after 3, before 4, 4|5, 5|6, after 6, after fraction
    let mut offsets = vec![buffer.cursor()];
    for _ in 0..9 {
        buffer.move_right();
        offsets.push(buffer.cursor());
    }
    assert_eq!(offsets, vec![0, 0, 1, 2, 3, 4, 5, 6, 7, 7]);
    assert!(buffer.at_end());
    for _ in 0..9 {
        buffer.move_left();
    }
    assert!(buffer.at_start());
}

#[test]
fn fractions_hold_full_expressions_in_both_regions() {
    assert_value("(6+7)/(9*8)", 13.0 / 72.0);
    assert_value("6/(9+3)", 0.5);
    assert_value("(6+7)/9", 13.0 / 9.0);
    assert_value("6/(9*8)", 1.0 / 12.0);
    assert_value("((6+7)*3)/(9*(8-2))", 39.0 / 54.0);
    // Grouping parens are stripped for display only; the fraction stays vertical.
    assert_eq!(rendered(&notation("(6+7)/(9*8)")), "(6+7)/(9*8)");
    assert_eq!(rendered(&notation("6/(9+3)")), "(6)/(9+3)");
}

#[test]
fn editing_a_fraction_grows_its_regions_without_recreating_it() {
    let mut buffer = InputBuffer::new();
    buffer.insert("6");
    buffer.insert("/");
    buffer.insert("9");
    assert_eq!(buffer.text(), "6/9");
    // Grow the numerator: 6 -> 6+7.
    buffer.set_cursor(1);
    buffer.insert("+");
    buffer.insert("7");
    assert_eq!(buffer.text(), "(6+7)/9");
    // Grow the denominator: 9 -> 9*8.
    buffer.set_cursor(7);
    buffer.insert("*");
    buffer.insert("8");
    assert_eq!(buffer.text(), "(6+7)/(9*8)");
    assert_eq!(rendered(&notation(buffer.text())), "(6+7)/(9*8)");
    let mut history = Vec::new();
    submit(&mut buffer, &mut history, LIMIT, P);
    // The submitted answer is the rounded display text; allow for that rounding.
    assert!((buffer.text().parse::<f64>().unwrap() - 13.0 / 72.0).abs() < ROUNDING_TOL);
    assert!(!history[0].outcome.is_error());
}

#[test]
fn nested_fractions_evaluate_and_keep_their_structure() {
    assert_value("6/(9/(1/2))", 1.0 / 3.0);
    assert_eq!(rendered(&notation("6/(9/(1/2))")), "(6)/((9)/((1)/(2)))");
    // A nested fraction created inside the numerator of an existing fraction.
    assert_eq!(rendered(&notation("6//9")), "((6)/())/(9)");
    // A nested fraction created inside the denominator.
    assert_eq!(rendered(&notation("6/(9/)")), "(6)/((9)/())");
}

#[test]
fn nested_division_by_zero_is_still_an_error() {
    assert!(evaluate_value("6/(9*0)", P).is_err());
    assert!(evaluate_value("(6+7)/0", P).is_err());
    assert!(evaluate_value("6/(9/(1/0))", P).is_err());
}

#[test]
fn edited_fraction_text_round_trips() {
    let mut buffer = InputBuffer::new();
    buffer.insert("6");
    buffer.insert("/");
    buffer.insert("9");
    buffer.set_cursor(1);
    buffer.insert("+7");
    buffer.set_cursor(7);
    buffer.insert("*8");
    let text = buffer.text().to_string();
    assert_eq!(text, "(6+7)/(9*8)");

    // The source text is the serialization: loading it back preserves structure and value.
    let mut other = InputBuffer::new();
    other.replace(&text);
    assert_eq!(other.text(), text);
    assert_eq!(
        rendered(&notation(&text)),
        rendered(&notation(other.text()))
    );
    assert_value(&text, 13.0 / 72.0);
}

#[test]
fn malformed_input_keeps_structured_rendering() {
    // The fraction must survive a malformed tail; no collapse to a plain string.
    assert_eq!(rendered(&notation("5/6 ++++")), "(5)/(6) ++++");
    assert_eq!(rendered(&notation("5/(6+")), "(5)/((6+)");
    assert_eq!(rendered(&notation("(5/6)/(+)")), "((5)/(6))/(+)");
    assert_eq!(rendered(&notation("(5+6")), "(5+6");
    assert_eq!(rendered(&notation("()")), "()");
    assert_eq!(rendered(&notation("5/")), "(5)/()");
    assert_eq!(rendered(&notation("/5")), "()/(5)");
    // Every operator character is still present in the rendered output.
    assert_eq!(rendered(&notation("5/6 ++++")).matches('+').count(), 4);
}

#[test]
fn incomplete_expression_remains_editable_and_evaluates_when_completed() {
    let mut buffer = InputBuffer::new();
    buffer.replace("(5+6)/(7*8)");
    assert_value(buffer.text(), 11.0 / 56.0);
    // Delete part of the numerator; it stays a fraction with an incomplete numerator.
    buffer.replace("(5+)/(7*8)");
    assert_eq!(rendered(&notation(buffer.text())), "(5+)/(7*8)");
    assert!(evaluate_value(buffer.text(), P).is_err());
    // Complete it again without losing the structure.
    buffer.replace("(5+6)/(7*8)");
    assert_eq!(rendered(&notation(buffer.text())), "(5+6)/(7*8)");
    assert_value(buffer.text(), 11.0 / 56.0);
}

#[test]
fn tapping_a_symbol_places_the_cursor_after_it() {
    // Acceptance table for `15 + 16`.
    assert_eq!(
        cursor_after_symbol("15 + 16", Span::new(0, 1)),
        Cursor::at(1)
    );
    assert_eq!(
        cursor_after_symbol("15 + 16", Span::new(1, 2)),
        Cursor::at(2)
    );
    assert_eq!(
        cursor_after_symbol("15 + 16", Span::new(3, 4)),
        Cursor::at(4)
    );
    assert_eq!(
        cursor_after_symbol("15 + 16", Span::new(5, 6)),
        Cursor::at(6)
    );
    assert_eq!(
        cursor_after_symbol("15 + 16", Span::new(6, 7)),
        Cursor::at(7)
    );
    // Inside a fraction the caret stays in the tapped region, after the symbol.
    assert_eq!(
        cursor_after_symbol("1+23/45", Span::new(3, 4)),
        Cursor::at(4)
    );
    assert_eq!(
        cursor_after_symbol("1+23/45", Span::new(6, 7)),
        Cursor::at(7)
    );
}
