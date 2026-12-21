# `docs/architecture.md`

# Calculatrix Architecture

**Status:** Phase 0 (scaffold). No calculator functionality is implemented yet.

**Last verified:** 2026-12-22 against `master` @ `f0369ff`.

**Related:** `docs/adr/README.md` (decision log) · `Cargo.toml` (workspace) · `deny.toml` (license gate).

---

## 1. Principles

These are non-negotiable for the lifetime of the project. Every future change is measured against them.

1. **Rust everywhere.** All application logic, frontend components, and build tooling are Rust.
2. **Mathematical core is independent of the UI.** The core has no dependency on Dioxus, WebView, or any platform API, so it stays reusable if the frontend is ever replaced.
3. **Correctness over speed.** Float rounding, branch cuts, and unit semantics are specified in prose *before* code is written.
4. **Minimal dependencies.** Every addition is a reviewed decision. `cargo deny check` enforces this mechanically; ADRs record the reasoning.
5. **No circular dependencies.** Edges point strictly downward through the crate graph. The UI has exactly one internal dependency: `calc-application`.
6. **Third-party types never cross crate boundaries.** `nalgebra`, `rusqlite`, and any future CAS engine types are wrapped; only `num-complex` is permitted to cross into `calc-domain`, because complex numbers are a core value type.
7. **Phased activation.** Crates are activated (added to `members` and wired up) only when their phase begins. A crate directory with a manifest but no activation is expected behaviour, not a mistake.

---

## 2. Directory tree

Annotations indicate current state.

```
Calculatrix/
├── Cargo.toml, Cargo.lock, rust-toolchain.toml, rustfmt.toml, deny.toml
├── README.md, LICENSE-MIT, LICENSE-APACHE, .gitignore
├── .cargo/config.toml
├── .github/workflows/ci.yml
├── scripts/check-boundaries.sh
│
├── docs/
│   ├── architecture.md            ← this file
│   ├── grammar.md                 ← P1 prerequisite, not written yet
│   ├── units.md                   ← P1 prerequisite, not written yet
│   └── adr/README.md
│
├── crates/
│   ├── calc-domain/               [active] expressions, values, dimensions, errors
│   ├── calc-parser/               [active] lexer + Pratt parser
│   ├── calc-units/                [active] runtime unit registry
│   ├── calc-numeric/              [active] scalar evaluation, number formatting
│   ├── calc-application/          [active] use-case orchestration
│   ├── calc-storage/              [P2] SQLite persistence — has manifest, not yet a member
│   ├── calc-plot/                 [P3] sampling + SVG scene — directory only
│   ├── calc-linear-algebra/       [P3] nalgebra wrapper — directory only
│   ├── calc-solvers/              [P3] numeric root finding / ODE — directory only
│   └── calc-symbolic/             [P4] CAS boundary — blocked on ADR D1
│
├── apps/
│   └── calculator-ui/             [active] Dioxus frontend (binary: `calculatrix`)
│       ├── Cargo.toml, Dioxus.toml
│       ├── src/{main.rs,app.rs,components,screens,state,platform,themes,localization}
│       └── assets/{fonts,icons,styles,locales}
│
└── tests/
├── integration/               [active] end-to-end tests via calc-application
└── test-data/                 fixtures (not a crate)
```

**Activation procedure for a deferred crate:**
1. Confirm the phase has been approved.
2. Add the crate to `members` in `Cargo.toml`.
3. Add its dependencies to `calc-application` (or wherever appropriate) with `workspace = true`.
4. Run the full Phase 0 exit checklist on the activated crate: `cargo deny`, CI, boundary check.

---

## 3. Crate responsibilities and boundaries

