---
name: rust-no-tokio-fast-loop
description: >-
  High-velocity Rust development workflow for pure-Rust, #![forbid(unsafe_code)],
  zero-Tokio workspaces (such as fcast and traverso-sim). Enforces sync-first design,
  signatures-first type checks, short-circuiting nextest verification, panic-dump JSON
  artifacts, compact module caps, and Apple Silicon optimizations.
---

# Zero-Tokio Pure-Rust Fast Agent Loop

Optimize coding-agent velocity in strict `#![forbid(unsafe_code)]`, zero-Tokio Rust workspaces by eliminating linker round-trips, shrinking diagnostic token noise, and constraining API guesswork.

## 1. Sync-First Approved Palette (Avoid Runtime Guesswork)

- **Default to synchronous Rust** for all domain logic, parsing, math, and state machines — sync borrow-checker errors are solved in one pass instead of fighting `Send + Sync + 'static` future-pinning errors.
- Restrict async executors (`asupersync`) strictly to concurrent I/O, daemon lanes, and server transport boundaries.
- Never pull banned crates (`tokio`, `reqwest`, `hyper`, `ort`, `openssl-sys`, `rusqlite`, `sqlx`, `petgraph`, `clap`) or unapproved executors (`smol`, `async-std`, `ureq`) into default workspace builds.
- Use shared typed `Serialize`/`Deserialize` DTOs (`#[serde(deny_unknown_fields)]` on untrusted protocol/config inputs) and table-driven routing/dispatch (`match` tables or declarative spec registries) for CLI and protocol glue.
- **Security & arithmetic hygiene (ANSSI Rust):** Use `checked_*`/`saturating_*` on untrusted or epoch integer arithmetic, validate `.is_finite()` on all `f64` costs/scores/thresholds (fail closed on `NaN`/`±Inf`), pass explicit arg arrays + `--` separators to `std::process::Command` (never `sh -c`), enforce `O_CLOEXEC` / FD hygiene, and keep `deny.toml` (`cargo deny check`) + unused-dependency pruning (`cargo machete`) clean.
- **Strictly additive Cargo features (`dep:` syntax):** Every optional feature must be strictly additive (`foo = ["dep:foo"]`) so enabling any feature combination never disables functionality or removes public types. Whenever adding or editing `[features]`, gate with `cargo check --workspace --all-targets --all-features --offline` and `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`.
- **Zero-Stub Vertical Slices & E2E Tests:** Never ship hardcoded toy fixtures behind public CLI commands or leave TUI/UI modules wired only in unit tests. Every public CLI subcommand and interactive view must be exercised end-to-end against real store/file state (which also catches CLI alias collisions shadowing subcommands).
- **Shared `asupersync` Runtime & Live DNS Hygiene:** Never construct `RuntimeBuilder::current_thread()` per HTTP/LLM/search request; use a re-entrancy-safe thread-local `async_rt::block_on` (`try_borrow_mut` with scoped fallback). Resolve hostnames with `std::net::ToSocketAddrs` (avoids `asupersync::net::lookup_all` hangs on `current_thread`), validate every returned IP fail-closed against SSRF, and prefer IPv4 when both `A` and `AAAA` records exist so IPv4-only networks don't stall on unreachable IPv6.
- **Strict CLI Input & Secret Hygiene:** Reject invalid/non-finite numeric flags (`--budget-usd`, thresholds) with usage errors instead of silent `.unwrap_or(...)` fallbacks. Resolve secrets from process env with `<data_root>/.env` (`0600`, created atomically via `OpenOptionsExt::mode(0o600)`) fallback, hold in-memory API keys in `zeroize::Zeroizing<String>`, and never hardcode or commit keys.
- **Wall-Clock Billing vs. Epistemic `--as-of` & Fail-Closed Zero Caps:** `--as-of` is strictly an epistemic `INV-03` evidence fence; metered spend, daily search credit budgets, and `recorded_utc` MUST charge wall-clock UTC (`now_rfc3339_sec()`, canonicalized to `...Z` on insert). Never gate budget checks with `if budget > 0` (`0` means zero paid calls allowed).
- **Fail-Closed Parsers & Chokepoint Deduplication (`just pmd-cpd`):** Default date-only `YYYY-MM-DD` / daily `YYYYMMDD00` timestamps to `T23:59:59Z` (`INV-03`); check `s.is_ascii()` or `is_char_boundary` before byte slicing; match only bounded well-formed HTML tags (never greedy bare `<`); split URL authority on `['/', '?', '#']` with exact/leading-dot host checks; evict terminal `Closed`/`Cancelled` entries from bounded `MAX_SESSIONS`/`MAX_JOBS` maps; write content-addressed blobs via temp + `fs::rename`; and run two-pass PMD 7 CPD (`pmd-cpd-clone-audit`) so SSRF/scrubbing/timestamp chokepoints are never copy-pasted across modules.
- **Exhaustive Concurrency Verification (`stateright` in `[dev-dependencies]`):** For lease fencing (`LeaseEpochGuard`), crash/restart recovery, budget reservations, and multi-actor state machines, add `stateright` strictly under `[dev-dependencies]` (zero impact on `GATE-01` compiled runtime graph; pulls zero Tokio/OpenSSL) and write an exhaustive `stateright::Model` test proving `Always` safety invariants and `Sometimes` crash-recovery reachability alongside `Kani`.
- **MCP Catalog Budgeting (`mcpfs` pattern):** Cap `tools/list` and `resources/list` responses by both projected node count (`max_nodes`) and serialized byte size (`max_bytes`) with deterministic `nextCursor` pagination so large catalogs never blow an agent's context window.
- **Copyleft License Hygiene (`AGPL-3.0-only` / `GPL-3.0`):** Never make an `AGPL-3.0`/`GPL-3.0` crate a mandatory dependency of an MIT workspace; isolate behind an opt-in Cargo feature (e.g. `ergodis-exact = ["dep:ergodis"]`) or an out-of-process RPC seam so default MIT builds stay 100% MIT.

