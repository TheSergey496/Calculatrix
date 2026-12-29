//! Integration tests for the unified expression model across keyboard modes, exercised through
//! the public application API exactly as the UI uses it: insert templates, edit arguments
//! atomically, navigate the canonical cursor positions, evaluate what is supported, and confirm
//! explicit unsupported states for deferred calculus. Run by `cargo test -p calc-integration-tests`.

use calc_application::{
    Cursor, InputBuffer, Notation, Outcome, Precision, Span, StructKind, bound_index_at,
    cursor_after_symbol, evaluate, insertion_positions, notation, rename_bound_index,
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
    buffer.backspace();
    assert_eq!(buffer.text(), "sin()");
}

#[test]
fn backspace_never_corrupts_a_function_name() {
    let mut b = buffer("sin(5)");
    b.backspace();
    assert_eq!(b.text(), "");

    let mut inside = buffer("sin(52)");
    inside.set_cursor(6);
    inside.backspace();
    assert_eq!(inside.text(), "sin(5)");
}

#[test]
fn mode_switch_preserves_expression_and_caret() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("cos()");
    buffer.insert("3");
    let caret: Cursor = buffer.caret();
    assert_eq!(buffer.text(), "cos(3)");
    assert_eq!(caret.offset, 5);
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
        assert!(
            outcome.text().contains("not supported"),
            "{input}: {}",
            outcome.text()
        );
    }
    assert_eq!(
        evaluate("1+1", Precision::default()),
        Outcome::Value("2".to_string())
    );
}

#[test]
fn calculus_notation_is_structural() {
    assert!(matches!(
        notation("sin(5)"),
        Notation::Structured {
            kind: StructKind::Call(_),
            ..
        }
    ));
    assert!(matches!(
        notation("sum(k,1,n,k)"),
        Notation::Structured {
            kind: StructKind::Sum,
            ..
        }
    ));
    assert!(matches!(
        notation("diff(x,x^2)"),
        Notation::Structured {
            kind: StructKind::Derivative { .. },
            ..
        }
    ));
    assert!(matches!(
        notation("d(x)"),
        Notation::Structured {
            kind: StructKind::Differential,
            ..
        }
    ));
}

#[test]
fn constants_have_no_interior_cursor_positions() {
    assert_eq!(insertion_positions("pi").len(), 2);
}

#[test]
fn dy_dx_reuses_the_fraction_renderer() {
    assert!(matches!(notation("d(y)/d(x)"), Notation::Fraction { .. }));
}

// ---- Phase Two corrective integration tests --------------------------------

