//! Starter pure-Rust core crate with an example Kani symbolic state-machine proof.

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

    #[test]
    fn budget_ledger_enforces_cap_and_overflow_safety() {
        let mut ledger = BudgetLedger::new(100);
        assert!(ledger.try_reserve(60));
        assert!(!ledger.try_reserve(50));
        assert!(!ledger.try_reserve(u64::MAX));
        assert_eq!(ledger.spent_cents(), 60);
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
