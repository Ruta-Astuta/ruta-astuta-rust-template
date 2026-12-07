# Changelog

All notable changes to this project are documented in this file.

## [0.1.0] - 2026-12-07

### Added
- Initial pure-Rust `#![forbid(unsafe_code)]`, zero-Tokio workspace template (`app-core`).
- Hybrid macOS + Arch Linux `justfile` and standalone zero-dependency `cargo xtask` invariant runner (`arch`, `hygiene`, `pmd`, `features`, `docs`, `notices`, `release-check`, `validate`).
- Automated GitHub Actions CI (`rustfmt`, `clippy -D warnings`, `cargo xtask validate`, `cargo-deny`, `cargo-audit`) and PMD 7 CPD clone-drift auditing skill.