| Crate | Owns | Must NOT do | Internal dependencies |
|---|---|---|---|
| `calc-domain` | `Expr` AST + `Span`; `Value` / `Number`; `Dimension` (exponent vector) + `UnitId`; error taxonomy; `EvalContext` (angle mode, precision, cancel token); formatting policy types; evaluation *port* traits | Contain algorithms, I/O, or platform APIs | none (leaf) |
| `calc-parser` | Lexer, Pratt parser, precedence/associativity, implicit multiplication, diagnostics with spans, recovery | Evaluate, resolve unit meanings, know about UI | `calc-domain` |
| `calc-units` | Unit registry (SI + derived + customary), affine conversions (temperature), dimensional arithmetic rules, unit-name resolution | Own the AST; do floating-point evaluation of expressions | `calc-domain` |
| `calc-numeric` | AST evaluation, scalar/complex math, numeric formatting (sig figs, engineering notation), rounding policy | Parse text; touch storage or UI | `calc-domain`, `calc-units` |
| `calc-linear-algebra` | Matrix/vector values, decompositions, eigenvalues; wraps `nalgebra` | Expose `nalgebra` types in its public API | `calc-domain`, `calc-numeric` |
| `calc-solvers` | Numeric root finding, ODE integration, optimisation | Symbolic manipulation | `calc-domain`, `calc-numeric` |
| `calc-symbolic` | CAS boundary (simplify/expand/differentiate/solve traits) | Commit to an engine before ADR D1 is resolved | `calc-domain` |
| `calc-plot` | Adaptive sampling, discontinuity detection, scales/ticks, SVG scene model + serializer | Depend on parser, numeric, or application | none (leaf) |
| `calc-storage` | SQLite schema, migrations, repositories, DTOs (primitives + JSON) | Depend on domain or application; know what an expression means | none (leaf) |
| `calc-application` | Use cases (`evaluate`, `plot`, `solve`, `save_history`), session/variable state, engine selection, unit-aware orchestration, cancellation | Implement mathematical algorithms; render UI | every crate above |
| `calculator-ui` | RSX components, CSS themes, input UX, Fluent strings, platform paths | Any math, any parsing, any SQL | `calc-application` only |

**Units/domain cycle.** `calc-domain` defines the *primitive* `Dimension` and `UnitId` types (plain data, no registry). `calc-units` depends on `calc-domain` and owns the registry and conversion logic. The registry is passed via `EvalContext` — no global mutable state, which keeps evaluation testable and allows user-defined units later.

**Angle as a dimension.** SI treats the radian as dimensionless; we treat angle as a distinct dimension so `sin(30°)` works and `1 + 1 rad` is rejected. This is a UX-driven deviation from strict SI and must be recorded in `docs/units.md` when it is written.

**Enforcement.** The boundary rules are enforced by `scripts/check-boundaries.sh`, which is called from the CI `quality` job. Adding an edge that violates the table above fails CI.

---

## 4. Dependency graph

```
                    ┌──────────────┐
                    │  calc-domain │  (leaf: no internal deps)
                    └──────┬───────┘
        ┌──────────┬───────┼────────┬─────────────┬──────────────┐
        ▼          ▼       ▼        ▼             ▼              ▼
calc-parser  calc-units │   calc-symbolic  calc-linear-algebra │
│          │       │        │              │              │
│          └───┬───┘        │              │              │
│              ▼            │              │              │
│        calc-numeric ──────┼──────────────┘              │
│              │            │                             │
│              ▼            │                             │
│        calc-solvers       │                             │
└──────────────┴────────────┴──────────────┬──────────────┘
▼
calc-plot   (leaf, no internal deps)     calc-application ◄── calc-storage (leaf)
└──────────────────────────────────────────►│
▼
calculator-ui
▼
calc-integration-tests (dev only)
```

Rules:
1. Edges point strictly downward; no cycles (Cargo forbids them anyway, but the layering is a design rule).
2. `calculator-ui` has exactly one internal dependency: `calc-application`.
3. `calc-plot` and `calc-storage` have zero internal dependencies.
4. `calc-application` is the only crate that depends on everything.
5. Verified in CI by `scripts/check-boundaries.sh` plus `cargo deny check` for the dependency graph.

---

## 5. Technology stack

### 5.1 Adopted dependencies

Versions are the pinned floors in `Cargo.toml`; exact resolved versions are in `Cargo.lock`. Every entry below has been verified against crates.io.

