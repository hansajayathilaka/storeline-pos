//! F06 cash-up rules (F06-FR-041): the denominations counted, the expected cash of
//! one user's day, and where a difference posts.
//!
//! Money is `i64` cents (rule 4). The expected cash is the cash in the till by the
//! books: cash taken on invoices, less the change given, plus cash taken on receipts
//! on account, less cash refunded on returns.

use thiserror::Error;

/// Note and coin values accepted in a count, in cents (LKR 5000 down to LKR 1).
pub const CASH_DENOMINATIONS: [i64; 11] = [
    500_000, 200_000, 100_000, 50_000, 10_000, 5_000, 2_000, 1_000, 500, 200, 100,
];

/// The largest count entered for one denomination. A till holds far fewer notes;
/// the cap stops a typing slip from creating an absurd total.
pub const MAX_COUNT_PER_DENOMINATION: i64 = 100_000;

/// A count that cannot be a till count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CashUpError {
    #[error("{0} is not a denomination in use")]
    UnknownDenomination(i64),
    #[error("a denomination may be listed only once")]
    DuplicateDenomination,
    #[error("a count cannot be negative")]
    NegativeCount,
    #[error("a count may not exceed {MAX_COUNT_PER_DENOMINATION} notes or coins")]
    CountTooLarge,
    #[error("the counted total is too large")]
    Overflow,
}

/// Total counted cash of `(value, count)` pairs. A denomination may be left out (it
/// counts as zero), but may not be listed twice. Every value must be in
/// [`CASH_DENOMINATIONS`].
///
/// # Errors
/// [`CashUpError`] for an unknown value, a repeated value, a negative or oversized
/// count, or an overflowing total.
pub fn counted_cash(lines: &[(i64, i64)]) -> Result<i64, CashUpError> {
    let mut seen: Vec<i64> = Vec::with_capacity(lines.len());
    let mut total: i64 = 0;
    for &(value, count) in lines {
        if !CASH_DENOMINATIONS.contains(&value) {
            return Err(CashUpError::UnknownDenomination(value));
        }
        if seen.contains(&value) {
            return Err(CashUpError::DuplicateDenomination);
        }
        seen.push(value);
        if count < 0 {
            return Err(CashUpError::NegativeCount);
        }
        if count > MAX_COUNT_PER_DENOMINATION {
            return Err(CashUpError::CountTooLarge);
        }
        let amount = value.checked_mul(count).ok_or(CashUpError::Overflow)?;
        total = total.checked_add(amount).ok_or(CashUpError::Overflow)?;
    }
    Ok(total)
}

/// Expected cash in the till for one user and day (F06-FR-040).
#[must_use]
pub const fn expected_cash(
    cash_sales: i64,
    change_given: i64,
    cash_receipts: i64,
    cash_refunds: i64,
) -> i64 {
    cash_sales - change_given + cash_receipts - cash_refunds
}

/// Counted minus expected: positive is over, negative is short.
#[must_use]
pub const fn difference(counted: i64, expected: i64) -> i64 {
    counted - expected
}

/// The journal that a cash difference posts (F06-FR-041). The till account is
/// debited for an over and credited for a short; Cash over/short is the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DifferencePosting {
    /// Nothing posts: the count agrees with the books.
    None,
    /// Cash found above the books: Dr cash in hand, Cr cash over/short.
    Over(i64),
    /// Cash missing from the books: Dr cash over/short, Cr cash in hand.
    Short(i64),
}

/// The posting for a difference (cents).
#[must_use]
pub const fn difference_posting(difference: i64) -> DifferencePosting {
    if difference > 0 {
        DifferencePosting::Over(difference)
    } else if difference < 0 {
        DifferencePosting::Short(-difference)
    } else {
        DifferencePosting::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f06_fr_041_counted_cash_sums_denominations() {
        // 2 x LKR 1000 + 3 x LKR 50 + 1 x LKR 5 = LKR 2155.
        let total = counted_cash(&[(100_000, 2), (5_000, 3), (500, 1)]).unwrap();
        assert_eq!(total, 215_500);
    }

    #[test]
    fn f06_fr_041_counted_cash_of_nothing_is_zero() {
        assert_eq!(counted_cash(&[]).unwrap(), 0);
    }

    #[test]
    fn f06_fr_041_unknown_denomination_is_refused() {
        assert_eq!(
            counted_cash(&[(12_345, 1)]),
            Err(CashUpError::UnknownDenomination(12_345))
        );
    }

    #[test]
    fn f06_fr_041_repeated_denomination_is_refused() {
        assert_eq!(
            counted_cash(&[(100_000, 1), (100_000, 2)]),
            Err(CashUpError::DuplicateDenomination)
        );
    }

    #[test]
    fn f06_fr_041_negative_and_oversized_counts_are_refused() {
        assert_eq!(counted_cash(&[(100, -1)]), Err(CashUpError::NegativeCount));
        assert_eq!(
            counted_cash(&[(100, MAX_COUNT_PER_DENOMINATION + 1)]),
            Err(CashUpError::CountTooLarge)
        );
    }

    #[test]
    fn f06_fr_041_largest_allowed_count_totals_exactly() {
        // The cap keeps every total far inside i64: all eleven denominations at the cap.
        let all: Vec<(i64, i64)> = CASH_DENOMINATIONS
            .iter()
            .map(|&v| (v, MAX_COUNT_PER_DENOMINATION))
            .collect();
        let expected: i64 = CASH_DENOMINATIONS.iter().sum::<i64>() * MAX_COUNT_PER_DENOMINATION;
        assert_eq!(counted_cash(&all).unwrap(), expected);
    }

    #[test]
    fn f06_fr_040_expected_cash_takes_change_receipts_and_refunds_into_account() {
        // Cash sales 5000.00, change 200.00, cash on account 1500.00, cash refunded 300.00.
        assert_eq!(expected_cash(500_000, 20_000, 150_000, 30_000), 600_000);
    }

    #[test]
    fn f06_fr_041_difference_over_posts_a_debit_to_cash() {
        let expected = expected_cash(100_000, 0, 0, 0);
        let counted = counted_cash(&[(100_000, 1), (5_000, 1)]).unwrap();
        let d = difference(counted, expected);
        assert_eq!(d, 5_000);
        assert_eq!(difference_posting(d), DifferencePosting::Over(5_000));
    }

    #[test]
    fn f06_fr_041_difference_short_posts_a_credit_to_cash() {
        assert_eq!(difference_posting(-2_500), DifferencePosting::Short(2_500));
    }

    #[test]
    fn f06_fr_041_zero_difference_posts_nothing() {
        assert_eq!(difference_posting(0), DifferencePosting::None);
    }
}
