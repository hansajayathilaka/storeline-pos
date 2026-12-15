//! F12 payables rules: due dates, the open amount of payables items, oldest-first
//! allocation of a payment or credit note, the allocation checks, ageing buckets and the
//! totals of supplier bills and notes.
//!
//! The ledger is `ap_entries` (signed: an owed item is positive, a settling item
//! negative) and `ap_allocations` (one owed item linked to one settling item of the same
//! supplier). An item appears on one side only, so its open amount is
//! `amount − Σ owed-side allocations + Σ settle-side allocations`. Summed over all items
//! the allocations cancel, so the open amounts add up to the balance (F12-BR-001).

use crate::date::DateYmd;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PayablesError {
    #[error("the amount must be positive")]
    NotPositive,
    #[error("the allocations and the advance must equal the amount")]
    SplitMismatch,
    #[error("an allocation cannot exceed the open amount of the item")]
    ExceedsOpen,
    #[error("an allocation joins items of two suppliers")]
    CrossSupplier,
    #[error("the item is not of the right sign for this link")]
    WrongSide,
    #[error("a supplier bill or note needs at least one line")]
    NoLines,
    #[error("amount overflow")]
    Overflow,
}

/// `due_date = invoice date + terms` (F12-BR-002). `terms_days` is the supplier's terms
/// or `payables.default_terms_days`.
///
/// # Errors
/// [`PayablesError::Overflow`] when the date leaves the supported range.
pub fn due_date(business_date: DateYmd, terms_days: i64) -> Result<DateYmd, PayablesError> {
    business_date
        .add_days(terms_days)
        .ok_or(PayablesError::Overflow)
}

/// Open amount of an item: `amount − owed-side + settle-side` allocations.
#[must_use]
pub fn open_amount(amount: i64, owed_side: i64, settle_side: i64) -> i64 {
    amount - owed_side + settle_side
}

/// An open owed item (amount > 0) that a payment or credit note may settle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOwed {
    pub entry_id: i64,
    pub business_date: String,
    pub open: i64,
}

/// One allocation the plan makes: how much of an owed item is settled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedAllocation {
    pub entry_id: i64,
    pub amount: i64,
}

/// The result of applying a payment to the oldest items first (F12-FR-020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationPlan {
    pub allocations: Vec<PlannedAllocation>,
    /// Allocated in total.
    pub allocated: i64,
    /// The rest of the amount, kept as an advance (F12-FR-020, F12-FR-021).
    pub advance: i64,
}

/// Sort owed items oldest first (by business date, then id) and spread `amount` over them.
/// Any part that no item takes is the advance.
///
/// # Errors
/// [`PayablesError::NotPositive`] for a zero or negative amount.
pub fn plan_oldest_first(amount: i64, items: &[OpenOwed]) -> Result<AllocationPlan, PayablesError> {
    if amount <= 0 {
        return Err(PayablesError::NotPositive);
    }
    let mut order: Vec<&OpenOwed> = items.iter().filter(|i| i.open > 0).collect();
    order.sort_by(|a, b| {
        a.business_date
            .cmp(&b.business_date)
            .then(a.entry_id.cmp(&b.entry_id))
    });
    let mut left = amount;
    let mut allocations = Vec::new();
    for item in order {
        if left == 0 {
            break;
        }
        let take = left.min(item.open);
        allocations.push(PlannedAllocation {
            entry_id: item.entry_id,
            amount: take,
        });
        left -= take;
    }
    let allocated = amount - left;
    Ok(AllocationPlan {
        allocations,
        allocated,
        advance: left,
    })
}

/// Checks one manual allocation (F12-BR-003): a positive amount, within the open amount
/// of both items, joining items of one supplier.
///
/// # Errors
/// The first rule the link breaks.
pub fn check_link(
    amount: i64,
    owed_open: i64,
    settle_open: i64,
    same_supplier: bool,
) -> Result<(), PayablesError> {
    if amount <= 0 {
        return Err(PayablesError::NotPositive);
    }
    if !same_supplier {
        return Err(PayablesError::CrossSupplier);
    }
    if owed_open <= 0 || settle_open >= 0 {
        return Err(PayablesError::WrongSide);
    }
    if amount > owed_open || amount > -settle_open {
        return Err(PayablesError::ExceedsOpen);
    }
    Ok(())
}

/// Ageing bucket of an owed item (days past its due date). Settling items are not aged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeBucket {
    NotDue,
    Days1To30,
    Days31To60,
    Days61To90,
    Over90,
}

impl AgeBucket {
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::NotDue => 0,
            Self::Days1To30 => 1,
            Self::Days31To60 => 2,
            Self::Days61To90 => 3,
            Self::Over90 => 4,
        }
    }
}

