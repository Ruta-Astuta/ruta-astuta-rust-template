---
name: kani-formal-verification
description: >-
  Guides writing, running, and debugging Kani bounded model-checking harnesses in Rust
  using symbolic state machines, differential equivalence, function contracts (stub_verified),
  mandatory kani::cover! anti-vacuity checks, and concrete-playback regression loops.
  Use when adding formal proofs, verifying state machines, checking non-interference/isolation,
  or debugging Kani counterexamples.
---

# Kani Formal Verification for Rust Agents

Use Kani to prove invariants that unit tests miss (1-in-4-billion integer/float/state-interleaving corner cases) while keeping solver times sub-second to tens of seconds.

## 1. Choose the Right Harness Pattern

1. **Symbolic State Machine (`4–6` arbitrary steps) — Highest ROI for domain logic:**
   - Pick arbitrary actions and payloads via `kani::any()` inside a bounded `for _ in 0..5` loop.
   - Assert core invariants after every step (e.g., `spent <= cap`, `record_ts <= cutoff`, `no_tool_dispatch_outside_ready`, `stale_epoch_rejected`).
   - Always add `kani::cover!` proving valid transitions and edge branches are actually reachable.

2. **Non-Interference / Compartment Isolation (`BlindStoreView`, `ActorIntelView`):**
   - Construct two worlds/states that agree on public/blind fields and hold arbitrary (`kani::any()`) differing values in secret/future fields.
   - Assert that the projected view or pure decision function returns bit-identical outputs (`assert_eq!(out_a, out_b)`).

3. **Differential Equivalence (`fast(x) == ref_impl(x)`):**
   - Compare an optimized implementation (SIMD, bit-twiddling, fast parser, sharded reducer) against a dead-simple safe reference across symbolic `kani::any()` inputs.
   - Works under `#![forbid(unsafe_code)]` as well as audited `unsafe` kernels.

4. **Compositional Proofs via Function Contracts (`-Z function-contracts`):**
   - Annotate low-level helpers with `#[cfg_attr(kani, kani::requires(...))]` and `#[cfg_attr(kani, kani::ensures(...))]`.
   - Prove the helper once via `#[kani::proof_for_contract(helper)]`, then annotate callers with `#[kani::stub_verified(helper)]` to replace inner loops with the proven contract and avoid state explosion.

5. **Loop Contracts & Stubbing (`#[kani::stub]`):**
   - Use `#[kani::stub(real_fn, mock_fn)]` to replace clocks, RNGs, or FFI with `kani::any()`.
   - For variable-length loops where `#[kani::unwind(N)]` blows up, use Floyd–Hoare loop contracts with `--solver z3`.

## 2. Mandatory Anti-Vacuity Rule

Over-constrained `kani::assume(...)` can make a proof pass vacuously without ever reaching the assertion.
- **Always** add explicit `kani::cover!(...)` witnesses covering each distinct reachable outcome branch (e.g., accepted, rejected-stale, rejected-retired, boundary values).
- **Never** pass `--no-assertion-reach-checks` on verification runs. A harness is only valid when `0` checks fail **and** all `cover` properties report `SATISFIED`.

## 3. Agentic Concrete-Playback Repro Loop

When Kani reports a failure, do **not** manually decode raw CBMC solver traces:
1. Re-run the single failing harness with concrete playback:
   ```bash
   cargo kani -Z concrete-playback --concrete-playback=inplace --harness <name> --solver kissat --target-dir target/kani
   ```
2. Kani writes a runnable `#[test]` with the exact failing concrete inputs directly into the source file.
3. Debug with `RUST_BACKTRACE=0 cargo nextest run ...` (fast seconds loop), fix the root cause, re-run `cargo kani --harness <name>` until `VERIFICATION:- SUCCESSFUL` with all `cover` properties satisfied, and keep the concrete `#[test]` as a permanent regression test.

## 4. Workspace Setup & Solver Defaults

- **Silence `cfg(kani)` lints in root `Cargo.toml`:**
  ```toml
  [lints.rust]
  unexpected_cfgs = { level = "warn", check-cfg = ['cfg(kani)'] }
  ```
- **Keep `rust-analyzer` clean in IDEs:** Gate proof modules with:
  ```rust
  #[cfg_attr(not(rust_analyzer), cfg(kani))]
  mod kani_proofs { ... }
  ```
- **Solver selection:**
  - `--solver kissat` (or `cadical`): fastest default for bit-vectors, integer arithmetic, enums, and state machines.
  - `--solver z3`: use for quantified invariants or complex arithmetic / loop contracts.
- **Bound loops & target single harnesses during iteration:**
  - Always bound loops explicitly with `#[kani::unwind(N)]` (`max_iterations + 1`) or pass `--default-unwind 10`.
  - Iterate on one harness at a time with `cargo kani -p <crate> --harness <name> --output-format=terse --solver kissat --target-dir target/kani`.
  - Note: on macOS sandboxes that block `~/.kani`, run `cargo kani` unsandboxed by itself without chaining other commands.
