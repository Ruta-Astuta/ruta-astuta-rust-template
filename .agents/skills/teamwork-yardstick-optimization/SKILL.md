---
name: teamwork-yardstick-optimization
description: >-
  DuoDiscover / Teamwork autonomous codebase optimization methodology for Rust
  and Swift workspaces. Enforces fast release-mode yardstick microbenchmarks,
  parallel specialized scouting, disjoint-file implementation lanes, and strict
  keep-or-revert verification against exact before/after numbers.
---

# Teamwork Yardstick Optimization Skill

Use this workflow whenever optimizing latency, throughput, memory allocations, binary size, or architectural hygiene across a multi-crate repository.

## 1. Measure First with a Fast Release Yardstick

- Never optimize blind or rely on `--debug` timings (debug builds distort allocation vs. compute ratios).
- Build a standalone `--release` microbenchmark (`examples/yardstick.rs` with `#![allow(clippy::expect_used)]`) covering the real hot paths (algorithms, DB reopen/query, serialization) with warmup + `std::hint::black_box`.
- Record exact `us/iter` baselines, `deslop-please` counts, and unused dependency counts **before** editing code.

## 2. Parallel Specialized Scouting → Disjoint Implementation Lanes

- Dispatch read-only scouts in parallel across orthogonal domains:
  1. **Hot-Path Performance Scout:** `O(N²)` loops, inner-loop heap allocations (`BTreeMap`/`String`/`Vec`), redundant sorts.
  2. **Store & SQL Scout:** unindexed `LIKE` predicates, unhoisted `prepare(...)`, missing composite indexes, `store.connection()` `field-leak` sites.
  3. **Dependency & Bloat Scout:** strictly unused direct dependencies in `Cargo.toml` vs. heavy actively-used crates.
- Assign each implementation agent **strictly disjoint file ownership** so parallel edits never collide.

## 3. Proven Zero-Behavior-Change Rust Optimization Patterns

- **Dense `0..N` `Vec` indexing over `BTreeMap<String, _>`:** Pre-map string keys in lexicographical order once before iterative solvers, reuse `Vec<f64>` with `.fill(0.0)`, and materialize `BTreeMap<String, f64>` once after convergence (2.5×+ speedup, bit-identical).
- **`BinaryHeap` over `O(N²)` greedy rescans:** Replace per-step linear scans with a priority queue + tie-band draining (100×+ speedup on multi-tier allocators).
- **Two-pointer / single-pass `O(N log N)` sweeps over `O(N²)` pairwise loops:** Sort once and maintain monotone pointers (exact ROC-AUC concordance & Youden-J).
- **Buffer reuse & `O(N)` selection in Monte Carlo / bootstrap:** Use `fill_integers` into a pre-allocated buffer and `select_nth_unstable_by` instead of `sort_by` when only percentile indices are needed.
- **Unroll the common path in fixed-point / bit-twiddling loops:** Handle the 99.9% 2-limb case directly before entering a carry-propagation loop.

## 4. Keep-or-Revert Verification Gate

- Re-run the exact `--release` yardstick after edits.
- **If any benchmark regresses, diagnose and fix or revert immediately** before committing.
- Gate every optimization commit with `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`, full unit + E2E tests, and `deslop-please`.
