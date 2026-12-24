# Calculatrix

A cross-platform engineering and scientific calculator, written entirely in Rust.

**Status: Phase 1 — basic calculator.** Arithmetic, history, vertical fractions, a movable
cursor and a drag-animated four-mode keyboard are implemented. Equations, Calculus and
Matrices are layout foundations for later phases; their mathematical keys are visibly disabled.

| Platform | State |
|---|---|
| Windows | builds and runs; CI publishes a portable release ZIP on version tags |
| Android | builds and runs; CI builds a debug APK on every push and release-mode APKs (arm64-v8a, x86_64, armeabi-v7a) on version tags — temporarily debug-signed until a release key is configured (see `docs/building.md`) |
| Linux | compile- and lint-checked in CI |
| macOS | compile-checked in CI |

## Architecture

| Crate | Responsibility |
|---|---|
| `calc-domain` | Expressions, source spans, `Precision`, errors |
| `calc-parser` | Lexer + Pratt parser, `docs/grammar.md` |
| `calc-units` | Runtime unit registry (skeleton, later phase) |
| `calc-numeric` | Evaluation and the single rounding policy |
| `calc-application` | Input model, cursor, history, notation tree |
| `calculator-ui` | Dioxus frontend (binary: `calculatrix`) |

The UI depends only on `calc-application`. See `docs/architecture.md`, `docs/grammar.md`
and `docs/adr/README.md`.

## Using the calculator

- **History.** Tap a past expression to edit it, or its answer to continue from that value.
- **Fractions.** Division renders as numerator over denominator, at natural height.
- **Cursor.** Tap any character to place the caret, or use the `⇤ ◀ ▶ ⇥` keys above the
  keyboard. On desktop: arrows, Home, End.
- **Keyboard modes.** Drag the keypad — the panel follows your finger and the next mode slides
  in beside it. **Down → Basic, Right → Equations, Left → Calculus, Up → Matrices**, always,
  regardless of the current mode.
- **Desktop typing.** Digits, `+ - * / ( ) .`, Enter to evaluate, Backspace, Delete/Escape.

## Configuration

Hard-coded in `apps/calculator-ui/src/settings.rs` (`AppSettings::DEFAULTS`): theme, history
limit, keyboard size and **precision** (decimal places, default 10, ceiling 15 while evaluation
is `f64`). Every result is rounded to that precision, and copying an answer copies the same
rounded text you see. No Settings screen yet.

## Prerequisites

- Rust, pinned by `rust-toolchain.toml`
- `cargo install dioxus-cli --locked --version 0.7.10`
- Linux: `libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libgtk-3-dev librsvg2-dev libxdo-dev pkg-config build-essential`
- Android: JDK 17, SDK 35, build-tools 35.0.0, NDK 27.2.12479018 — run
  `sh scripts/android-setup.sh` (Linux/macOS) or `.\scripts\android-setup.ps1`
  (Windows PowerShell)

## Quickstart

```sh
cargo check --workspace --all-targets
cargo test --workspace
cd apps/calculator-ui && dx serve --platform desktop
```

## Builds and releases

Normal CI (`.github/workflows/ci.yml`) runs formatting, Clippy, tests, boundary and
license checks, Windows/macOS compile checks, and a debug Android APK build on every
push and pull request.

Pushing a version tag (`v0.1.0`, `v0.2.0`, …) runs `.github/workflows/release.yml`,
which builds and attaches to a GitHub Release:

- `Calculatrix-windows-x86_64.zip` — portable Windows app (exe + assets)
- `Calculatrix-android-arm64-v8a.apk`, `Calculatrix-android-x86_64.apk`,
  `Calculatrix-android-armeabi-v7a.apk` — release-mode APKs, **temporarily debug-signed**
  (no persistent release key configured yet; each release must be installed fresh —
  see `docs/building.md`)

Persistent Android release signing is prepared but disabled: the signing step in
`release.yml` is commented out until a keystore and GitHub Secrets are configured.
See **`docs/building.md`** for the full pipeline description, the re-enable checklist,
and step-by-step PowerShell instructions for building Windows and Android locally on
Windows, including troubleshooting.