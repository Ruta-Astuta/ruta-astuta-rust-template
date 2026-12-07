//! Starter pure-Rust core crate with an example Kani symbolic state-machine proof.

use core::fmt;
use std::error::Error;

/// Domain error returned by pure ledger operations and store boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    /// I/O or backing store failure.
    Storage(String),
    /// Malformed or invariant-violating serialized state.
    InvalidFormat(String),
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(msg) => write!(f, "ledger storage error: {msg}"),
            Self::InvalidFormat(msg) => write!(f, "invalid ledger format: {msg}"),
        }
    }
}

impl Error for LedgerError {}

/// Port trait decoupling pure ledger domain logic (`L0`) from persistence adapters (`L1`).
pub trait LedgerStore {
    /// Loads the current ledger snapshot from the backing store.
    fn load(&self) -> Result<BudgetLedger, LedgerError>;

    /// Persists the updated ledger snapshot to the backing store.
    fn save(&mut self, ledger: BudgetLedger) -> Result<(), LedgerError>;
}

/// Loads a ledger, attempts to reserve `cost_cents`, and persists only if accepted.
pub fn reserve_and_persist<S: LedgerStore>(
    store: &mut S,
    cost_cents: u64,
) -> Result<bool, LedgerError> {
    let mut ledger = store.load()?;
    if ledger.try_reserve(cost_cents) {
        store.save(ledger)?;
        return Ok(true);
    }
    Ok(false)
}

/// Bounded budget ledger demonstrating zero-panic, overflow-safe state transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetLedger {
    cap_cents: u64,
    spent_cents: u64,
}

impl BudgetLedger {
    #[must_use]
    pub const fn new(cap_cents: u64) -> Self {
        Self {
            cap_cents,
            spent_cents: 0,
        }
    }

    #[must_use]
    pub const fn cap_cents(&self) -> u64 {
        self.cap_cents
    }

    #[must_use]
    pub const fn spent_cents(&self) -> u64 {
        self.spent_cents
    }

    /// Reserves `cost_cents` if doing so stays within `cap_cents` without overflow.
    pub fn try_reserve(&mut self, cost_cents: u64) -> bool {
        if let Some(next) = self.spent_cents.checked_add(cost_cents)
            && next <= self.cap_cents
        {
            self.spent_cents = next;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockStore {
        ledger: BudgetLedger,
        saves: u32,
    }

    impl LedgerStore for MockStore {
        fn load(&self) -> Result<BudgetLedger, LedgerError> {
            Ok(self.ledger)
        }

        fn save(&mut self, ledger: BudgetLedger) -> Result<(), LedgerError> {
            self.ledger = ledger;
            self.saves += 1;
            Ok(())
        }
    }

    #[test]
    fn budget_ledger_enforces_cap_and_overflow_safety() {
        let mut ledger = BudgetLedger::new(100);
        assert!(ledger.try_reserve(60));
        assert!(!ledger.try_reserve(50));
        assert!(!ledger.try_reserve(u64::MAX));
        assert_eq!(ledger.spent_cents(), 60);
    }

    #[test]
    fn reserve_and_persist_saves_only_when_accepted() {
        let mut store = MockStore {
            ledger: BudgetLedger::new(100),
            saves: 0,
        };
        assert_eq!(reserve_and_persist(&mut store, 40), Ok(true));
        assert_eq!(store.saves, 1);
        assert_eq!(store.ledger.spent_cents(), 40);

        assert_eq!(reserve_and_persist(&mut store, 70), Ok(false));
        assert_eq!(store.saves, 1);
        assert_eq!(store.ledger.spent_cents(), 40);
    }
}

#[cfg_attr(not(rust_analyzer), cfg(kani))]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(6)]
    fn verify_budget_ledger_never_overspends() {
        let cap: u64 = kani::any();
        let mut ledger = BudgetLedger::new(cap);
        let mut accepted_any = false;
        let mut rejected_any = false;

        for _ in 0..5 {
            let cost: u64 = kani::any();
            let before = ledger.spent_cents();
            if ledger.try_reserve(cost) {
                accepted_any = true;
                assert!(ledger.spent_cents() >= before);
            } else {
                rejected_any = true;
                assert_eq!(ledger.spent_cents(), before);
            }
            assert!(ledger.spent_cents() <= ledger.cap_cents());
        }

        kani::cover!(accepted_any && ledger.spent_cents() > 0, "accepted_spend");
        kani::cover!(rejected_any, "rejected_overspend");
    }
}