| Dependency | Floor | Consumer crate(s) | Purpose | License |
|---|---|---|---|---|
| `thiserror` | 2 | all library crates | Typed error enums; `anyhow` is for binaries only | MIT OR Apache-2.0 |
| `serde` | 1 (optional) | domain, storage, application, ui | De-facto serialization standard, feature-gated in core | MIT OR Apache-2.0 |
| `num-complex` | 0.4 | domain, numeric | Standard complex type; hand-rolling `[f64;2]` loses tested ops | MIT OR Apache-2.0 |
| `dioxus` | 0.7 | calculator-ui | Mandated UI stack: one codebase → desktop + Android WebView | MIT OR Apache-2.0 |
| `rusqlite` | 0.44 (`bundled`) | storage | Synchronous SQLite; minimal, matches our access pattern. C dep compiled by `cc`; Android needs NDK clang. | MIT |
| `nalgebra` | 0.35 | linear-algebra | Pure-Rust linear algebra incl. dynamic-size matrices; wraps, never exposes | Apache-2.0 |
| `fluent-bundle` | 0.16 | calculator-ui | Project Fluent reference impl; plurals/gender/selectors | Apache-2.0 OR MIT |
| `unic-langid` | 0.9 | calculator-ui | BCP 47 language identifiers | MIT OR Apache-2.0 |
| `tracing` | 0.1 | application, ui | Structured diagnostics; Android subscriber for logcat | MIT |
| `approx` | 0.7 (dev) | numeric, linear-algebra, solvers | Float-comparison assertions | Apache-2.0 |
| `insta` | 1 (dev) | parser, plot, numeric | Snapshot tests for ASTs and SVG | Apache-2.0 |
| `proptest` | 1 (dev) | units, parser, numeric | Invariant tests (e.g. `convert(convert(x,u),u) ≈ x`) | MIT OR Apache-2.0 |
| `tempfile` | 3 (dev) | storage | Isolated temp databases | MIT OR Apache-2.0 |

All licenses are permitted by `deny.toml`. The `NCSA` entry covers a transitive dependency identified via `cargo deny list`; the `MPL-2.0` entry covers the `wry → dirs → dirs-sys → option-ext` chain, consumed unmodified.

### 5.2 Parser (ADR D2)

**Adopted: hand-written lexer + Pratt parser.** Zero dependencies; full control of spans and error recovery; trivial handling of implicit multiplication, postfix `%`, `!`, `°`, and unit suffixes.

**Reversibility:** the contract is `calc-parser: &str → calc_domain::Expr + Diagnostics`. Swapping in Chumsky (the originally preferred candidate) later touches one crate. Chumsky 1.x is MIT, pure Rust, actively maintained; the decision to defer it was made because a calculator grammar is small and stable and the hard parts (ambiguity policy, diagnostic quality) are policy work, not parser-generator work.

### 5.3 Units (ADR D3)

**Adopted: runtime dimension model in `calc-domain` + `calc-units`.** Rejected `uom` for the core because `uom` encodes dimensions in the type system; a calculator parses `"5 m + 3 ft"` at *runtime*, where the dimension is data, not a type. Adopting `uom` would force either an explosion of type-level cases or a wrapper that bypasses it entirely.

**`uom` may still be useful later** for defining conversion constants with compile-time safety, behind a feature flag and never in the public API. Evaluate when exact mode is added.

### 5.4 Symbolic mathematics (ADR D1) — OPEN

**Blocked.** No mature, permissively-licensed, pure-Rust CAS exists. `Symbolica` is the strongest technical candidate but is distributed under a source-available license with commercial-use restrictions, not MIT/Apache. Until the licensing, Android build, and native-dependency questions are resolved via due diligence, `calc-symbolic` remains a trait-only boundary crate with no engine.

**Plan at P4:** choose between (a) a scoped in-house CAS (simplify, expand, polynomial factor, differentiate, exact linear/quadratic solve) built on our own AST — license-clean, Android-clean, bounded; or (b) a commercial Symbolica license after due diligence.

### 5.5 Evaluated and deferred / rejected

