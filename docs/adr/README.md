# Decision log
| ID | Decision | Status |
|----|----------|--------|
| D1 | Symbolic engine deferred; Symbolica blocked on license + Android + native-dep due diligence | Approved |
| D2 | Hand-written lexer + Pratt parser; Chumsky is the reversible fallback | Approved |
| D3 | Runtime dimension model; uom rejected for the core (compile-time vs runtime) | Approved |
| D4 | rusqlite + bundled SQLite; redb is the pure-Rust fallback | Approved |
| D5 | Phased crate activation; deferred crates are directories until their phase | Approved |