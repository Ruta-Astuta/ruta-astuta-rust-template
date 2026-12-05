---
name: frankensqlite-sql
description: >-
  Production SQL and FrankenSQLite (fsqlite) engineering skill for pure-Rust,
  #![forbid(unsafe_code)] workspaces. Covers WAL/MVCC (BEGIN CONCURRENT vs
  BEGIN IMMEDIATE), fast-path migration checks, reader/writer connection splits
  (PRAGMA query_only = ON), index-friendly range predicates, store encapsulation,
  and zero silent error swallowing.
---

# FrankenSQLite (`fsqlite`) SQL Engineering Skill

Use this skill whenever designing migrations, writing queries, tuning concurrency, or debugging persistence in a FrankenSQLite (`fsqlite::blocking`) workspace.

## 1. Connection & PRAGMA Discipline

- **Primary writer (`OperationalStore::open`)**:
  ```sql
  PRAGMA journal_mode = WAL;
  PRAGMA synchronous = FULL;
  PRAGMA foreign_keys = ON;
  PRAGMA busy_timeout = 5000;
  PRAGMA wal_autocheckpoint = 1000;
  ```
- **Read-only readers (`OperationalStore::open_readonly`)**:
  - Open read-only surfaces (TUI polling, read-only CLI queries, MCP read tools) with `PRAGMA query_only = ON; PRAGMA busy_timeout = 5000;`.
  - Never run DDL or migrations on read-only connections.
- **Fast-path migrations**:
  - Check `_migrations` (via `sqlite_master` + `SELECT version FROM _migrations`) before executing DDL. Skip all migration SQL and SHA-256 hashing when every auto-applied version is already recorded.

## 2. Transactions, Batching & Index Discipline

- **Never run per-row autocommit loops** under `PRAGMA synchronous = FULL`: wrap multi-row inserts/updates in a single transaction, hoist `conn.prepare(...)` outside the loop, and deduplicate repeated FK/handle lookups in a local `HashSet`.
- **Use `run_concurrent_tx`** (`BEGIN CONCURRENT;` with transparent `BEGIN IMMEDIATE;` fallback and guaranteed `ROLLBACK;` on error) for independent batched writes (ingestion, telemetry, shadow batches).
- **Use `run_immediate_tx`** (`BEGIN IMMEDIATE;`) when strict single-writer serialization is required (e.g., hash-chained append-only ledgers).
- **Never use bound `LIKE ?1` on indexed timestamp columns**: SQLite/fsqlite cannot use B-tree indexes on bound `LIKE` prefixes. Use range predicates (`WHERE recorded_utc >= ?1 AND recorded_utc < ?2`, e.g. `"{day}T"` to `"{day}U"`).
- **Encapsulate `conn` inside typed `OperationalStore` methods**: Do not leak `store.connection()` into CLI/app modules (`deslop-please` `field-leak`).

## 3. Schema Verification & Zero Silent Error Swallowing

- **Always verify exact column names against the migration SQL** before writing any query.
- **Never swallow SQL errors with `.unwrap_or(...)`**:
  - Calling `.query_row(...).unwrap_or((0, 0, 0))` silently hides typoed column names (returning `0` forever). Always propagate `StoreError::Db` with `?`, and use `.optional()?` only when `QueryReturnedNoRows` is genuinely expected.
- **Apportion batch-level metrics**: When persisting per-item rows from a batch, apportion token/cost totals across items (remainder on `idx == 0`) so `SUM(...)` equals exact batch totals without `N×` double-counting.

## 4. Required Verification Checklist

1. **Migration idempotency:** Reopen an existing DB and verify migration rows are unchanged and fast-path triggers.
2. **Read-only enforcement:** Verify `open_readonly` rejects writes and reads committed snapshots concurrently with active writers.
3. **Concurrent WAL + integrity test:** Run multi-reader + batched `run_concurrent_tx` writer threads, followed by `PRAGMA wal_checkpoint(PASSIVE)` and `PRAGMA integrity_check == "ok"`.
4. **Zero-row & populated-row assertions:** Test every aggregate query (`SUM`, `AVG`, `COUNT`) on BOTH an empty table (`COALESCE(..., 0)`) and a populated table with non-zero values.
