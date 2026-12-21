# Calculatrix

A cross-platform engineering and scientific calculator, written entirely in Rust.

**Status: Phase 0 — skeleton.** No calculator functionality is implemented yet.

| Platform | State |
|---|---|
| Windows | builds and runs |
| Android | builds and runs (local build; CI job not yet enabled) |
| Linux | compile- and lint-checked in CI; not yet run |
| macOS | compile-checked in CI; not yet run |

## Architecture

A modular Cargo workspace. The mathematical core is pure Rust and independent of the
UI framework, so it stays reusable if the frontend is ever replaced.

| Crate | Responsibility |
|---|---|
| `calc-domain` | Expressions, values, dimensions, errors, evaluation ports |
| `calc-parser` | Text → domain AST, spans and diagnostics |
| `calc-units` | Runtime unit registry, conversions, dimensional correctness |
| `calc-numeric` | Evaluation, scalar/complex math, number formatting |
| `calc-application` | Use-case orchestration; the only crate the UI may depend on |
| `calculator-ui` | Dioxus frontend (binary: `calculatrix`) |

`calc-storage`, `calc-plot`, `calc-linear-algebra`, `calc-solvers` and `calc-symbolic`
exist as directories and are activated in later phases.

See `docs/adr/README.md` for the architectural decision log.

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