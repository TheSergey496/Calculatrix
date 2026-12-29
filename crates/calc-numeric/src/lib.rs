//! AST evaluation, scalar mathematics, numeric formatting and rounding policy.
//!
//! Boundary: never parses text, never touches storage or UI.
//!
//! Calculus evaluation is deliberately partial and explicit: functions, constants, powers and
//! *finite* summations/products compute; derivatives, differentials, the imaginary unit and
//! infinite bounds report [`CalcError::Unsupported`] rather than pretending to produce a value.
//! Rendering never depends on any of this succeeding.
//!
//! Trigonometric identities are recognised *structurally*: an argument that is an exact rational
//! multiple of `pi` (built from the `pi` constant, numbers and `+ - * /`) is reduced modulo `2pi`
//! and evaluated at its exact special-angle value. This removes artifacts such as
//! `sin(pi) = 1.22e-16` without ever rounding a genuinely tiny nonzero result: a bare numeric
//! argument (no `pi` in the tree) is never snapped, so `sin(1e-16)` and `sin(3.14159)` keep their
//! true floating-point values.
//!
//! ## Module map
//!
//! * [`eval`] — the scalar evaluator: dispatch, functions, finite big operators, and the single
//!   NaN/overflow gate (`finish`).
//! * [`trig`] — exact special-angle recognition: a pure decision procedure over the expression
//!   tree plus the inverse-value table. It never calls back into the evaluator; the caller
//!   interprets [`trig::ExactOutcome`].
//! * [`format`] — the one rounding/formatting policy; shown text is always re-parseable.
#![forbid(unsafe_code)]

pub use eval::evaluate;
pub use format::{format_real, round_real};

mod eval;
mod format;
mod trig;

#[cfg(test)]
mod tests;
