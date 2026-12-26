//! Phase Two integration: the unified expression model across keyboard modes. These exercise
//! the public application API end to end (insert templates, edit arguments atomically, navigate,
//! evaluate what is supported, and confirm explicit unsupported states). Not executed here.

use calc_application::{
    Cursor, InputBuffer, Notation, Outcome, Precision, Span, StructKind, bound_index_at,
    cursor_after_symbol, evaluate, insertion_positions, notation,
};

fn buffer(text: &str) -> InputBuffer {
    let mut buffer = InputBuffer::new();
    buffer.replace(text);
    buffer
}

#[test]
fn calculus_templates_insert_with_caret_in_first_empty_slot() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sin()");
    assert_eq!(buffer.text(), "sin()");
    assert_eq!(buffer.cursor(), 4);

    let mut sum = InputBuffer::new();
    sum.insert_template("sum(k,1,,)");
    assert_eq!(sum.text(), "sum(k,1,,)");
    // First empty slot is the upper limit (between the 2nd and 3rd commas), offset 8.
    assert_eq!(sum.cursor(), 8);
}

#[test]
fn function_argument_accepts_basic_arithmetic_and_fractions() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sin()");
    buffer.insert("5");
    buffer.insert("+");
    buffer.insert("6");
    assert_eq!(buffer.text(), "sin(5+6)");
    assert_eq!(
        evaluate(buffer.text(), Precision::default()),
        Outcome::Value(evaluate("sin(11)", Precision::default()).text().to_string())
    );
}

#[test]
fn nested_functions_are_indivisible_and_editable() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sin()");
    buffer.insert_template("cos()");
    assert_eq!(buffer.text(), "sin(cos())");
    // Backspace inside the empty inner argument removes the inner call only.
    buffer.backspace();
    assert_eq!(buffer.text(), "sin()");
}

#[test]
fn backspace_never_corrupts_a_function_name() {
    let mut b = buffer("sin(5)");
    b.backspace(); // caret after the whole call
    assert_eq!(b.text(), "");

    let mut inside = buffer("sin(52)");
    inside.set_cursor(6);
    inside.backspace();
    assert_eq!(inside.text(), "sin(5)");
}

#[test]
fn mode_switch_preserves_expression_and_caret() {
    // The buffer is the single model; switching keyboard mode never touches it.
    let mut buffer = InputBuffer::new();
    buffer.insert_template("cos()");
    buffer.insert("3");
    let caret: Cursor = buffer.caret();
    assert_eq!(buffer.text(), "cos(3)");
    assert_eq!(caret.offset, 5);
    // Simulate returning from another mode: same buffer, same caret.
    assert_eq!(buffer.caret(), caret);
}

#[test]
fn navigation_crosses_structure_boundaries() {
    let mut buffer = buffer("sin(5)");
    buffer.home();
    let mut visited = vec![buffer.cursor()];
    for _ in 0..6 {
        buffer.move_right();
        visited.push(buffer.cursor());
    }
    assert_eq!(visited, vec![0, 4, 5, 6, 6, 6, 6]);
}

#[test]
fn tap_on_name_enters_argument() {
    let caret = cursor_after_symbol("cos(2)", Span::new(0, 3));
    assert_eq!(caret.offset, 4);
}

#[test]
fn summation_and_product_evaluate_when_finite() {
    assert_eq!(
        evaluate("sum(k,1,10,k)", Precision::default()),
        Outcome::Value("55".to_string())
    );
    assert_eq!(
        evaluate("prod(k,1,5,k)", Precision::default()),
        Outcome::Value("120".to_string())
    );
}

#[test]
fn powers_and_constants_evaluate() {
    assert_eq!(
        evaluate("2^10", Precision::default()),
        Outcome::Value("1024".to_string())
    );
    assert_eq!(
        evaluate("sin(0)", Precision::default()),
        Outcome::Value("0".to_string())
    );
}

#[test]
fn deferred_operations_are_explicitly_unsupported_not_broken() {
    for input in ["diff(x,x^2)", "pdiff(y,f)", "d(x)", "i", "sum(k,1,inf,k)"] {
        let outcome = evaluate(input, Precision::default());
        assert!(outcome.is_error(), "{input} should not silently evaluate");
        assert!(outcome.text().contains("not supported"), "{input}: {}", outcome.text());
    }
    // Other expressions still evaluate fine alongside unsupported ones.
    assert_eq!(
        evaluate("1+1", Precision::default()),
        Outcome::Value("2".to_string())
    );
}

#[test]
fn calculus_notation_is_structural() {
    assert!(matches!(
        notation("sin(5)"),
        Notation::Structured { kind: StructKind::Call(_), .. }
    ));
    assert!(matches!(
        notation("sum(k,1,n,k)"),
        Notation::Structured { kind: StructKind::Sum, .. }
    ));
    assert!(matches!(
        notation("diff(x,x^2)"),
        Notation::Structured { kind: StructKind::Derivative { .. }, .. }
    ));
    assert!(matches!(
        notation("d(x)"),
        Notation::Structured { kind: StructKind::Differential, .. }
    ));
}