| Candidate | Verdict | Reason |
|---|---|---|
| `uom` | Defer / core-reject | Compile-time model mismatch (§5.3) |
| `symbolica` | **Blocked** | License + Android + native-dep unknowns (§5.4) |
| `rug` / GMP / MPFR, `malachite` | Reject | GMP = C cross-compile pain; malachite is LGPL (static-link implications on mobile) |
| `num-bigint` / `num-rational` | Defer to exact-arithmetic phase | Needed only when we add exact mode; pure Rust, MIT/Apache, no build cost |
| `dashu` | Defer | Promising pure-Rust bignum/float for arbitrary precision; evaluate against `num-bigint` when precision requirements are written |
| `libm` | Defer (optional feature) | Cross-platform bit-deterministic math; costs performance. Decide when we write the reproducibility policy |
| `statrs`, `puruspe` | Defer | Special functions/distributions; `statrs` drags in `rand`/`nalgebra`. Add only when a concrete function is required |
| `argmin`, `russell_ode` | Defer | Multidimensional optimisation / stiff ODE. Bisection/Newton/Brent and RK4 are ~150 lines and belong in `calc-solvers` |
| `plotters` | Defer | Has a pure-Rust SVG backend, but default features pull font/bitmap machinery. Revisit if axis/layout work balloons |
| `resvg` / `tiny-skia` | Defer | Only needed for PNG/PDF export |
| `redb` | Fallback for storage | Pure-Rust KV, zero native deps — escape hatch if Android SQLite builds misbehave |
| `sqlx` | Reject | Async runtime + build-time DB coupling; no benefit for our access pattern |
| `i18n-embed`, `sys-locale` | Defer | Add when locale negotiation/fallback grows |
| `chrono` / `time` / `jiff` | Defer | Store epoch-millis `i64`; format in the UI. `jiff` is the leading candidate when civil-time logic appears |
| `dirs` | Defer (desktop-only) | Android app-data dir must come from the platform layer, not `dirs` |
| `anyhow` | UI/app only | Fine at the binary edge; never in library public APIs |
| `faer` | Defer | Performance upgrade path if `nalgebra` becomes a bottleneck |

---

## 6. Workspace configuration

The following files are authoritative; this section only records their intent.

| File | Purpose |
|---|---|
| `Cargo.toml` | Workspace members, shared deps, lints, profiles. Edition 2024. `rust-version` policy floor is `1.100.1` (current toolchain); the true dependency-imposed floor is **1.89** (`rusqlite 0.44` and `nalgebra 0.35`); lowering it changes MSRV-aware resolution and requires full re-verification. |
| `rust-toolchain.toml` | Pinned Rust channel; `rustup show` installs it. |
| `rustfmt.toml` | Stable options only; no nightly-only knobs. |
| `deny.toml` | License / advisory / duplicate / banned / source gate. Every addition to the license allow-list must be a reviewed decision and recorded with the originating crate. |
| `.cargo/config.toml` | Aliases only; no machine-specific NDK paths. |
| `.github/workflows/ci.yml` | Four jobs: `quality` (Linux, fmt + clippy + test + boundary check), `build` (Windows + macOS matrix), `deny`, and `android` (disabled until SDK/NDK/minSdk pins are confirmed). |
| `scripts/check-boundaries.sh` | Enforces the crate dependency graph from §3 and §4. |

---

## 7. Android build requirements

Open question 7 from the approval: **minimum Android API level is still undecided** and gates the CI Android job.

Known requirements:
- JDK 17.
- Android SDK (platform + build-tools + platform-tools).
- Android NDK.
- `ANDROID_HOME` and `NDK_HOME` (or `ANDROID_NDK_HOME`) set.
- Targets: `aarch64-linux-android` (primary), plus `armv7-linux-androideabi`, `x86_64-linux-android` (emulator), `i686-linux-android` (optional).
- Build through `dx` (which wraps the NDK toolchain); `cargo-ndk` is the fallback for manual library builds.
- **Do not commit NDK paths to `.cargo/config.toml`** — they are machine-specific.
- Android constraints that shape the architecture: no home directory (app-private files dir resolved by `src/platform/` and injected into `calc-storage::open(path)`), no process spawning, WebView version fragmentation, and larger binary sizes.

`rusqlite/bundled` compiles C: the `cc` crate honours `CC_<target>`; if the NDK clang isn't picked up automatically, set it explicitly in the Android CI job.

