---
name: rust-deterministic-testing
description: >-
  Lean, high-signal testing strategy for pure-Rust, local-first workspaces (fcast, traverso-sim).
  Enforces deterministic clocks/PRNGs, zero sleep flakiness, 4-layer verification pyramid
  (property/invariance, in-process contract/cassette, red-team regressions, Kani playback),
  panic-dump JSON ledgers, and fail-fast nextest guardrails.
---

# Deterministic Pure-Rust Testing Strategy

Tailored to `#![forbid(unsafe_code)]`, zero-Tokio workspaces with embedded storage (`fsqlite`), offline HTTP cassettes, and Kani formal proofs.

## 1. The 4-Layer Verification Pyramid

1. **Layer 1 — Pure Math, Property & Invariance Tests:**
   - `proptest` and deterministic heavy-tailed permutation/sharding invariance (`bitrep::SumF64` `0`-ULP order invariance, `RelSketch` merge associativity, golden math vectors).
   - Fixed seeds only (`PCG64DXSM`) — never `rand::thread_rng()` in tests.
2. **Layer 2 — In-Process Integration & Contract Tests:**
   - Test public behavior (Arrange-Act-Assert), never private implementation details.
   - Use real embedded `OperationalStore::open` inside `TempDir` and shared typed `Serialize`/`Deserialize` DTOs across client/server boundaries.
   - Enforce architectural boundaries via tests (`workspace_topology_dag` `GATE-01`, `compile_fail` doctests for `BlindStoreView` / `ActorIntelView`).
3. **Layer 3 — Adversarial & Red-Team Regressions:**
   - Every Critical/High finding from `code-reviewer` or `red-team` gets a permanent regression test (injection payloads, `NaN`/`±Inf`/overflow boundaries, stale-epoch races, dangling symlinks, secret scrubbing).
4. **Layer 4 — Formal Verification + Concrete Playback:**
   - Pair Kani symbolic state-machine proofs (`kani::cover!` non-vacuity) with `-Z concrete-playback --concrete-playback=inplace` so any solver counterexample becomes a permanent `nextest` regression test.

## 2. Test Doubles, Fixtures & Inspection Hygiene

- **Default to in-process `CassetteHttpTransport`** (zero sockets, 100% sandbox-safe, sub-millisecond). Reserve loopback sockets (`127.0.0.1:0` / UDS) strictly for wire-level transport tests.
- **Panic-dump JSON ledgers instead of `println!` loops:** Attach `CassetteHttpTransport::artifact_guard("target/e2e_artifacts/<test>.json")` on complex E2E tests so failures emit a scrubbed request/response ledger automatically on panic.
- **Externalize large fixtures:** Put multi-line JSON/CSV replay payloads in `crates/<crate>/tests/fixtures/*.json` loaded via `include_str!` instead of inline `r#"{...}"#` blobs.

## 3. Strict Anti-Flake & Speed Guardrails

- **No wall-clock sleeps:** Never use `std::thread::sleep` to synchronize logic or test timeouts; inject explicit `now_epoch` / virtual clocks.
- **No silent invariant skips:** Do not silently `return;` past a required invariant assertion just to make a test green.
- **Fail-fast quiet execution:** Always run agent inner-loop tests with:
  ```bash
  RUST_BACKTRACE=0 cargo nextest run -p <crate> --test <name> --offline --fail-fast --status-level fail --final-status-level fail
  ```
- **Speed budget:** Keep offline unit and integration tests `< 2s` each; isolate heavier release/native benchmarks behind opt-in `just bench-native`.