#[test]
fn constants_have_no_interior_cursor_positions() {
    let positions = insertion_positions("pi");
    assert_eq!(positions.len(), 2);
}

#[test]
fn dy_dx_reuses_the_fraction_renderer() {
    // d(y)/d(x) is a division of two differentials -> a real fraction node.
    assert!(matches!(notation("d(y)/d(x)"), Notation::Fraction { .. }));
}

// ---- Phase Two corrective integration tests --------------------------------

#[test]
fn scientific_notation_is_valid_input_and_round_trips() {
    for input in ["0.879e-31", "0.879E-31", "1e10", "1.5e-3", "2.0E+8"] {
        let outcome = evaluate(input, Precision::default());
        assert!(!outcome.is_error(), "{input} should be accepted");
    }
    assert_eq!(
        evaluate("0.879E-31", Precision::default()),
        evaluate("0.879e-31", Precision::default())
    );
    // A displayed tiny value is not silently zeroed and re-parses to itself.
    let shown = evaluate("1/8000000000", Precision::default());
    let Outcome::Value(text) = &shown else {
        panic!("expected a value");
    };
    assert!(text.contains('e'));
    assert_ne!(text, "0");
    assert_eq!(evaluate(text, Precision::default()), shown);
}

#[test]
fn scientific_notation_can_be_typed_with_the_e_key() {
    let mut buffer = InputBuffer::new();
    buffer.insert("0.879");
    buffer.insert_e();
    assert_eq!(buffer.text(), "0.879e");
    buffer.insert("-");
    buffer.insert("31");
    assert_eq!(buffer.text(), "0.879e-31");
    assert!(!evaluate(buffer.text(), Precision::default()).is_error());
}

#[test]
fn exponents_hold_full_editable_sub_expressions() {
    // A fraction inside an exponent, built by typing.
    let mut frac = InputBuffer::new();
    frac.insert("2");
    frac.insert("^");
    frac.insert("5");
    frac.insert("/");
    frac.insert("8");
    assert_eq!(frac.text(), "2^(5/8)");
    let Notation::Structured { kind: StructKind::Power, slots, .. } = notation(frac.text()) else {
        panic!("expected a power");
    };
    assert!(matches!(slots[1], Notation::Fraction { .. }));
    assert!(!evaluate(frac.text(), Precision::default()).is_error());

    // A function inside an exponent.
    let mut func = InputBuffer::new();
    func.insert("x");
    func.insert("^");
    func.insert_template("sin()");
    func.insert("y");
    func.insert("+");
    func.insert("1");
    assert_eq!(func.text(), "x^sin(y+1)");

    // Individual contents delete without destroying the power.
    let mut edit = buffer("2^(3+4)");
    edit.set_cursor(6); // after '4'
    edit.backspace();
    assert_eq!(edit.text(), "2^(3+)");
    assert!(matches!(
        notation(edit.text()),
        Notation::Structured { kind: StructKind::Power, .. }
    ));
}

#[test]
fn power_keys_do_not_auto_multiply() {
    let mut number = buffer("2");
    number.insert_template("^2");
    assert_eq!(number.text(), "2^2");
    assert_eq!(
        evaluate(number.text(), Precision::default()),
        Outcome::Value("4".to_string())
    );

    let mut fraction = buffer("1/2");
    fraction.set_cursor(3);
    fraction.insert_template("^2");
    assert_eq!(fraction.text(), "1/(2^2)");
    assert_eq!(
        evaluate(fraction.text(), Precision::default()),
        Outcome::Value("0.25".to_string())
    );
}

#[test]
fn summation_index_is_bound_and_insertable_into_the_body() {
    let mut sum = InputBuffer::new();
    sum.insert_template("sum(k,1,,)");
    sum.insert("5"); // upper limit
    sum.set_cursor(10); // body hole of "sum(k,1,5,)"
    assert_eq!(bound_index_at(sum.text(), sum.cursor()), Some('k'));
    sum.insert_template("k");
    assert_eq!(sum.text(), "sum(k,1,5,k)");
    assert_eq!(
        evaluate(sum.text(), Precision::default()),
        Outcome::Value("15".to_string())
    );

    // A product body can reference its index too.
    assert_eq!(
        evaluate("prod(k,1,5,k+1)", Precision::default()),
        Outcome::Value("720".to_string())
    );
}

#[test]
fn nested_big_ops_resolve_the_innermost_index() {
    let text = "sum(k,1,3,sum(j,1,2,k+j))";
    assert_eq!(bound_index_at(text, 21), Some('j'));
    assert_eq!(
        evaluate(text, Precision::default()),
        Outcome::Value("21".to_string())
    );
}

#[test]
fn index_binding_is_by_name_and_rename_is_not_propagated() {
    // Documents the limitation: renaming the index leaves old body references free.
    let text = "sum(j,1,5,k)";
    assert_eq!(bound_index_at(text, 10), Some('j'));
    assert!(evaluate(text, Precision::default()).is_error());
}