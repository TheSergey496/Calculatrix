# Decision log

| ID | Decision | Status |
|----|----------|--------|
| D1 | Symbolic engine deferred; Symbolica blocked on license + Android + native-dep due diligence | Approved |
| D2 | Hand-written lexer + Pratt parser; Chumsky is the reversible fallback | Approved |
| D3 | Runtime dimension model; uom rejected for the core | Approved |
| D4 | rusqlite + bundled SQLite; redb is the pure-Rust fallback | Approved |
| D5 | Phased crate activation | Approved |
| D6 | Swipe navigation uses absolute direction-to-mode mapping, never relative | Approved (P1) |
| D7 | Phase One is real-valued arithmetic only; units and complex values deferred | Approved (P1) |
| D8 | Expression display is a notation tree from the application layer, natural height | Approved (P1) |
| D9 | Hard-coded typed `AppSettings` is the single configuration location | Approved |
| D10 | Division is a structured vertical fraction created immediately; `Expr` carries full source spans; redundant grouping parens are stripped for display only | Approved (P1) |
| D11 | One precision setting rounds shown, stored, chained and copied values alike | Approved |
| D12 | The keyboard drag follows the pointer and previews the destination panel | Approved |
| D13 | The active expression has a nested movable caret (offset + fraction edge); cursor keys live above the keyboard | Approved (P1) |
| D14 | Android baseline: minSdk 24, target/compileSdk 35, NDK 27.2.12479018, JDK 17 | Approved |
| D15 | A display-tolerant parse (`Expr::Hole` + `parse_incomplete`) renders an empty denominator immediately; evaluation stays strict | Approved (P1) |
| D16 | One persistent shared keyboard row (C, Backspace, (, ), =) in every mode; a swipe to the active mode is ignored | Approved (P1) |
| D17 | Home screen splits 50/50; keyboard size scales key content, not the split | Approved (P1) |

## D11 — Precision

`Precision { decimals }` lives in `calc-domain` and is set once in `AppSettings`. Every result
is rounded through `calc_numeric::format_real`, and `round_real` turns that same text back into
the number used for chaining. History stores one string — the visible one — so copying an
answer copies exactly what is displayed. There is no hidden high-precision twin.

The ceiling is `Precision::MAX_DECIMALS = 15`, because evaluation is `f64` (~15–17 significant
decimal digits). Larger values would print binary noise. Arbitrary precision requires the
exact-decimal engine deferred by D7; `Precision` is the seam it plugs into.

## D12 — Live drag

The drag locks an axis after 8 px, then translates the active panel with the pointer while the
destination panel is rendered beside it, entering from the edge that swipe pulls from
(RIGHT → Equations from the left, LEFT → Calculus from the right, DOWN → Basic from the top,
UP → Matrices from the bottom). Transforms are clamped in CSS with `clamp(-100%, …, 100%)`, so
no DOM measurement is needed and the panels can never leave a gap. Release commits only above
the `SwipeConfig` threshold; otherwise the panel transitions back. On commit the landing panel
animates from the exact offset the preview occupied, so there is no jump. Destination is still
chosen by `mode_for_swipe` alone — absolute, never relative. Per D16, a swipe whose destination
is the already-active mode is ignored: no movement, no incoming panel, no mode change.

## D13 — Movable caret

`InputBuffer` owns a character-boundary `cursor` plus an optional `FractionEdge` (a path to a
fraction and a before/after side). `editable_notation_at` explodes leaves to one character each
and inserts a `Caret` node at the nested position, so tapping any character places the cursor
there and the caret renders inside fractions too. Navigation walks the ordered insertion
positions (before-edge, every numerator slot, every denominator slot, after-edge), entering and
leaving fractions without skipping or trapping. Home/Left/Right/End buttons occupy the strip
above the keyboard, outside the swipe surface, and mirror the physical arrow/Home/End keys.
Mode switching is by drag; the arrow keys belong to the cursor.

## D14 — Android baseline

minSdk 24 (Android 7.0) is the floor: it is the oldest release with a WebView that reliably
supports pointer events, CSS `clamp()` and custom properties, all of which the keyboard drag
depends on. targetSdk/compileSdk 35, NDK 27.2.12479018, JDK 17. `scripts/android-setup.sh`
installs the pinned components; the CI `android` job builds a debug APK on every push and
prints the generated Gradle/manifest baseline so any drift from minSdk 24 is visible.

## D15 — Immediate structured fractions

Pressing `/` must produce a vertical fraction with an empty denominator immediately, not a flat
slash awaiting evaluation. The source text stays the source of truth, so the adjustment is a
display-only tolerant parse: `calc_parser::parse_incomplete` turns a missing operand at end of
input into `Expr::Hole`, which lowers to an empty insertion slot. `notation` uses it; evaluation
always uses strict `parse`, so complete-input semantics are unchanged. `Notation::Fraction`
carries `span` and `slash`; grouping parentheses that wrap a whole numerator/denominator are
stripped for display only (the text keeps them, preserving precedence). The numerator is the
operand the Pratt parser binds to `/`, respecting precedence.

## D16 — Persistent shared row; ignore swipe-to-active

One row — `C`, Backspace, `(`, `)`, `=` — is rendered once by the keyboard container below the
animated mode viewport, so it occupies the same position in all four modes, never moves or
duplicates during a transition, and `=` is bottom-right everywhere. Mode layouts no longer
contain these controls. Swipe destinations remain absolute (D6), but `resolve_swipe` returns
`None` when the destination equals the active mode; the drag does not move, no incoming panel is
rendered, and release does not commit.

## D17 — 50/50 split; size scales keys

The home screen uses `grid-template-rows: minmax(0,1fr) minmax(0,1fr)`: history + active
expression on top, keyboard on the bottom, in every keyboard size and orientation. The history
area keeps `min-height:0` and scrolls, so a long history never pushes the keyboard off-screen.
`KeyboardSize` now scales key content via `--key-scale` rather than changing the split. Safe-area
insets and `100dvh` keep the layout correct on mobile.