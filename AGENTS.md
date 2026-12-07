# Agent Instructions (Template)

> Replace this header with a pointer to your active implementation plan (`docs/plans/...`). Bundled rules (`.agents/rules/security-and-epistemic-chokepoints.md`) and 8 workspace skills under `.agents/skills/` (`frankensqlite-sql`, `kani-formal-verification`, `pmd-cpd-clone-audit`, `rust-deterministic-testing`, `rust-no-tokio-fast-loop`, `rust-prune-tests`, `scoped-blind-review-workflow`, `teamwork-yardstick-optimization`) are discovered automatically by Antigravity.

## Required Commands & Environment
- **Toolchain:** Pinned in `rust-toolchain.toml` (`nightly-2026-11-30`, Edition 2024) with `.cargo/config.toml` shallow gitoxide fetches and `fine-grain-locking = true`.
- **CWD, 3-tier tests & Kani boundary:** Always `cd` into the repo root before running `cargo` (with `/opt/homebrew/opt/rustup/bin` on `PATH`) so `rust-toolchain.toml` activates. Run `fast-sandbox` (zero sockets/sleeps) as the default inner loop, isolate socket tests in `wire_*.rs` (`wire-net`), and keep Kani strictly on bounded integer/enum/FSM/isolation kernels (`<= 10s`/harness) while routing string/UTF-8/byte-slicing parsers to `proptest` + deterministic mutators.
- **Common Rust/Serde/UTF-8 pitfalls:** Never slice `&str` at raw byte offsets without `floor_char_boundary`/`ceil_char_boundary`; call `de.end()` on `serde_json::Deserializer::from_slice`; box large `Err` variants; scrub secrets *before* truncation; use `.agents/skills/` (never deprecated `.agent/workflows/`).
- **First run on a fresh clone (online once):** `cargo fetch` to populate the local Cargo registry and git dependencies.
- **Fast inner edit loop (run before `cargo test`):**
  - For large new modules/traits, scaffold types + signatures first (temporary `todo!()` strictly during TDD Red — never commit) and run `cargo check -p <crate> --tests --offline --message-format=short` (or `just check-fast <crate>`). Only drop `--message-format=short` if a multi-span borrow error needs full context.
  - Run a single short-circuiting crate gate (`just verify-crate <crate> [test]`) using `RUST_BACKTRACE=0` and `cargo nextest run --fail-fast --status-level fail --final-status-level fail` (falling back to `cargo test -q --message-format=short`).
- **Pre-commit gate (before review/commit):**
  - `just verify` (runs `cargo xtask validate` in isolated `CARGO_TARGET_DIR=target/verify CARGO_BUILD_BUILD_DIR=target/verify`: `arch` → `hygiene` → `release-check` → `notices --check` → `lint` → `features` → `docs` → `pmd` → `test`, plus `just deslop`)
  - Individual checks: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --offline --message-format=short -- -D warnings`, `cargo test --workspace --offline`
- **Kani bounded model checking (`L0` pure core only):**
  - Iterate on a single harness with `cargo kani -p app-core --harness <name> --output-format=terse --solver kissat --target-dir target/kani`; run the full core suite (`just kani-vacuity`, isolating `CARGO_TARGET_DIR=target/kani` and `CARGO_BUILD_BUILD_DIR=target/kani`) at the pre-commit gate (**never** pass `--no-assertion-reach-checks`). Every harness must include explicit `kani::cover!` non-vacuity witnesses and gate its module with `#[cfg_attr(not(rust_analyzer), cfg(kani))]`.

## Non-Negotiable Architecture & Safety Constraints
- **`#![forbid(unsafe_code)]`:** Never introduce `unsafe` across any workspace crate.
- **No panicking shortcuts in committed code:** Zero `unwrap()`, `expect()`, `panic!()`, `todo!()`, `unimplemented!()` in committed library/CLI code (temporary `todo!()` stubs are permitted strictly during the TDD Red phase / signatures-first check).
- **`GATE-01` Approved Sync / Non-Tokio Palette:** Default to **synchronous Rust** for all domain logic, parsing, math, and state machines (`L0` `crates/app-core` must remain 100% pure and I/O-free; use `asupersync` only at concurrent I/O or server transport boundaries in `L1+`). Never introduce banned default crates (`tokio`, `reqwest`, `hyper`, `ort`, `openssl-sys`, `rusqlite`, `sqlx`, `petgraph`, `clap`) or unapproved executors (`smol`, `async-std`, `ureq`).
- **Quarantine Adapter Escape Hatch (`crates/bridge-*`, requires explicit user approval):** Never relax root `[workspace.lints]` (`unsafe_code = "forbid"`) or weaken `crates/app-core` (`L0`). If a project unavoidably requires a C/FFI, copyleft, or foreign-async SDK, ask for **explicit user approval** first, isolate it inside a dedicated `crates/bridge-<vendor>` (`L1`) crate behind a narrow, safe synchronous or channel-backed trait boundary, and explicitly register it in both `deny.toml` (`wrappers = ["bridge-<vendor>"]`) and `xtask/src/repo_spec.rs` (`QUARANTINE_CRATES`) with `unsafe_code = "warn"`, `unsafe_op_in_unsafe_fn = "deny"`, and documented `// SAFETY:` invariants.
- **Compact Module Cap:** Keep new `.rs` files `<= ~450` LOC and split into domain submodules before crossing `600` LOC.
- **Security & Arithmetic Hygiene:** Use `checked_*`/`saturating_*` integer math, fail closed on non-finite `f64` (`.is_finite()`), add `#[serde(deny_unknown_fields)]` on untrusted DTOs, and pass explicit arg arrays + `--` separators to `std::process::Command`.

## Task Execution & Review Workflow
1. **TDD first (`GATE-15`):** Write failing integration test(s) before production code and observe them fail. Put large replay/mock payloads in `crates/<crate>/tests/fixtures/*.json` loaded via `include_str!`.
2. **Scoped Blind-Diff Review:** Dispatch `code-reviewer` and `red-team` subagents on bounded diff slices (**target `~300–400` LOC, `800` LOC hard ceiling**) with **PR titles, commit messages, plan prose, and intent framing redacted** (`arXiv:2603.18740`, `arXiv:2606.15689`) — pass raw `git diff`/file paths + objective invariants only.
3. **Harden & Re-verify:** Fix all Critical/High findings, add permanent regression tests, run fresh verification commands, and commit atomically.
