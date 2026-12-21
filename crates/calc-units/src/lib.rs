//! Runtime unit registry, affine conversions, dimensional correctness rules (ADR D3).
//!
//! Boundary: owns the registry and conversion logic; the primitive `Dimension`/`UnitId`
//! types live in calc-domain. No global mutable state — the registry travels in `EvalContext`.
#![forbid(unsafe_code)]
