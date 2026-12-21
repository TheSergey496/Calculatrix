//! Use-case orchestration: evaluate, plot, solve, persist. Owns session state and engine
//! selection, and re-exports the domain types the UI is allowed to see.
//!
//! Boundary: implements no mathematical algorithms. The only crate the UI may depend on.
#![forbid(unsafe_code)]
