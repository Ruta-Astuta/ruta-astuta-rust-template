//! Infrastructure adapters (`L1`) implementing `app-core` (`L0`) persistence ports.

use std::fs;
use std::path::PathBuf;

use app_core::{BudgetLedger, LedgerError, LedgerStore};

/// In-memory ledger adapter for fast deterministic unit tests and stateless runs.
#[derive(Debug, Clone)]
pub struct InMemoryLedgerStore {
    ledger: BudgetLedger,
}

impl InMemoryLedgerStore {
    /// Wraps an initial [`BudgetLedger`] in memory.
    #[must_use]
    pub const fn new(ledger: BudgetLedger) -> Self {
        Self { ledger }
    }

    /// Returns the current ledger snapshot.
    #[must_use]
    pub const fn snapshot(&self) -> BudgetLedger {
        self.ledger
    }
}

impl LedgerStore for InMemoryLedgerStore {
    fn load(&self) -> Result<BudgetLedger, LedgerError> {
        Ok(self.ledger)
    }

    fn save(&mut self, ledger: BudgetLedger) -> Result<(), LedgerError> {
        self.ledger = ledger;
        Ok(())
    }
}

/// Atomic file-backed ledger adapter using sibling `.tmp` write-then-rename.
#[derive(Debug, Clone)]
pub struct FileLedgerStore {
    path: PathBuf,
}

impl FileLedgerStore {
    /// Targets `path` for serialized `<cap_cents>:<spent_cents>` persistence.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn parse_snapshot(raw: &str) -> Result<BudgetLedger, LedgerError> {
        let trimmed = raw.trim();
        let (cap_str, spent_str) = trimmed.split_once(':').ok_or_else(|| {
            LedgerError::InvalidFormat("expected `<cap_cents>:<spent_cents>`".to_owned())
        })?;
        let cap_cents: u64 = cap_str
            .parse()
            .map_err(|e| LedgerError::InvalidFormat(format!("invalid cap_cents: {e}")))?;
        let spent_cents: u64 = spent_str
            .parse()
            .map_err(|e| LedgerError::InvalidFormat(format!("invalid spent_cents: {e}")))?;
        let mut ledger = BudgetLedger::new(cap_cents);
        if !ledger.try_reserve(spent_cents) {
            return Err(LedgerError::InvalidFormat(format!(
                "spent_cents ({spent_cents}) exceeds cap_cents ({cap_cents})"
            )));
        }
        Ok(ledger)
    }
}

impl LedgerStore for FileLedgerStore {
    fn load(&self) -> Result<BudgetLedger, LedgerError> {
        let raw = fs::read_to_string(&self.path)
            .map_err(|e| LedgerError::Storage(format!("read {}: {e}", self.path.display())))?;
        Self::parse_snapshot(&raw)
    }

    fn save(&mut self, ledger: BudgetLedger) -> Result<(), LedgerError> {
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| {
                LedgerError::Storage("ledger path has no parent directory".to_owned())
            })?;
        fs::create_dir_all(parent).map_err(|e| {
            LedgerError::Storage(format!("create_dir_all {}: {e}", parent.display()))
        })?;
        let file_name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| LedgerError::Storage("ledger path has invalid filename".to_owned()))?;
        let tmp_path = parent.join(format!("{file_name}.tmp"));
        let payload = format!("{}:{}\n", ledger.cap_cents(), ledger.spent_cents());
        fs::write(&tmp_path, payload)
            .map_err(|e| LedgerError::Storage(format!("write {}: {e}", tmp_path.display())))?;
        fs::rename(&tmp_path, &self.path).map_err(|e| {
            LedgerError::Storage(format!(
                "rename {} -> {}: {e}",
                tmp_path.display(),
                self.path.display()
            ))
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_file(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!(
            "ruta-astuta-template-{tag}-{}-{nanos}.ledger",
            std::process::id()
        ))
    }

    #[test]
    fn in_memory_store_round_trips_and_enforces_cap() {
        let mut store = InMemoryLedgerStore::new(BudgetLedger::new(100));
        assert_eq!(app_core::reserve_and_persist(&mut store, 35), Ok(true));
        assert_eq!(store.snapshot().spent_cents(), 35);
        assert_eq!(app_core::reserve_and_persist(&mut store, 80), Ok(false));
        assert_eq!(store.snapshot().spent_cents(), 35);
    }

    #[test]
    fn file_store_atomic_round_trip_and_fail_closed_parse() {
        let path = unique_temp_file("roundtrip");
        let mut store = FileLedgerStore::new(&path);
        assert_eq!(store.save(BudgetLedger::new(150)), Ok(()));
        assert_eq!(app_core::reserve_and_persist(&mut store, 45), Ok(true));
        let loaded = store.load();
        assert_eq!(loaded.map(|l| l.spent_cents()), Ok(45));

        assert!(fs::write(&path, "100:250\n").is_ok());
        assert!(matches!(store.load(), Err(LedgerError::InvalidFormat(_))));

        assert!(fs::write(&path, "malformed\n").is_ok());
        assert!(matches!(store.load(), Err(LedgerError::InvalidFormat(_))));

        let _ = fs::remove_file(&path);
    }
}
