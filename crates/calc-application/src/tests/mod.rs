//! Unit tests for the application layer, grouped by the behavior they protect.
//!
//! * `notation` — lowering to the notation tree and caret rendering.
//! * `editing` — template/operator insertion, region protection, exponent growth.
//! * `deletion` — atomic backspace/forward-delete over structured nodes.
//! * `navigation` — the canonical insertion sequence: full-traversal regression corpora,
//!   fraction-end boundary ownership, and the preceded-fraction trap.
//! * `tap` — touch hit-testing: symbol taps resolve to the caret after the symbol.
//! * `bound_index` — summation/product scope resolution, rename, restore.
//! * `evaluation` — evaluation outcomes through the application seam.
//! * `buffer` — buffer-level input behaviors (contextual `e` key, sign toggle).
//!
//! Shared fixtures live in `support`. End-to-end coverage through the public API additionally
//! lives in `tests/integration` (separate crate), which is intentional: it exercises the seam
//! from outside the crate without access to internals.

mod support;

mod bound_index;
mod buffer;
mod deletion;
mod editing;
mod evaluation;
mod navigation;
mod notation;
mod tap;
