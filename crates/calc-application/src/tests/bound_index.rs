//! Bound summation/product indices: scope-aware resolution, insertion of bound references,
//! rename with shadowing and capture avoidance, and restoration of deleted index slots.

use super::support::buffer;
use crate::{
    IndexContext, InputBuffer, Outcome, Precision, bound_index_at, evaluate, index_context,
    rename_bound_index, restore_index,
};

#[test]
fn bound_index_is_offered_inside_the_body_and_inserts() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sum(k,1,,)");
    buffer.insert("5");
    buffer.set_cursor(10);
    assert_eq!(bound_index_at(buffer.text(), buffer.cursor()), Some('k'));
    buffer.insert_template("k");
    assert_eq!(buffer.text(), "sum(k,1,5,k)");
    assert_eq!(
        evaluate(buffer.text(), Precision::default()),
        Outcome::Value("15".to_string())
    );
}

#[test]
fn bound_index_resolves_the_innermost_scope() {
    let text = "sum(k,1,3,sum(j,1,2,k+j))";
    assert_eq!(bound_index_at(text, 21), Some('j'));
    assert_eq!(
        evaluate(text, Precision::default()),
        Outcome::Value("21".to_string())
    );
}

#[test]
fn rename_propagates_to_bound_references() {
    let text = "sum(k,1,5,k)";
    assert_eq!(rename_bound_index(text, 10, 'n').unwrap(), "sum(n,1,5,n)");
    assert_eq!(
        evaluate(
            &rename_bound_index(text, 10, 'n').unwrap(),
            Precision::default()
        ),
        Outcome::Value("15".to_string())
    );
}

#[test]
fn nested_rename_keeps_indices_distinct() {
    let text = "sum(k,1,10,sum(n,1,k,k*n))";
    // Rename the inner index (offset inside inner body).
    assert_eq!(
        rename_bound_index(text, 24, 'm').unwrap(),
        "sum(k,1,10,sum(m,1,k,k*m))"
    );
    // Rename the outer index (offset at outer index).
    assert_eq!(
        rename_bound_index(text, 5, 'j').unwrap(),
        "sum(j,1,10,sum(n,1,j,j*n))"
    );
}

#[test]
fn nested_same_letter_shadowing_is_respected() {
    let text = "sum(k,1,3,sum(k,1,k,k))";
    assert_eq!(
        rename_bound_index(text, 5, 'j').unwrap(),
        "sum(j,1,3,sum(k,1,j,k))"
    );
    assert_eq!(
        rename_bound_index(text, 15, 'n').unwrap(),
        "sum(k,1,3,sum(n,1,k,n))"
    );
}

#[test]
fn rename_that_would_capture_is_refused() {
    let text = "sum(k,1,10,sum(n,1,k,k*n))";
    assert!(rename_bound_index(text, 24, 'k').is_none());
}

#[test]
fn reserved_letters_are_refused() {
    let text = "sum(k,1,5,k)";
    assert!(rename_bound_index(text, 10, 'e').is_none());
    assert!(rename_bound_index(text, 10, 'i').is_none());
    assert!(rename_bound_index(text, 10, 'd').is_none());
}

#[test]
fn deleted_index_can_be_restored() {
    let mut b = buffer("sum(k,1,5,k)");
    b.set_cursor(5); // after the index 'k'
    b.backspace(); // removes the index letter -> hole
    assert_eq!(b.text(), "sum(,1,5,k)");
    // The index key restores it.
    b.set_cursor(4);
    assert!(matches!(
        b.index_context(),
        IndexContext::IndexSlot { name: None, .. }
    ));
    assert!(b.set_index_letter('k'));
    assert_eq!(b.text(), "sum(k,1,5,k)");
    assert_eq!(
        evaluate(b.text(), Precision::default()),
        Outcome::Value("15".to_string())
    );
}

#[test]
fn restore_index_fills_a_hole() {
    let text = "sum(,1,5,k)";
    let (next, at) = restore_index(text, 4, 'n').unwrap();
    assert_eq!(next, "sum(n,1,5,k)");
    assert_eq!(at, 4);
}

#[test]
fn index_context_reports_body_and_slot() {
    assert!(matches!(
        index_context("sum(k,1,5,k)", 10),
        IndexContext::Body {
            name: Some('k'),
            ..
        }
    ));
    assert!(matches!(
        index_context("sum(k,1,5,k)", 4),
        IndexContext::IndexSlot {
            name: Some('k'),
            ..
        }
    ));
    assert!(matches!(index_context("2+3", 1), IndexContext::None));
}

#[test]
fn insert_bound_index_via_buffer() {
    let mut b = InputBuffer::new();
    b.insert_template("sum(k,1,,)");
    b.insert("5");
    b.set_cursor(10);
    b.insert_bound_index();
    assert_eq!(b.text(), "sum(k,1,5,k)");
}
