# Decision log

| ID | Decision | Status |
|----|----------|--------|
| D1 | Symbolic engine deferred; Symbolica blocked on license + Android + native-dep due diligence | Approved |
| D2 | Hand-written lexer + Pratt parser; Chumsky is the reversible fallback | Approved |
| D3 | Runtime dimension model; uom rejected for the core (compile-time vs runtime) | Approved |
| D4 | rusqlite + bundled SQLite; redb is the pure-Rust fallback | Approved |
| D5 | Phased crate activation; deferred crates are directories until their phase | Approved |
| D6 | Keyboard swipe navigation uses absolute direction-to-mode mapping, never relative | Approved (P1) |
| D7 | Phase One is real-valued arithmetic only; units and complex values deferred | Approved (P1) |
| D8 | Expression display is a presentation-only layout tree with natural height | Approved (P1) |

## D6 — Absolute swipe navigation

Swipe DOWN is always Basic, RIGHT always Equations, LEFT always Calculus, UP always Matrices,
regardless of the active mode. The mapping is one `const fn` in
`components/virtual_keyboard/gesture_handler.rs` with no Dioxus imports, tested across all
4 starting modes × 4 directions. Circular or sequential navigation is prohibited: repeating
a swipe must be idempotent. Mode tabs provide a gesture-free alternative.

## D7 — Phase One scope

The Phase One brief specifies basic arithmetic only. `calc-units` therefore stays a skeleton
and `calc-domain` gains no `Dimension`/`UnitId` yet: unused types would be dead code and would
fail CI's `-D warnings`. Evaluation returns `f64`; complex and quantity values extend this in
P4 and the units phase respectively. Implicit multiplication is rejected until unit suffixes
are specified, so that `2m` cannot silently mean `2*m`.

## D8 — Expression display

`MathLayout` is a presentation tree (`Row`, `Atom`) rendered recursively. Rows have no fixed
height, no scaling and no clipping; long expressions wrap and grow the row, and the history
container scrolls. `Fraction`, `Script` and `Matrix` variants will be added together with an
AST-to-layout lowering in the application layer — not faked in the UI. Syntax colouring reuses
`calc-parser::lex` via `calc-application::display_tokens`, so no parsing happens in components.