/// Bucket for an item due on `due` seen on `as_of`.
#[must_use]
pub fn age_bucket(due: DateYmd, as_of: DateYmd) -> AgeBucket {
    let late =
        i64::from(as_of.to_time().to_julian_day()) - i64::from(due.to_time().to_julian_day());
    match late {
        i64::MIN..=0 => AgeBucket::NotDue,
        1..=30 => AgeBucket::Days1To30,
        31..=60 => AgeBucket::Days31To60,
        61..=90 => AgeBucket::Days61To90,
        _ => AgeBucket::Over90,
    }
}

/// Total of supplier-bill or note lines (cents). Every line must be positive.
///
/// # Errors
/// [`PayablesError::NoLines`] for an empty list, [`PayablesError::NotPositive`] for a line
/// that is not positive, [`PayablesError::Overflow`] for an overflowing sum.
pub fn lines_total(amounts: &[i64]) -> Result<i64, PayablesError> {
    if amounts.is_empty() {
        return Err(PayablesError::NoLines);
    }
    let mut total: i64 = 0;
    for a in amounts {
        if *a <= 0 {
            return Err(PayablesError::NotPositive);
        }
        total = total.checked_add(*a).ok_or(PayablesError::Overflow)?;
    }
    Ok(total)
}

/// A credit note's amount applied to an invoice from a percentage (F12 example: 5 % on
/// 20,000 = 1,000). `pct_bp` is basis points (500 = 5 %), rounded half up.
#[must_use]
pub fn percent_of(amount: i64, pct_bp: i64) -> i64 {
    // Half-up rounding on integer cents: (amount × bp + 5000) / 10000.
    (amount * pct_bp + 5_000).div_euclid(10_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> DateYmd {
        DateYmd::parse(s).unwrap()
    }

    #[test]
    fn f12_br_002_due_date_is_invoice_date_plus_terms() {
        assert_eq!(
            due_date(d("2026-12-01"), 30).unwrap().format(),
            "2026-12-31"
        );
        assert_eq!(due_date(d("2026-12-01"), 0).unwrap().format(), "2026-12-01");
    }

    #[test]
    fn f12_fr_020_payment_settles_the_oldest_item_first_and_the_rest_is_advance() {
        let items = vec![
            OpenOwed {
                entry_id: 2,
                business_date: "2026-12-05".into(),
                open: 40_000,
            },
            OpenOwed {
                entry_id: 1,
                business_date: "2026-12-01".into(),
                open: 50_000,
            },
        ];
        let plan = plan_oldest_first(60_000, &items).unwrap();
        assert_eq!(
            plan.allocations,
            vec![
                PlannedAllocation {
                    entry_id: 1,
                    amount: 50_000
                },
                PlannedAllocation {
                    entry_id: 2,
                    amount: 10_000
                },
            ]
        );
        assert_eq!(plan.allocated, 60_000);
        assert_eq!(plan.advance, 0);

        let over = plan_oldest_first(100_000, &items).unwrap();
        assert_eq!(over.allocated, 90_000);
        assert_eq!(over.advance, 10_000);
    }

    #[test]
    fn f12_br_003_a_link_must_be_one_supplier_and_within_both_open_amounts() {
        assert_eq!(check_link(1_000, 20_000, -20_000, true), Ok(()));
        assert_eq!(
            check_link(1_000, 20_000, -20_000, false),
            Err(PayablesError::CrossSupplier)
        );
        assert_eq!(
            check_link(20_001, 20_000, -30_000, true),
            Err(PayablesError::ExceedsOpen)
        );
        assert_eq!(
            check_link(1_000, 20_000, 0, true),
            Err(PayablesError::WrongSide)
        );
    }

    #[test]
    fn f12_ageing_buckets_by_days_past_due() {
        let due = d("2026-12-01");
        assert_eq!(age_bucket(due, d("2026-11-30")), AgeBucket::NotDue);
        assert_eq!(age_bucket(due, d("2026-12-01")), AgeBucket::NotDue);
        assert_eq!(age_bucket(due, d("2026-12-02")), AgeBucket::Days1To30);
        assert_eq!(age_bucket(due, d("2027-01-15")), AgeBucket::Days31To60);
        assert_eq!(age_bucket(due, d("2027-06-01")), AgeBucket::Over90);
    }

    #[test]
    fn f12_percent_is_half_up_on_cents() {
        assert_eq!(percent_of(2_000_000, 500), 100_000);
        assert_eq!(percent_of(20_000, 500), 1_000);
        assert_eq!(percent_of(1, 5_000), 1);
    }

    #[test]
    fn lines_must_exist_and_be_positive() {
        assert_eq!(lines_total(&[100, 200]), Ok(300));
        assert_eq!(lines_total(&[]), Err(PayablesError::NoLines));
        assert_eq!(lines_total(&[100, 0]), Err(PayablesError::NotPositive));
    }
}