## 2. Two-Phase Inner Edit Loop (Seconds vs. Minutes)

1. **Type-graph check first:** For new modules or traits, scaffold structs, enums, traits, and signatures first (using temporary `todo!()` — never committed) and verify the type graph without codegen or linking:
   ```bash
   cargo check -p <crate> --tests --offline --message-format=short
   ```
   Only drop `--message-format=short` if a multi-span borrow error needs full ASCII context.
2. **Single short-circuiting crate gate:** After filling in bodies, run one short-circuiting command (`just verify-crate <crate> [test]`) instead of chaining 4 separate tool calls:
   ```bash
   cargo fmt --all -- --check && \
   cargo check -p <crate> --tests --offline --message-format=short && \
   cargo clippy -p <crate> --all-targets --offline --message-format=short -- -D warnings && \
   RUST_BACKTRACE=0 cargo nextest run -p <crate> --test <name> --offline --fail-fast --status-level fail --final-status-level fail
   ```
   - `RUST_BACKTRACE=0` eliminates 80–150 lines of `std::rt` frame noise while preserving panic message + `file:line:col`.
   - `--fail-fast --status-level fail --final-status-level fail` outputs zero lines for passing tests and stops on the first failure.

## 3. Deterministic Failure Inspection & Small Modules

- **Structured failure artifacts instead of `println!` loops:** In HTTP/cassette E2E tests, attach an RAII panic-dump guard (e.g., `CassetteHttpTransport::artifact_guard("target/e2e_artifacts/<test>.json")`) so failing tests automatically emit a secret-scrubbed JSON request/response ledger.
- **External replay fixtures:** Place large mock/replay JSON payloads in `crates/<crate>/tests/fixtures/*.json` loaded via `include_str!` rather than inline string literals.
- **Compact file-size cap:** Keep new `.rs` files `<= ~450` LOC and split into domain submodules before crossing `600` LOC.

## 4. macOS Apple Silicon (M3) Local Ergonomics

- **Exclude build directories from Spotlight & Time Machine** (local, zero git diff):
  ```bash
  touch target/.metadata_never_index
  tmutil addexclusion target/
  ```
- **Opt-in native release benchmarks (`just bench-native`):** Pass `RUSTFLAGS="-C target-cpu=native"` and cap `RAYON_NUM_THREADS` to P-core count (`sysctl -n hw.perflevel0.physicalcpu`) into a separate `--target-dir target/native-release` rather than polluting `.cargo/config.toml`.
- Keep `RUSTC_WRAPPER=sccache` opt-in (`just test-cached`) so sandboxed builds and fresh clones never break.
- **Alternative Rust Backends (`forge` / `0xtlt/forge`):** Before adopting `forge` for daily dev, run `forge doctor` and verify that a prebuilt `librustc_codegen_forge` plugin matches the repo's exact `rust-toolchain.toml` (e.g., `nightly-2026-11-30`). If mismatched, `forge` falls back 100% to LLVM with `0` `~/.forge/store` hits — keep standard `cargo` (`-Z threads=4`) authoritative until the plugin matches, and always keep LLVM `rustc` authoritative for CI and tagged releases.

## 5. Hybrid `justfile` + `cargo xtask` (macOS & Arch Linux)

- **Clean Split (`just` for dev/build profiles, `cargo xtask` for workspace invariants):**
  - `justfile` bootstraps `PATH` across macOS Homebrew and Arch Linux (`/usr/bin`, `~/.cargo/bin`, `~/.elan/bin`), auto-enables `mold` (`-C linker=clang -C link-arg=-fuse-ld=mold`) on Arch Linux when `clang` + `mold` are installed (`just dev`, `just build-native`), and detects P-cores (`sysctl` on macOS, `nproc` on Linux) for `just bench-native`.
  - `xtask/` is an **excluded standalone zero-dependency (`std`-only) workspace** (`exclude = ["xtask"]` in root `Cargo.toml`, uniquely named `<repo>-xtask` so shared Cargo nightly `build.build-dir` caches never collide across sibling repos, and aliased via `.cargo/config.toml` `xtask = "run --manifest-path xtask/Cargo.toml --target-dir target/xtask --quiet --"`), always invoking `std::env::var("CARGO")` so it inherits `rust-toolchain.toml` without contaminating production `GATE-01` crate counts.
- **Target & `build-dir` Isolation Against `rust-analyzer` Contention:** `just verify` exports both `CARGO_TARGET_DIR=target/verify` and `CARGO_BUILD_BUILD_DIR=target/verify` before invoking `cargo xtask validate` (`arch` → `hygiene` → `release-check` → `notices --check` → `lint` → `features` → `docs` → `pmd` → `lean` → `test`) so heavy verification runs never contend for `target/.cargo-lock` or a shared global `build-dir/.cargo-lock`.
- **Ratcheted Baseline Rollouts (`.xtask-baseline.toml`) & Dual `--check` / `--fix` Notices:** Keep `default_max_file_lines = 600` and PMD Pass-1 clone/token ceilings ratcheted in `.xtask-baseline.toml`, and run `cargo xtask notices` whenever `Cargo.lock` changes so `THIRD_PARTY_NOTICES.md` passes `cargo xtask notices --check` in CI.
