# `ruta-astuta-rust-template`

Turnkey boilerplate repository for **Ruta Astuta** pure-Rust (`#![forbid(unsafe_code)]`, zero-Tokio, Edition 2024) projects engineered for high-velocity development with **Antigravity** and **Kani** formal verification.

---

## What Is Included

* **[`AGENTS.md`](./AGENTS.md) & [`.agents/rules/`](./.agents/rules/):** Agent guardrails covering the fast `cargo check --message-format=short` loop, `just verify`, `just kani-vacuity`, `GATE-01` sync/non-Tokio palette, **Quarantine Adapter (`crates/bridge-*`)** escape hatch, and security/epistemic chokepoints.
* **[`.agents/skills/`](./.agents/skills/):** Eight auto-discovered Antigravity workspace skills:
  * `frankensqlite-sql` — Sync `fsqlite` transactional patterns and schema hygiene.
  * `kani-formal-verification` — Symbolic state machines, non-interference, differential equivalence, `stub_verified` contracts, mandatory `kani::cover!` anti-vacuity, and `-Z concrete-playback --concrete-playback=inplace`.
  * `pmd-cpd-clone-audit` — Two-pass PMD 7 CPD structural duplication & clone-drift auditing.
  * `rust-deterministic-testing` — 4-layer verification pyramid, zero-sleep determinism, in-process cassettes + panic-dump JSON ledgers, external `tests/fixtures/*.json`, and fail-fast `cargo-nextest`.
  * `rust-no-tokio-fast-loop` — Sync-first palette, signatures-first edit loop, ANSSI arithmetic/serde/subprocess hygiene, compact module caps, macOS & Arch Linux hybrid `just` + `cargo xtask` ergonomics (plus optional `sem` entity-impact lookup).
  * `rust-prune-tests` — Test pyramid scanner (`just prune-tests`), quality warnings, duplicate/layer-overlap detection, and fault-injected survivor verification (`verify-fault`).
  * `scoped-blind-review-workflow` — TDD (`GATE-15`) + redacted `~300–400` LOC `code-reviewer` and `red-team` parallel audits (`arXiv:2603.18740`, `arXiv:2606.15689`).
  * `teamwork-yardstick-optimization` — Multi-agent optimization and throughput benchmarking patterns.
* **Pinned Nightly, Hybrid Build & Verification Suite:** [`rust-toolchain.toml`](./rust-toolchain.toml) (`nightly-2026-11-30`), [`.cargo/config.toml`](./.cargo/config.toml) (shallow gitoxide fetches, `fine-grain-locking = true`, `-Z threads=4` preserved locally and disabled in Linux CI via `ci.yml`), [`justfile`](./justfile) (macOS + Arch Linux `mold`/`target-cpu=native` dev/build profiles & isolated `target/verify` / `target/kani`), [`xtask/`](./xtask) (excluded zero-dependency `cargo xtask` invariant suite), [`clippy.toml`](./clippy.toml), [`deny.toml`](./deny.toml).
* **3-Crate Reference DAG (`L0 → L1 → L2`):**
  * [`crates/app-core`](./crates/app-core) (`L0`) — Pure zero-I/O domain types, port traits (`LedgerStore`), and Kani symbolic harnesses (`just kani-vacuity`).
  * [`crates/app-infra`](./crates/app-infra) (`L1`) — Deterministic persistence adapters (`InMemoryLedgerStore`, atomic `FileLedgerStore`).
  * [`crates/app-cli`](./crates/app-cli) (`L2`) — Thin `ExitCode` CLI entrypoint wiring `app-infra` into `app-core`.

---

## Prerequisites & macOS (`Homebrew`) Setup

```bash
# Required: Xcode Command Line Tools + rustup (puts nightly-2026-11-30 on PATH)
xcode-select --install
brew install rustup
echo 'export PATH="/opt/homebrew/opt/rustup/bin:$PATH"' >> ~/.zshrc

# Recommended workflow tools
brew install ripgrep gh just

# Optional performance tools
brew install cargo-nextest sccache
```

* **No system C libraries needed:** Do **not** install `openssl`, `sqlite`, `cmake`, or `pkg-config` for default pure-Rust builds.
* **Optional Kani formal verification (via Cargo — bundles CBMC + `kissat` under `~/.kani/`):**
  ```bash
  cargo install --locked kani-verifier
  cargo kani setup
  ```
* **Optional macOS Spotlight & Time Machine exclusion (stops `mds_stores` I/O contention on `target/`):**
  ```bash
  mkdir -p target
  touch target/.metadata_never_index
  tmutil addexclusion target/
  ```

---

## Starting a New Project From This Template

1. Create a new repository from `Ruta-Astuta/ruta-astuta-rust-template` (or clone and re-init git).
2. Customize crate names or extend [`xtask/src/repo_spec.rs`](./xtask/src/repo_spec.rs) (`LAYER_RANKS`, `FEATURE_MATRIX`), `Cargo.toml`, `AGENTS.md` (roadmap pointer), and `README.md`.
3. Run the initial setup & full verification suite (supports both macOS Homebrew and Arch Linux with `mold` + `clang`):
   ```bash
   cargo fetch
   just env
   just verify
   ```
4. Open the repo in **Antigravity** — `AGENTS.md`, `.agents/rules/`, and all 8 `.agents/skills/*/SKILL.md` skills load automatically. Run `just prune-tests` periodically to keep tests lean.
