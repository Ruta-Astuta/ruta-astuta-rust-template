# Security, Epistemic & Clone-Drift Chokepoint Discipline (`/learn`)

Hard-earned lessons from adversarial `/boost` red-teaming and PMD 7 CPD clone-drift audits across Ruta Astuta (`fcast`, `traverso-sim`, `fcast-monitor`, `ruta-astuta-rust-template`). Enforce these invariants on every edit and code review:

## 1. Zero Clone-Drift on Security & Epistemic Chokepoints (`just pmd-cpd`)
- **Single Source of Truth:** Never copy-paste URL/SSRF validation, secret scrubbing, `INV-03` timestamp normalization, `INV-04` market-blinding, or telemetry-row construction across sibling connectors or modules. Consolidate shared validation/normalization into one chokepoint module and delegate to it.
- **Why:** Copy-pasted helpers inevitably drift (e.g., one connector returns `safe_diag()` while its clone leaks raw `url.to_owned()`, or three copies of `normalize_rfc3339_opt` repeat the same 24h `YYYY-MM-DD` look-ahead bug).
- **Audit Gate:** Run two-pass PMD 7 CPD (`pmd cpd --language rust --ignore-literals` and `--ignore-literals --ignore-identifiers --no-fail-on-error`) after multi-connector work to catch divergent clones.

## 2. Wall-Clock Billing vs. Epistemic `--as-of` Separation
- **Never bill against `--as-of`:** Point-in-time `as_of_utc` (`--as-of`) is strictly an epistemic `INV-03` evidence fence. All metered LLM spend, search credit checks (`AskNews`, `Tavily`), and `recorded_utc` ledger entries MUST use wall-clock UTC (`now_rfc3339_sec()`) and canonicalize timestamps to UTC `...Z` on insert.
- **Zero-cap is fail-closed:** Never guard a budget check with `if daily_budget > 0` — a configured budget of `0` or `0.0` means **zero paid calls allowed**, not unlimited spend. Reject non-finite (`NaN`/`±Inf`) thresholds, coverages, and scores fail-closed.

## 3. Fail-Closed `INV-03` Temporal Fencing & `INV-04` Blinding
- **Date-only timestamps default to end-of-day `T23:59:59Z`:** Any date-only string (`YYYY-MM-DD`) or daily bucket (`YYYYMMDD00`) representing publication, availability, freeze, or resolution time MUST map to `T23:59:59Z` (never `T00:00:00Z`, which leaks up to 24h of future data). Live web-synthesis providers without verifiable pre-cutoff publication timestamps must stamp wall-clock retrieval time (`now_rfc3339_sec()`), never `as_of_utc`.
- **Untrusted string, HTML & URL parsing:**
  - Never byte-slice untrusted strings (`&s[a..b]`) without verifying `s.is_ascii()` or `s.is_char_boundary(...)`.
  - Never strip HTML tags greedily on bare `<` (comparison prose like `"CPI < 2.5%"` truncates the rest of the document and bypasses `INV-04`!). Match only bounded well-formed tags (`</?[A-Za-z][^<>]{0,128}>`).
  - Normalize Unicode whitespace (`\u{00A0}`, `\u{2000}..=\u{200A}`, `\u{3000}`), collapse multi-space runs, and check cross-newline spans in `MarketBlindingScrubber`.
  - Split URL authority on `['/', '?', '#']`, strip userinfo/`:port`, match domains on exact-host or leading-dot boundaries (`host == d || host.ends_with(".d")`), and allowlist exact API hosts when overriding `--url` on authenticated connectors.

## 4. Secrets, Atomic I/O & Bounded Lifecycles
- **Secrets in memory & on disk:** Hold in-memory API keys in `zeroize::Zeroizing<String>`; create `.env` files atomically with Unix `mode(0o600)` (`OpenOptionsExt`); delete plaintext intermediate backups immediately if `rage` encryption fails (and do not advance `last_backup_epoch` on failure).
- **Atomic content-addressed writes:** Write vault/cache blobs to a unique sibling temp file and `fs::rename` into place so crashes or concurrent writers never leave a permanently poisoned partial file.
- **Bounded maps evict terminal entries:** Never count `Closed` sessions or `Completed | Failed | Cancelled` jobs toward hard `MAX_SESSIONS` / `MAX_JOBS` caps without evicting oldest terminal entries first.
