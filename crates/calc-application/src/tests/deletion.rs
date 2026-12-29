//! Atomic deletion: function names and operator skeletons are never corrupted character by
//! character; backspace/delete either remove a whole structure, step over a skeleton, or delete
//! one character inside a slot.

use super::support::buffer;
use crate::InputBuffer;

#[test]
fn backspace_cannot_corrupt_function_name() {
    let mut buffer = buffer("sin(5)");
    buffer.backspace();
    assert_eq!(buffer.text(), "");
}

#[test]
fn backspace_in_empty_argument_removes_function() {
    let mut buffer = InputBuffer::new();
    buffer.insert_template("sin()");
    buffer.backspace();
    assert_eq!(buffer.text(), "");
}

#[test]
fn backspace_at_nonempty_argument_start_exits_left() {
    let mut buffer = buffer("sin(5)");
    buffer.set_cursor(4);
    buffer.backspace();
    assert_eq!(buffer.text(), "sin(5)");
    assert_eq!(buffer.cursor(), 0);
}

#[test]
fn backspace_inside_argument_deletes_one_char() {
    let mut buffer = buffer("sin(52)");
    buffer.set_cursor(6);
    buffer.backspace();
    assert_eq!(buffer.text(), "sin(5)");
}

#[test]
fn forward_delete_at_argument_end_removes_function() {
    let mut buffer = buffer("sin(5)");
    buffer.set_cursor(5);
    buffer.delete_forward();
    assert_eq!(buffer.text(), "");
}

#[test]
fn constant_is_removed_as_a_whole() {
    let mut buffer = buffer("2*pi");
    buffer.backspace();
    assert_eq!(buffer.text(), "2*");
}

#[test]
fn backspace_at_power_boundary_does_not_corrupt() {
    let mut b = buffer("2^(1/2)");
    b.set_cursor(3); // exponent start (after '^' and the invisible paren)
    b.backspace();
    // Steps over the skeleton instead of deleting '^'.
    assert!(b.text().contains('^'));
}
