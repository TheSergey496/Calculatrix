# Calculatrix Roadmap (revised, Phase Two)

Priorities were re-scoped at the start of Phase Two: the four virtual keyboard modes must work
as one coherent mathematical input system. Units/conversion, the full settings screen and
database persistence are deferred; they are orthogonal infrastructure and are not prerequisites
for the unified expression model.

## Guiding architecture

- The editable model is the source text (`InputBuffer`), which is also the lossless
  serialization. `calc-parser::parse_editing` is total; `calc-application::notation` lowers the
  tree to a `Notation` layout; the UI renders it. Evaluation is separate (`parse` →
  `calc-numeric::evaluate`).
- Structured operators (`Call`, `BigOp`, `Derivative`, `Differential`, `Power`) own their
  editable sub-expressions as children. Function names and operator skeletons are atomic:
  navigation never stops inside them and backspace removes whole structures.
- All four modes edit the same buffer; switching modes preserves text and caret. Swipe
  navigation is unchanged. Grouped keys expose related variants through a long-press overlay
  that suppresses swipe while open.

## Phases

### P1 — Basic arithmetic (done)
Digits, operators, fractions, nested cursor, swipe keyboard, rounding policy.

### P2 — Calculus + unified input (this phase)
- Structural expression nodes for functions, constants, variables, powers, derivatives,
  differentials, summations and products.
- Atomic editing and structure-preserving insertion/deletion.
- Calculus keyboard: derivative/differential groups, sum/product groups, trig + inverse-trig
  groups, power group, constant group (π, e, i), variable group, infinity.
- Basic gains dedicated powers (x², xʸ) and constants (π, e).
- Grouped keys with long-press overlays; keyboard accessibility; swipe isolation.
- Evaluable now: trig (radians), π, e, powers, finite sums/products.
- Explicitly unsupported (render/edit fine): derivatives, differentials, imaginary unit,
  infinite bounds. These report `CalcError::Unsupported`.

### P2.5 — Equations keyboard
Variables (x, y, z, a, b, c), relations (=, ≠, <, >, ≤, ≥), roots (√, ⁿ√), ln/log/exp/abs,
braces/comma. Reuses the same `Structured` machinery and atomic editing.

### P3 — Matrices + numeric engineering
Matrix templates and brackets, row/column controls, det/transpose/inverse/rank/trace,
`calc-linear-algebra`, numeric solvers (`calc-solvers`), SVG plots (`calc-plot`).

### P4 — Symbolic gate (ADR D1)
Differentiation/simplification engines (`calc-symbolic`), exact arithmetic, complex engine.
This makes `diff`, `d(x)` and `i` evaluable and turns infinite sums into convergence problems.

### Deferred (later)
Physical units and conversion (`calc-units`), full settings screen, SQLite persistence
(`calc-storage`), Fluent localization.

## Keyboard allocation

| Mode | Dedicated | Grouped / long-press |
|------|-----------|----------------------|
| Basic | 0–9, ., ±, + − × ÷, x², xʸ, π, e | — |
| Calculus | ∞ | d/dx, dx, ∑, ∏, sin, sin⁻¹, x², π (π/e/i), x (x/y/z/k/n/t) |
| Equations (P2.5) | x y z a b c, relations, √, xʸ | ln/log/exp, ⁿ√, abs, braces |
| Matrices (P3) | 2×2, 3×3, m×n, brackets | det, tr, Aᵀ, A⁻¹, rank, row/col, I, 0 |
| Shared row | C ⌫ ( ) = | — |

Exponentiation stays in Basic (everyday scientific use) and is also grouped in Calculus
(summands/operands use powers constantly) — the one deliberate, justified duplication.