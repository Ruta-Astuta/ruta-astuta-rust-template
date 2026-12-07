# Changelog

All notable changes to this project are documented in this file.

## [0.1.0] - 2026-12-07

### Added
- 3-crate reference DAG (`app-core` L0 pure domain & Kani → `app-infra` L1 persistence adapters → `app-cli` L2 thin entrypoint) with a `crates/bridge-*` Quarantine Adapter policy in `AGENTS.md`, `deny.toml`, and `xtask`.
- Hybrid macOS + Arch Linux `justfile` and standalone zero-dependency `cargo xtask` invariant runner (`arch`, `hygiene`, `pmd`, `features`, `docs`, `notices`, `release-check`, `validate`).
- Automated GitHub Actions CI (`cargo fetch --locked`, `rustfmt`, `clippy -D warnings`, `cargo xtask validate`, `cargo-deny`, `cargo-audit`, single-threaded `-Z threads=1`/default override on CI) and PMD 7 CPD clone-drift auditing skill.
