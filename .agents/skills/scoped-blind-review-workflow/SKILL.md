---
name: scoped-blind-review-workflow
description: >-
  Enforces TDD (failing integration tests first), bounded review slices (<= ~800 LOC),
  and dual independent blind-diff audits (code-reviewer + red-team) with PR titles,
  commit messages, and intent framing redacted (arXiv:2603.18740, arXiv:2606.15689).
  Use before merging or committing any non-trivial feature, security boundary, or refactor.
---

# Scoped Blind-Diff Review & Hardening Workflow

Code-review evaluations (`arXiv:2603.18740`, `arXiv:2606.15689`) show two dominant failure modes in automated review:
1. **Framing / bias injection:** Calling a diff an "urgent fix", "security improvement", or "cleanup" suppresses vulnerability detection in 32 of 33 real CVE cases; redacting metadata and framing restores detection.
2. **Diff-size degradation:** Review F1 collapses on oversized diffs; slicing audits to `<= ~800` LOC per pass keeps detection sharp.

## Procedure

1. **Strict TDD First (`GATE-15`):**
   - Write failing integration test(s) specifying every behavioral and security invariant.
   - Run the test target and confirm it fails for the expected missing behavior before implementing.
   - Implement until formatting, `clippy -D warnings`, and tests pass cleanly. Do **not** commit yet.

2. **Prepare Redacted, Scoped Audit Slices (`~300–400` LOC target, `800` LOC hard ceiling):**
   - Strip all PR titles, commit messages, urgency framing, plan prose, and persuasive commentary.
   - Provide **only**:
     - Raw `git diff` (or exact file paths) within the slice.
     - Objective technical invariants (e.g., `#![forbid(unsafe_code)]`, banned crates, temporal fencing, lock ordering, injection resistance, backward-compatible public APIs).

3. **Dispatch Dual Independent Subagents in Parallel:**
   - **`code-reviewer`:** Checks spec fidelity, API compatibility, lifecycle/drop ordering, error handling, and missing test coverage.
   - **`red-team`:** Actively tries to break the code with concrete exploit inputs, `NaN`/overflow/boundary values, race conditions, symlink/injection attacks, and state-machine desyncs.
   - Neither reviewer edits files; both output compact structured findings (`file:line | rule | severity | concrete fix`) ranked **Critical / High / Medium / Low**.

4. **Harden & Lock Regression Tests:**
   - Fix **all** Critical and High findings (and quick-win Medium findings) in one clean pass.
   - Add a concrete regression test for every Critical/High finding (and a Kani symbolic harness if a state-machine or numeric-gate bug was caught).

5. **Fresh Verification Before Commit:**
   - Run fresh `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, targeted + crate `nextest` suites, topology/DAG tests (`GATE-01`), and Kani proofs (if touched).
   - Only after all checks pass with fresh command output, check off the task in the roadmap and commit atomically.
