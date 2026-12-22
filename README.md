# Calculatrix

A cross-platform engineering and scientific calculator, written entirely in Rust.

**Status: Phase 1 — basic calculator.** Arithmetic, history and the four-mode virtual
keyboard are implemented. Equations, Calculus and Matrices are layout foundations for later
phases; their mathematical keys are visibly disabled.

| Platform | State |
|---|---|
| Windows | builds and runs |
| Android | builds and runs (local build; CI job not yet enabled) |
| Linux | compile- and lint-checked in CI |
| macOS | compile-checked in CI |

## Architecture

A modular Cargo workspace. The mathematical core is pure Rust and independent of the UI
framework, so it stays reusable if the frontend is ever replaced.

| Crate | Responsibility |
|---|---|
| `calc-domain` | Expressions, spans, errors |
| `calc-parser` | Lexer + Pratt parser, `docs/grammar.md` |
| `calc-units` | Runtime unit registry (skeleton, later phase) |
| `calc-numeric` | Evaluation and numeric display policy |
| `calc-application` | Input model, history, use cases; the only crate the UI may depend on |
| `calculator-ui` | Dioxus frontend (binary: `calculatrix`) |

`calc-storage`, `calc-plot`, `calc-linear-algebra`, `calc-solvers` and `calc-symbolic` exist as
directories and are activated in later phases.

See `docs/architecture.md`, `docs/grammar.md` and `docs/adr/README.md`.

## Using the calculator

- Upper area: calculation history and the current expression. Tap a history entry to load it
  for editing.
- Lower area: virtual keyboard. **Swipe DOWN for Basic, RIGHT for Equations, LEFT for
  Calculus, UP for Matrices** — the destination never depends on the current mode. The mode
  tabs do the same thing without gestures.
- Desktop: type digits, `+ - * / ( ) .`, Enter to evaluate, Backspace, Delete/Escape to clear.

## Prerequisites

- Rust, pinned by `rust-toolchain.toml` (rustup installs it automatically)
- Dioxus CLI matching the `dioxus` crate: `cargo install dioxus-cli --locked --version 0.7.10`
- Linux only: `libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libgtk-3-dev librsvg2-dev libxdo-dev pkg-config build-essential`
- Android: JDK 17, Android SDK + NDK, `ANDROID_HOME` / `NDK_HOME`, target `aarch64-linux-android`

## Quickstart

```sh
cargo check --workspace --all-targets
cargo test --workspace
cd apps/calculator-ui && dx serve --platform desktop