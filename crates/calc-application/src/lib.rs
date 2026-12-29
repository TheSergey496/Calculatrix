//! Use-case orchestration: evaluate, edit, recall. Owns the input model, the cursor and the
//! history policy, and re-exports the domain types the UI is allowed to see.
//!
//! Boundary: implements no mathematical algorithms. The only crate the UI may depend on.
//!
//! The editable model is the source text in [`InputBuffer`]; it is also the lossless
//! serialization. Calculus notation is stored as canonical function-like templates and parsed
//! into structural nodes ([`Expr::Call`], [`Expr::BigOp`], [`Expr::Derivative`],
//! [`Expr::Differential`]); the notation layer renders them as two-dimensional mathematics.
//! Function names and operator skeletons are *atomic*: navigation never stops inside them and
//! backspace removes a whole structure rather than corrupting its name character by character.
//!
//! ## Cursor model
//!
//! A [`Cursor`] is a byte `offset` plus an optional [`StructureEdge`]. The edge marks a position
//! on the *outside* of a particular structured node (a fraction, power, call, summation, …),
//! identified by its source `span`. This is what lets "the end of the exponent" and "after the
//! whole power" be two distinct caret positions even when they share a byte offset, and what
//! lets navigation enter and leave every nested subtree without cycling. Redundant grouping
//! parentheses around a structured operand are stripped from the notation (the source keeps
//! them), so invisible syntax never contributes phantom cursor stops.
//!
//! ## Boundary ownership
//!
//! Positions are generated per *editing container*. `Notation::Row` is a transparent
//! presentation grouping: within a container all nested rows are flattened to effective leaves
//! before boundary ownership is decided, so a structure nested at the end of a left-associative
//! chain owns its junction exactly as if it were a direct sibling. At a junction between a
//! structure and adjacent content the structure's edge (before/after) is the single canonical
//! stop; the plain text stop at that offset is suppressed. Slots are independent containers, so
//! the end of a denominator (a plain interior stop) and the position after the whole fraction
//! (its after-edge) remain distinct even when they share an offset. The resulting sequence is
//! unique and document-ordered by construction; navigation is pure index movement over it and
//! cannot cycle.
//!
//! ## Bound indices
//!
//! Summation/product indices are bound by *scope*, not by raw letter: a variable reference in a
//! body resolves to the innermost enclosing binder of the same name, exactly as the evaluator
//! binds it. Renaming an index rewrites precisely the references that resolve to that binder
//! (skipping shadowed inner scopes) and refuses a rename that would capture another binder's
//! references. The source text stays the serialization; binding identity is re-established by
//! scope resolution on every parse.
//!
//! ## Module map
//!
//! * [`cursor`] — caret vocabulary: offsets and structure edges.
//! * [`notation`] — the notation tree, its lowering from `Expr`, and caret embedding.
//! * [`positions`] — the canonical insertion sequence and tap-to-caret mapping.
//! * [`buffer`] — [`InputBuffer`], the editing state machine.
//! * [`insert`] / [`delete`] — structure-preserving insertion and atomic deletion policies.
//! * [`bound_index`] — summation/product scope resolution, rename and restore.
//! * [`evaluate`] / [`history`] — evaluation outcomes and the history policy.
//! * [`display`] — the flat token view for raw/accessible rendering.
//! * [`expr_tree`] — shared traversal primitives over the parsed expression tree.
#![forbid(unsafe_code)]

pub use calc_domain::{CalcError, Constant, Expr, Function, Precision, Span};

pub use bound_index::{
    IndexContext, bound_index_at, index_context, rename_bound_index, restore_index,
};
pub use buffer::InputBuffer;
pub use cursor::{Cursor, EdgeSide, StructureEdge};
pub use display::{DisplayToken, display_tokens};
pub use evaluate::{Outcome, evaluate, evaluate_value};
pub use history::{HistoryEntry, recall, recall_result, submit};
pub use notation::{
    Notation, StructKind, TokenClass, editable_notation, editable_notation_at, notation, span_of,
};
pub use positions::{cursor_after_symbol, fraction_after, fraction_before, insertion_positions};

mod bound_index;
mod buffer;
mod cursor;
mod delete;
mod display;
mod evaluate;
mod expr_tree;
mod history;
mod insert;
mod notation;
mod positions;

#[cfg(test)]
mod tests;
