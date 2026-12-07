---
name: rust-prune-tests
description: Audit Rust test pyramids for quality warnings, near-duplicate tests, higher-layer overlap, and fragmented test binaries, verifying proposed removals with fault injection before deleting.
---

# Rust Test Pyramid Audit & Fault-Verified Pruning (`cargo xtask prune-tests`)

Adapted from [`Urbelis/prune-tests`](https://github.com/Urbelis/prune-tests) for zero-Tokio Rust workspaces.

## Phase 1: Read-Only Workspace Audit
Run the zero-dependency scanner first without mutating files:
```bash
just prune-tests --view all
# Or machine-readable JSON:
cargo xtask prune-tests --view all --json
```
Optionally pair with [`Ataraxy-Labs/sem`](https://github.com/Ataraxy-Labs/sem) (`sem impact --diff HEAD --tests`) during local iteration to identify tests touched by an active diff (keep `just verify` / `cargo xtask validate` authoritative since Tree-sitter misses dynamic trait dispatch and `proptest!` macros).

## Phase 2: Triage Test Quality Warnings (`--view warnings`)
Review flagged warnings and fix root causes rather than blindly suppressing them:
- **`High · assertion-free-test`**: Test lacks observable assertions (`assert*`, `prop_assert*`, `kani::*`, `verify_*`, `check_*`, `#[should_panic]`). Add real invariant assertions or verify whether it is strictly a compile/link smoke check.
- **`High · ignored-without-reason`**: Replace bare `#[ignore]` with `#[ignore = "reason & tracking issue"]`.
- **`High · tautological-assert`**: Replace `assert!(true)` / `assert_eq!(x, x)` with behavioral checks against expected values.
- **`Medium · fixed-sleep-in-test` / `wall-clock-in-test`**: Replace `thread::sleep` / `SystemTime::now()` with deterministic clocks or condition polling (`rust-deterministic-testing`).
- **`Low · oversized-test-fn`**: Extract setup helpers or split tests spanning `> 120` lines.

For intentional exceptions, document a suppression comment immediately above the line:
```rust
// prune-tests-ignore-next-line wall-clock-in-test -- Unique temp directory naming only.
```

## Phase 3: Evaluate Consolidation & Layer Moves (`--view candidates`)
- **`near-duplicate-body` (>= 72% normalized token Jaccard)**: Consolidate parameterized variants into a clean table-driven loop (`for (case, expected) in [...]`) or `proptest!` property rather than maintaining copy-pasted test bodies.
- **`layer-overlap` (>= 60% domain-symbol overlap)**: Move pure domain checks down from `crates/*/tests/*.rs` (`L1–L5` integration/E2E) into `L0` unit tests or `#[kani::proof]` harnesses (`just kani-vacuity`), reserving integration/E2E tests strictly for multi-component wiring, SQL/vault persistence, wire protocols, or CLI contracts.
- **`fragmented-test-binary` (<= 2 tests in `crates/*/tests/*.rs`)**: Consolidate sparse single-purpose integration test binaries into cohesive crate test suites so Cargo links fewer redundant test binaries.

## Phase 4: Mandatory Fault-Injection Survivor Verification
**Never delete a test solely on static similarity.** Before removing any candidate test:
1. Run the target crate's suite and save the passing baseline log (`before.log`).
2. Temporarily inject the exact bug in production code that the deleted test was meant to catch.
3. Re-run the suite into `after.log` and confirm the surviving test catches it:
   ```bash
   cargo xtask prune-tests verify-fault --before before.log --after after.log --survivor <surviving_test_fn>
   ```
4. Immediately revert the injected production fault and delete only the redundant test if `verify-fault` exited `0`; if the survivor did **not** fail on the injected fault, strengthen the survivor or keep both tests.

## Phase 5: Structured Summary & Decision Line
Always report:
- Exact files audited/edited, quality warnings resolved, and each consolidated/removed test alongside its verified survivor.
- Compact **before vs. after Rust test-pyramid** counts (`unit_src`, `property_proptest`, `integration`, `e2e_wire`, `formal_kani`, `int_binaries`).
- End with an explicit **`Decision:`** line (`Approve removing/consolidating [specific check].` for read-only proposals, or `Review the diff in [file] for [specific change].`).
