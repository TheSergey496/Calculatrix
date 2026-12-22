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
| D10 | Division renders as a vertical fraction; `Expr` carries full source spans | Approved |
| D11 | One precision setting rounds shown, stored, chained and copied values alike | Approved |
| D12 | The keyboard drag follows the pointer and previews the destination panel | Approved |
| D13 | The active expression has a movable caret; cursor keys live above the keyboard | Approved |
| D14 | Android baseline: minSdk 24, target/compileSdk 35, NDK 27.2.12479018, JDK 17 | Approved |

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
chosen by `mode_for_swipe` alone — absolute, never relative.

## D13 — Movable caret

`InputBuffer` owns a character-boundary `cursor`. `editable_notation` explodes leaves to one
character each and inserts a `Caret` node, so tapping any character places the cursor there and
the caret renders inside fractions too. Home/Left/Right/End buttons occupy the strip above the
keyboard, outside the swipe surface, and mirror the physical arrow/Home/End keys. Mode
switching is by drag; the arrow keys now belong to the cursor.

## D14 — Android baseline

minSdk 24 (Android 7.0) is the floor: it is the oldest release with a WebView that reliably
supports pointer events, CSS `clamp()` and custom properties, all of which the keyboard drag
depends on. targetSdk/compileSdk 35, NDK 27.2.12479018, JDK 17. `scripts/android-setup.sh`
installs the pinned components; the CI `android` job builds a debug APK on every push and
prints the generated Gradle/manifest baseline so any drift from minSdk 24 is visible.