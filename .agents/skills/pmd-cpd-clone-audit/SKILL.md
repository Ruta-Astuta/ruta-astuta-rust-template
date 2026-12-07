---
name: pmd-cpd-clone-audit
description: >-
  Power-user PMD 7 Copy/Paste Detector (CPD) workflow for Rust workspaces (such as fcast,
  traverso-sim, and ruta-astuta-rust-template). Use after multi-module features, connector
  additions, or security reviews to detect exact and structural (renamed-identifier)
  clone-drift bugs across SSRF validation, secret scrubbing, INV-03 timestamp normalization,
  and telemetry accounting.
---

# PMD 7 CPD Power-User Clone-Drift Audit for Rust

Use **PMD 7 (`pmd cpd --language rust`)** in two-pass power-user mode to hunt **clone-drift bugs** — places where security, epistemic fencing, or accounting logic was duplicated across files and later patched in one copy while its clones silently kept the bug.

> **Scope note:** PMD 7's AST rules (`pmd check`) cover Java, JS, Swift, Kotlin, XML, etc., not Rust ASTs. For Rust, always invoke `pmd cpd --language rust` alongside `cargo clippy --workspace --all-targets -- -D warnings`, `cargo deny check`, and `deslop-please`. (For Swift companion apps like `fcast-monitor`, both `pmd check` and `pmd cpd --language swift` apply.)

## 1. Two-Pass Power-User Invocation

Always pass `--no-fail-on-violation` (when generating a triage report) and **`--no-fail-on-error`** (PMD 7's ANTLR Rust lexer occasionally skips files containing certain escaped char literals and otherwise exits with code `5` before emitting the report). Scan production `src/` directories separately from `tests/` first so production clone-drift bugs are not buried under test fixture boilerplate:

```bash
# Pass 1: Exact + literal-agnostic clones (catches copy-pasted validators/normalizers with different constants)
pmd cpd --language rust \
  --minimum-tokens 65 \
  --ignore-literals \
  --no-fail-on-violation \
  --no-fail-on-error \
  --format xml \
  -d crates/fcast-core/src -d crates/fcast-infra/src -d crates/fcast-ingest/src \
  -d crates/fcast-epistemic/src -d crates/fcast-bench/src -d crates/fcast-app/src \
  > /tmp/cpd_pass1.xml

# Pass 2: Deep structural clones (also ignores renamed variables/functions — catches Type-2 semantic clones)
pmd cpd --language rust \
  --minimum-tokens 100 \
  --ignore-literals \
  --ignore-identifiers \
  --no-fail-on-violation \
  --no-fail-on-error \
  --format xml \
  -d crates/fcast-core/src -d crates/fcast-infra/src -d crates/fcast-ingest/src \
  -d crates/fcast-epistemic/src -d crates/fcast-bench/src -d crates/fcast-app/src \
  > /tmp/cpd_pass2.xml
```

Or via `just`:
```bash
just pmd-cpd
```

## 2. Parsing PMD 7 CPD XML Reports (Namespace Quirk)

PMD 7 emits `<pmd-cpd xmlns="https://pmd-code.org/schema/cpd-report">`. In Python `xml.etree.ElementTree`, bare `root.findall("duplication")` returns `0` matches! Always match with `{*}`:

```python
import xml.etree.ElementTree as ET
root = ET.parse("/tmp/cpd_pass1.xml").getroot()
dups = sorted(root.findall("{*}duplication"), key=lambda d: int(d.attrib["tokens"]), reverse=True)
for d in dups[:15]:
    locs = [f"{f.attrib['path']}:{f.attrib['line']}-{f.attrib['endline']}" for f in d.findall("{*}file")]
    print(f"[{d.attrib['tokens']} tok, {d.attrib['lines']} lines]", " <==> ".join(locs))
```

## 3. Triage & Consolidation Priority (Fix High-Risk Clones Immediately)

Diff every top clone pair side-by-side (`diff -u <(sed -n 'L1,L2p' fileA) <(sed -n 'M1,M2p' fileB)`) — **subtle differences between clones are where the hardest bugs hide**:

1. **P0/P1 — Security, SSRF & Secret-Scrubbing Clones (MUST deduplicate to 1 chokepoint):**
   - URL/host/IP validation (`validate_safe_https_target`, `validate_llm_endpoint_url`)
   - Diagnostic URL/error redaction (`sanitize_url_for_diagnostics`, `scrub_secrets`)
   - Auth/capability/session checks
2. **P0/P1 — Epistemic Fence & Timestamp/Blinding Clones (MUST deduplicate to 1 chokepoint):**
   - `INV-03` timestamp parsers (`normalize_rfc3339_opt`, `parse_timestamp_value`, `T23:59:59Z` date-only defaults)
   - `INV-04` market-blinding & HTML/Markdown normalizers
3. **P2 — Accounting, Telemetry & Store Query Clones (Extract shared helper/builder):**
   - `LlmCallTelemetryRow` / `ResearchSessionTelemetryRow` builders, budget reservation checks, SQL latest-revision subqueries.
4. **P3 — Benign Structural Boilerplate (Leave alone if abstraction hurts clarity):**
   - Short trait impl headers (`fmt::Debug` redaction structs) or distinct venue DTO field mappings under 80 tokens.