---

## 8. Phased plan

| Phase | Scope | Exit criteria |
|---|---|---|
| **P0 — Skeleton & de-risk** | Workspace, toolchain pin, lints, CI, `cargo-deny`, empty crates, Dioxus shell. **Dependency/version/license verification.** **Android smoke build of the empty UI.** | `cargo check --workspace` and `dx serve` (desktop) green; debug APK installs and launches; `cargo deny check` clean; versions/licenses recorded in this doc |
| **P1 — Vertical slice** | `docs/grammar.md` approved → domain types, parser, unit registry (SI core), scalar evaluation, application facade, minimal calculator screen. Snapshot + property tests. | `"2+3*4"` and `"5 m + 3 ft"` produce correct, dimension-checked results through the UI on desktop and Android |
| **P2 — Persistence & i18n** | `calc-storage` + migrations; history/settings; Fluent catalogs; theming; `tracing`. **Android SQLite build proof.** | History survives restart on all four platforms; locale switch works; no native-dep regressions |
| **P3 — Engineering surface** | `calc-plot` (SVG), `calc-linear-algebra`, `calc-solvers` | Plot renders inline in the WebView; matrix ops and root finding covered by tests |
| **P4 — Symbolic decision gate** | Resolve ADR D1 (license + Android + native-dep due diligence), then in-house scoped CAS or licensed engine; exact arithmetic; complex-mode completion | Written ADR; no license contamination; Android build still green |
| **P5 — Hardening** | Release packaging, CI matrix incl. Android, performance/cancellation, crash symbolication | Signed artifacts for four platforms; reproducible builds |

**P0 exit checklist:**
- [ ] Scaffold applied; `cargo check --workspace` green.
- [ ] Dependency versions verified against crates.io and recorded in §5.1.
- [ ] `cargo deny check` clean, or every exception documented with its originating crate.
- [ ] `dx serve` renders on desktop (Linux and at least one of Windows/macOS).
- [ ] Debug APK builds, installs, launches.
- [ ] Boundary script passes in CI; CI green on all three desktop OSes.
- [ ] This document and the ADR log committed; repository org and license files set.
- [ ] Minimum Android API level decided.

---

## 9. Risk register

| Risk | Severity | Mitigation |
|---|---|---|
| **Symbolica license / Android support unknown** | **Critical** | ADR D1 gate in P4; trait boundary; in-house scoped CAS as the license-clean default |
| Dioxus API churn; `dx` ↔ crate version lockstep; mobile maturity | High | Exact pinning; P0 Android smoke build; UI isolated behind `calc-application` so the framework is replaceable |
| `uom` compile-time vs runtime mismatch | High | Runtime dimension model (ADR D3); documented angle-dimension deviation |
| Grammar ambiguity (implicit multiplication, `%`, unit suffixes, unary minus vs `^`, decimal separator) | High | `docs/grammar.md` **before** the parser; golden/snapshot tests; input locale fixed to `.` initially |
| Float expectations (`0.1+0.2`), cross-platform `libm` divergence | Medium | Explicit display-rounding policy in `calc-numeric`; exact mode planned; `libm` feature as a determinism escape hatch |
| AST representation churn when CAS arrives (boxed tree → arena/hash-consing) | Medium | Keep `Expr` construction/accessor-based; accept a contained refactor; record in ADR |
| Long computations blocking the UI thread | Medium | Synchronous, pure application API + cooperative cancel token (`AtomicBool`); UI dispatches to a worker |
| Android native builds (`libsqlite3-sys`) | Medium | P2 proof build; `redb` fallback behind the storage seam |
| Feature unification / compile-time bloat | Low | Resolver 3, `default-features = false`, optional `serde`, explicit member list |
| License contamination via transitive deps | Medium | `cargo-deny` gate in CI from P0 |

---

## 10. Change log

Record material changes here so the document's provenance is traceable.

| Date | Commit | Change |
|---|---|---|
| 2026-12-22 | `f0369ff` | Initial version; approved decisions D1–D5 recorded; `calc-storage` has a real manifest (deviation from D5) |
