//! F10 receivables rules: open amounts of receivables items, their status, due dates,
//! ageing buckets, receipt splits and oldest-first auto-allocation.
//!
//! The ledger is `ar_entries` (signed: a debit item is positive, a credit item
//! negative) and `ar_allocations` (one debit item linked to one credit item). Each
//! entry appears on one side only, so an entry's open amount is
//! `amount − Σ debit-side allocations + Σ credit-side allocations`. Summed over all
//! entries the allocations cancel, so the open amounts add up to the balance
//! (F10-BR-001).

use crate::date::DateYmd;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReceivablesError {
    #[error("the allocations and the advance must equal the tender total")]
    SplitMismatch,
    #[error("an allocation cannot be negative")]
    NegativeAllocation,
    #[error("amount overflow")]
    Overflow,
}

/// Status of a receivables item, derived from its open amount (F10-FR-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenStatus {
    /// Nothing allocated yet.
    Open,
    /// Partly allocated, still open.
    PartlyPaid,
    /// Open amount is zero.
    Settled,
}

/// The open amount of an entry: `amount − debit-side + credit-side` allocations.
#[must_use]
pub fn open_amount(amount: i64, debit_side: i64, credit_side: i64) -> i64 {
    amount - debit_side + credit_side
}

/// Status of an item from its original amount and its open amount.
#[must_use]
pub fn status_of(amount: i64, open: i64) -> OpenStatus {
    if open == 0 {
        OpenStatus::Settled
    } else if open == amount {
        OpenStatus::Open
    } else {
        OpenStatus::PartlyPaid
    }
}

/// Due date of a debit item: its document date plus the customer's credit days
/// (F10-BR-002). `None` only when the date cannot be represented.
#[must_use]
pub fn due_date(document_date: DateYmd, credit_days: i64) -> Option<DateYmd> {
    document_date.add_days(credit_days)
}

/// Number of days an item is overdue at `as_of` (≤ 0 when not yet due).
#[must_use]
pub fn days_overdue(due: DateYmd, as_of: DateYmd) -> i64 {
    let d = as_of.to_time() - due.to_time();
    d.whole_days()
}

/// Ageing bucket of an item overdue by `days` (F10-FR-041). Bucket 0 is "not yet
/// due"; bucket `i` (1 ≤ i ≤ n) covers `(buckets[i−2], buckets[i−1]]` days overdue, with
/// `buckets[−1]` = 0; bucket `n + 1` is "beyond the last bucket". `buckets` must be
/// ascending (`ageing.buckets`).
#[must_use]
pub fn ageing_bucket(days: i64, buckets: &[i64]) -> usize {
    if days <= 0 {
        return 0;
    }
    for (i, limit) in buckets.iter().enumerate() {
        if days <= *limit {
            return i + 1;
        }
    }
    buckets.len() + 1
}

/// Split a receipt's tender total (F10-FR-022): the cash applied to invoices and the
/// advance must add up to the total exactly. Returns the advance.
pub fn advance_for(tender_total: i64, applied: &[i64]) -> Result<i64, ReceivablesError> {
    if applied.iter().any(|a| *a < 0) {
        return Err(ReceivablesError::NegativeAllocation);
    }
    let applied_sum = applied
        .iter()
        .try_fold(0i64, |acc, a| acc.checked_add(*a))
        .ok_or(ReceivablesError::Overflow)?;
    if applied_sum > tender_total {
        return Err(ReceivablesError::SplitMismatch);
    }
    Ok(tender_total - applied_sum)
}

/// Auto-allocate `amount` over open items given oldest first as `(id, open)` pairs
/// (F10-FR-021). Returns `(id, applied)` for each item that takes something, and the
/// unapplied remainder.
#[must_use]
pub fn auto_allocate(open_items: &[(i64, i64)], amount: i64) -> (Vec<(i64, i64)>, i64) {
    let mut left = amount.max(0);
    let mut out = Vec::new();
    for (id, open) in open_items {
        if left == 0 {
            break;
        }
        let take = (*open).min(left).max(0);
        if take > 0 {
            out.push((*id, take));
            left -= take;
        }
    }
    (out, left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> DateYmd {
        DateYmd::parse(s).unwrap()
    }

    /// F10-AC-001: a receipt of 10,000 auto-allocated to 6,000 and 7,000 settles the
    /// first item and leaves 3,000 open on the second.
    #[test]
    fn f10_ac_001_auto_allocate_oldest_first_leaves_3000_open() {
        let (applied, left) = auto_allocate(&[(1, 6_000), (2, 7_000)], 10_000);
        assert_eq!(applied, vec![(1, 6_000), (2, 4_000)]);
        assert_eq!(left, 0);
        assert_eq!(open_amount(7_000, 4_000, 0), 3_000);
        assert_eq!(status_of(6_000, 0), OpenStatus::Settled);
        assert_eq!(status_of(7_000, 3_000), OpenStatus::PartlyPaid);
    }

    /// F10-AC-002: a receipt of 10,000 with only 4,000 open leaves a 6,000 advance.
    #[test]
    fn f10_ac_002_remainder_becomes_advance() {
        let (applied, left) = auto_allocate(&[(1, 4_000)], 10_000);
        assert_eq!(applied, vec![(1, 4_000)]);
        assert_eq!(left, 6_000);
        assert_eq!(advance_for(10_000, &[4_000]).unwrap(), 6_000);
        // The credit item's open amount is minus the advance: −10,000 + 4,000.
        assert_eq!(open_amount(-10_000, 0, 4_000), -6_000);
    }

    /// F10-FR-022: allocations and advance equal the tender exactly.
    #[test]
    fn f10_fr_022_split_must_equal_tender() {
        assert_eq!(advance_for(10_000, &[6_000, 3_000]).unwrap(), 1_000);
        assert_eq!(
            advance_for(10_000, &[6_000, 5_000]),
            Err(ReceivablesError::SplitMismatch)
        );
        assert_eq!(
            advance_for(10_000, &[-1]),
            Err(ReceivablesError::NegativeAllocation)
        );
    }

    #[test]
    fn f10_br_002_due_date_is_document_date_plus_credit_days() {
        assert_eq!(
            due_date(d("2026-12-01"), 30).unwrap().format(),
            "2026-12-31"
        );
        assert_eq!(due_date(d("2026-12-01"), 0).unwrap().format(), "2026-12-01");
    }

    #[test]
    fn f10_fr_041_ageing_buckets_follow_the_setting() {
        let b = [30, 60, 90, 120];
        assert_eq!(ageing_bucket(-5, &b), 0);
        assert_eq!(ageing_bucket(0, &b), 0);
        assert_eq!(ageing_bucket(1, &b), 1);
        assert_eq!(ageing_bucket(30, &b), 1);
        assert_eq!(ageing_bucket(31, &b), 2);
        assert_eq!(ageing_bucket(120, &b), 4);
        assert_eq!(ageing_bucket(121, &b), 5);
    }

    #[test]
    fn f10_fr_041_days_overdue_counts_calendar_days() {
        let due = d("2026-12-01");
        assert_eq!(days_overdue(due, d("2026-12-31")), 30);
        assert_eq!(days_overdue(due, d("2026-11-30")), -1);
    }
}
