//! Numeric tests, grouped by behavior.
//!
//! * `evaluation` — arithmetic, precedence, powers, domain errors, editing-node rejection,
//!   free variables, and explicit unsupported-operation refusals.
//! * `formatting` — the rounding policy: precision, scientific notation, special values, and
//!   the shown-text/rounded-value agreement that makes chaining lossless.
//! * `trig` — radians, the exact special-angle engine, and the preservation of genuinely tiny
//!   or nearby non-special values.
//! * `big_op` — finite summation/product expansion and bound validation.
//!
//! Shared fixtures live in `support`.

mod support;

mod big_op;
mod evaluation;
mod formatting;
mod trig;
