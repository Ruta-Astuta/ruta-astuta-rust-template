# `ruta-astuta-rust-template`

Turnkey boilerplate repository for **Ruta Astuta** pure-Rust (`#![forbid(unsafe_code)]`, zero-Tokio, Edition 2024) projects engineered for high-velocity development with **Antigravity** and **Kani** formal verification.

---

## What Is Included

* **[`AGENTS.md`](./AGENTS.md):** Minimal, high-signal agent ruleset (fast `cargo check --message-format=short` loop, short-circuiting `verify-crate` gate, Kani `--harness <name>` + `kani::cover!` rules, `GATE-01` sync/non-Tokio palette, `~300–400` LOC scoped blind-diff reviews).
* **[`.agents/skills/`](./.agents/skills/):** Four auto-discovered Antigravity workspace skills:
  * `kani-formal-verification` — Symbolic state machines, non-interference, differential equivalence, `stub_verified` contracts, mandatory `kani::cover!` anti-vacuity, and `-Z concrete-playback --concrete-playback=inplace`.
  * `rust-deterministic-testing` — 4-layer verification pyramid, zero-sleep determinism, in-process cassettes + panic-dump JSON ledgers, external `tests/fixtures/*.json`, and fail-fast `cargo-nextest`.
  * `rust-no-tokio-fast-loop` — Sync-first palette, signatures-first edit loop, ANSSI arithmetic/serde/subprocess hygiene, compact module caps, and Apple Silicon optimizations.
  * `scoped-blind-review-workflow` — TDD (`GATE-15`) + redacted `~300–400` LOC `code-reviewer` and `red-team` parallel audits (`arXiv:2603.18740`, `arXiv:2606.15689`).
* **Pinned Nightly & Build Config:** [`rust-toolchain.toml`](./rust-toolchain.toml) (`nightly-2026-11-30`), [`.cargo/config.toml`](./.cargo/config.toml) (shallow gitoxide fetches, `fine-grain-locking = true`, `-Z threads=4` on Apple Silicon), [`justfile`](./justfile), [`clippy.toml`](./clippy.toml), [`deny.toml`](./deny.toml).
* **Starter Crate + `GATE-01` Guard + Kani Example:** [`crates/app-core`](./crates/app-core) with a compiling `workspace_topology_dag` banned-crate test and a non-vacuous Kani symbolic state-machine harness.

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
2. Rename `crates/app-core` and update `Cargo.toml`, `AGENTS.md` (roadmap pointer), and `README.md`.
3. Run the initial setup & verification:
   ```bash
   cargo fetch
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets --offline --message-format=short -- -D warnings
   cargo test --workspace --offline
   ```
4. Open the repo in **Antigravity** — `AGENTS.md` and all 4 `.agents/skills/*/SKILL.md` skills load automatically.