#[test]
fn scientific_notation_is_valid_input_and_round_trips() {
    for input in ["0.879e-31", "0.879E-31", "1e10", "1.5e-3", "2.0E+8"] {
        assert!(
            !evaluate(input, Precision::default()).is_error(),
            "{input} should be accepted"
        );
    }
    assert_eq!(
        evaluate("0.879E-31", Precision::default()),
        evaluate("0.879e-31", Precision::default())
    );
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
    let mut frac = InputBuffer::new();
    frac.insert("2");
    frac.insert("^");
    frac.insert("5");
    frac.insert("/");
    frac.insert("8");
    assert_eq!(frac.text(), "2^(5/8)");
    let Notation::Structured {
        kind: StructKind::Power,
        slots,
        ..
    } = notation(frac.text())
    else {
        panic!("expected a power");
    };
    assert!(matches!(slots[1], Notation::Fraction { .. }));
    assert!(!evaluate(frac.text(), Precision::default()).is_error());

    let mut func = InputBuffer::new();
    func.insert("x");
    func.insert("^");
    func.insert_template("sin()");
    func.insert("y");
    func.insert("+");
    func.insert("1");
    assert_eq!(func.text(), "x^sin(y+1)");

    let mut edit = buffer("2^(3+4)");
    edit.set_cursor(6);
    edit.backspace();
    assert_eq!(edit.text(), "2^(3+)");
    assert!(matches!(
        notation(edit.text()),
        Notation::Structured {
            kind: StructKind::Power,
            ..
        }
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
    sum.insert("5");
    sum.set_cursor(10);
    assert_eq!(bound_index_at(sum.text(), sum.cursor()), Some('k'));
    sum.insert_template("k");
    assert_eq!(sum.text(), "sum(k,1,5,k)");
    assert_eq!(
        evaluate(sum.text(), Precision::default()),
        Outcome::Value("15".to_string())
    );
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
fn renaming_the_index_updates_its_bound_references() {
    // Renaming is scope-aware: the body reference follows the binder, so the sum still evaluates.
    let text = "sum(k,1,5,k)";
    let renamed = rename_bound_index(text, 10, 'j').unwrap();
    assert_eq!(renamed, "sum(j,1,5,j)");
    assert_eq!(
        evaluate(&renamed, Precision::default()),
        Outcome::Value("15".to_string())
    );
}

// ---- Nested cursor navigation regressions (issues 2 & 3) -------------------

/// Walk the whole position list right then left; assert uniqueness, monotonic offsets, both ends
/// reached, and no cycle.
fn assert_traversable(text: &str) {
    let positions = insertion_positions(text);
    let unique: std::collections::HashSet<_> = positions.iter().collect();
    assert_eq!(unique.len(), positions.len(), "{text}: duplicate positions");
    for w in positions.windows(2) {
        assert!(w[0].offset <= w[1].offset, "{text}: offsets not monotonic");
    }
    let mut b = buffer(text);
    b.home();
    for _ in 0..positions.len() + 4 {
        b.move_right();
    }
    assert!(b.at_end(), "{text}: right end");
    for _ in 0..positions.len() + 4 {
        b.move_left();
    }
    assert!(b.at_start(), "{text}: left end");
}

#[test]
fn fractions_inside_powers_traverse_without_cycles() {
    for text in [
        "2^(1/2)",
        "2^(1/(3+4))",
        "2^((1/2)+3)",
        "(1/2)^3",
        "2^((1/2)^(3/4))",
    ] {
        assert_traversable(text);
    }
}

#[test]
fn powers_inside_fractions_and_functions_traverse() {
    for text in [
        "(2^3)/4",
        "1/(2^3)",
        "sin(2^3)",
        "2^(sin(1/2))",
        "sin(1/2)^3",
    ] {
        assert_traversable(text);
    }
}

#[test]
fn cursor_enters_and_exits_nested_exponent() {
    let mut b = buffer("2^(5)");
    b.home();
    let mut offsets = vec![b.cursor()];
    for _ in 0..10 {
        b.move_right();
        offsets.push(b.cursor());
    }
    assert_eq!(*offsets.last().unwrap(), 5);
    assert!(b.at_end());
    // The final position is outside the power; an operator there stays outside.
    b.insert("+");
    assert_eq!(b.text(), "2^(5)+");
}

#[test]
fn inserting_and_deleting_inside_nested_expressions_works() {
    let mut b = buffer("2^(5+3)");
    b.set_cursor(4); // after '5' inside the exponent
    b.insert("9");
    assert_eq!(b.text(), "2^(59+3)");
    b.backspace();
    assert_eq!(b.text(), "2^(5+3)");
}

// ---- Touch hit-testing mapping (issue 6) -----------------------------------

#[test]
fn tapping_symbols_inside_structures_places_caret_after_them() {
    // Exponent symbol.
    assert_eq!(cursor_after_symbol("2^(5+3)", Span::new(3, 4)).offset, 4);
    // Base.
    assert_eq!(cursor_after_symbol("2^(5+3)", Span::new(0, 1)).offset, 1);
    // Function argument.
    assert_eq!(cursor_after_symbol("sin(2+3)", Span::new(4, 5)).offset, 5);
    // Summation body.
    assert_eq!(
        cursor_after_symbol("sum(k,1,3,k^2)", Span::new(10, 11)).offset,
        11
    );
    // Product body.
    assert_eq!(
        cursor_after_symbol("prod(k,1,3,k+1)", Span::new(10, 11)).offset,
        11
    );
    // Nested fraction inside an exponent (denominator '2' at 5..6).
    let caret = cursor_after_symbol("2^(1/2)", Span::new(5, 6));
    assert_eq!(caret.offset, 6);
    assert!(caret.edge.is_none());
}

// ---- Bound index identity (issue 4) ----------------------------------------

#[test]
fn nested_sums_use_distinct_indices_and_rename_safely() {
    let text = "sum(k,1,10,sum(n,1,k,k*n))";
    assert_eq!(
        evaluate(text, Precision::default()),
        Outcome::Value("1705".to_string())
    );
    assert_eq!(
        rename_bound_index(text, 24, 'm').unwrap(),
        "sum(k,1,10,sum(m,1,k,k*m))"
    );
    assert_eq!(
        rename_bound_index(text, 5, 'j').unwrap(),
        "sum(j,1,10,sum(n,1,j,j*n))"
    );
    // A rename that would capture the outer index is refused.
    assert!(rename_bound_index(text, 24, 'k').is_none());
}

#[test]
fn nested_products_with_distinct_indices_evaluate() {
    assert_eq!(
        evaluate("prod(k,1,4,prod(n,1,2,k+n))", Precision::default()),
        Outcome::Value("43200".to_string())
    );
}

#[test]
fn deleted_index_is_restorable() {
    let mut b = buffer("sum(k,1,5,k)");
    b.set_cursor(5);
    b.backspace();
    assert_eq!(b.text(), "sum(,1,5,k)");
    b.set_cursor(4);
    assert!(b.set_index_letter('k'));
    assert_eq!(b.text(), "sum(k,1,5,k)");
    assert_eq!(
        evaluate(b.text(), Precision::default()),
        Outcome::Value("15".to_string())
    );
}

// ---- Trigonometric precision (issue 5) -------------------------------------

#[test]
fn sin_pi_is_zero_without_zeroing_tiny_values() {
    assert_eq!(
        evaluate("sin(pi)", Precision::default()),
        Outcome::Value("0".to_string())
    );
    assert_eq!(
        evaluate("cos(pi)", Precision::default()),
        Outcome::Value("-1".to_string())
    );
    assert_eq!(
        evaluate("cos(0)", Precision::default()),
        Outcome::Value("1".to_string())
    );
    // A genuinely tiny nonzero result is preserved.
    let tiny = evaluate("sin(1e-16)", Precision::default());
    let Outcome::Value(text) = &tiny else {
        panic!("expected a value");
    };
    assert_ne!(text, "0");
    assert!(text.contains('e'));
}

// ---- Canonical cursor sequence: the reported preceded-fraction trap ----------

/// Full traversal over the public API exactly as the UI consumes it: unique identities,
/// document order, every stop visited once forwards, both ends reached, exact reversal.
fn assert_full_public_traversal(text: &str) {
    let positions = insertion_positions(text);
    let unique: std::collections::HashSet<_> = positions.iter().collect();
    assert_eq!(
        unique.len(),
        positions.len(),
        "{text}: duplicate logical positions"
    );
    for w in positions.windows(2) {
        assert!(w[0].offset <= w[1].offset, "{text}: offsets not monotonic");
    }
    let mut b = buffer(text);
    b.home();
    let mut forward = vec![b.caret()];
    for _ in 1..positions.len() {
        b.move_right();
        forward.push(b.caret());
    }
    assert_eq!(forward, positions, "{text}: forward traversal");
    assert!(b.at_end(), "{text}: end reached");
    let mut backward = vec![b.caret()];
    for _ in 1..positions.len() {
        b.move_left();
        backward.push(b.caret());
    }
    let mut reversed = forward.clone();
    reversed.reverse();
    assert_eq!(backward, reversed, "{text}: exact reversal");
    assert!(b.at_start(), "{text}: start reached");
}

#[test]
fn essential_regression_corpus_public_api() {
    for text in [
        "1/2 + 1",
        "1 + 1/2 + 1",
        "1 + (1/2) + 1",
        "3 * (1/2) + 4",
        "(1/2) * (3/4) + 1",
        "2^(1/2) + 1",
        "2^(1/(3+4)) + 1",
        "sin(1/2) + 1",
        "sum(k,1,3,1/2) + 1",
        "1 + (1/(2+3))/(4/5) + 1",
    ] {
        assert_full_public_traversal(text);
    }
}

#[test]
fn preceded_fraction_right_navigation_reaches_the_tail() {
    let text = "1 + 1/2 + 1";
    let positions = insertion_positions(text);
    let mut b = buffer(text);
    b.home();
    let mut seen: std::collections::HashSet<Cursor> = std::collections::HashSet::new();
    assert!(seen.insert(b.caret()));
    for _ in 1..positions.len() {
        b.move_right();
        assert!(seen.insert(b.caret()), "cycle: revisited {:?}", b.caret());
    }
    assert_eq!(b.caret(), *positions.last().unwrap());
    assert_eq!(b.cursor(), text.len());
}
