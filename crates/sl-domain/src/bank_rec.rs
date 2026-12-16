//! F16-FR-032 bank reconciliation rules: the expected statement balance, the difference,
//! the reason that a non-zero difference needs, the statement order and the bank
//! charge or interest kinds. Pure: no I/O, no serde.
//!
//! The statement is the bank's view of the account at the statement date. A line that
//! the accountant ticks is on the statement; an unticked uncleared line is outstanding
//! and is not on it. So the expected statement balance is the book balance less the
//! outstanding deposits plus the outstanding payments, and the difference is the
//! statement balance less that expectation. Money is integer cents (CLAUDE.md rule 4).

use thiserror::Error;

/// Rule failures; the application maps each to a field error.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BankRecError {
    #[error("the difference is not zero: give a reason of 3 to 200 characters to finish anyway")]
    DifferenceNeedsReason,
    #[error("a reason must be 3 to 200 characters")]
    InvalidReason,
    #[error("an amount is too large")]
    Overflow,
    #[error("the statement date must be after the last finished statement ({0})")]
    StatementOrder(String),
    #[error("a bank charge or interest amount must be above zero")]
    InvalidAmount,
    #[error("the adjustment kind must be CHARGE or INTEREST")]
    InvalidKind,
}

/// A bank charge or an interest credit entered from the reconciliation (F16 §5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdjustmentKind {
    /// Bank charges: a payment from the bank, Dr 6500 Bank charges.
    Charge,
    /// Interest credited by the bank: a receipt into the bank, Cr 4900 Other income.
    Interest,
}

impl AdjustmentKind {
    /// Parses `CHARGE` or `INTEREST` (case and surrounding blanks ignored).
    ///
    /// # Errors
    /// [`BankRecError::InvalidKind`] for any other text.
    pub fn parse(s: &str) -> Result<Self, BankRecError> {
        match s.trim().to_uppercase().as_str() {
            "CHARGE" => Ok(Self::Charge),
            "INTEREST" => Ok(Self::Interest),
            _ => Err(BankRecError::InvalidKind),
        }
    }

    /// The account code the adjustment posts its other side to.
    #[must_use]
    pub const fn account_code(self) -> &'static str {
        match self {
            Self::Charge => "6500",
            Self::Interest => "4900",
        }
    }
}

/// Σ of the outstanding (unticked, uncleared) lines is subtracted from or added to the book.
///
/// `book` is the bank account's balance (debit minus credit) at the statement date.
///
/// # Errors
/// [`BankRecError::Overflow`] when the result does not fit in an `i64`.
pub fn expected_balance(
    book: i64,
    outstanding_deposits: i64,
    outstanding_payments: i64,
) -> Result<i64, BankRecError> {
    book.checked_sub(outstanding_deposits)
        .and_then(|v| v.checked_add(outstanding_payments))
        .ok_or(BankRecError::Overflow)
}

/// Statement balance less the expected balance. Zero when the account reconciles.
///
/// # Errors
/// [`BankRecError::Overflow`] when the difference does not fit in an `i64`.
pub fn difference(statement_balance: i64, expected: i64) -> Result<i64, BankRecError> {
    statement_balance
        .checked_sub(expected)
        .ok_or(BankRecError::Overflow)
}

/// F16-BR-007: a reconciliation finishes with a zero difference. A non-zero difference
/// finishes only with a documented reason.
///
/// # Errors
/// [`BankRecError::DifferenceNeedsReason`] when the difference is not zero and no reason
/// is given, or [`BankRecError::InvalidReason`] when the reason is not 3 to 200 characters.
pub fn check_finish(difference: i64, reason: Option<&str>) -> Result<Option<String>, BankRecError> {
    let reason = reason.map(str::trim).filter(|r| !r.is_empty());
    match (difference, reason) {
        (0, None) => Ok(None),
        (0, Some(_)) => Ok(None),
        (_, None) => Err(BankRecError::DifferenceNeedsReason),
        (_, Some(r)) => validate_reason(r).map(Some),
    }
}

/// A reason of 3 to 200 characters (after trimming).
///
/// # Errors
/// [`BankRecError::InvalidReason`] outside that range.
pub fn validate_reason(reason: &str) -> Result<String, BankRecError> {
    let r = reason.trim();
    let n = r.chars().count();
    if (3..=200).contains(&n) {
        Ok(r.to_string())
    } else {
        Err(BankRecError::InvalidReason)
    }
}

/// F16-BR-008: a new statement is dated after the last finished statement of the
/// account, so the statements of one account never overlap.
///
/// # Errors
/// [`BankRecError::StatementOrder`] when `statement_date` is not after `last_finished`.
pub fn check_statement_order(
    statement_date: &str,
    last_finished: Option<&str>,
) -> Result<(), BankRecError> {
    match last_finished {
        Some(last) if statement_date <= last => Err(BankRecError::StatementOrder(last.to_string())),
        _ => Ok(()),
    }
}

/// A bank charge or interest amount: above zero.
///
/// # Errors
/// [`BankRecError::InvalidAmount`] for zero or a negative amount.
pub fn check_adjustment_amount(amount: i64) -> Result<i64, BankRecError> {
    if amount > 0 {
        Ok(amount)
    } else {
        Err(BankRecError::InvalidAmount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f16_br_007_expected_balance_removes_outstanding_deposits_and_adds_payments() {
        // Book 1,000.00; outstanding deposit 200.00; outstanding cheque 50.00.
        assert_eq!(expected_balance(100_000, 20_000, 5_000), Ok(85_000));
        assert_eq!(expected_balance(0, 0, 0), Ok(0));
    }

    #[test]
    fn f16_br_007_difference_is_statement_less_expected() {
        assert_eq!(difference(85_000, 85_000), Ok(0));
        assert_eq!(difference(84_500, 85_000), Ok(-500));
        assert_eq!(difference(i64::MIN, 1), Err(BankRecError::Overflow));
    }

    #[test]
    fn f16_br_007_zero_difference_finishes_without_a_reason() {
        assert_eq!(check_finish(0, None), Ok(None));
        assert_eq!(check_finish(0, Some("  ")), Ok(None));
    }

    #[test]
    fn f16_br_007_non_zero_difference_needs_a_documented_reason() {
        assert_eq!(
            check_finish(-500, None),
            Err(BankRecError::DifferenceNeedsReason)
        );
        assert_eq!(
            check_finish(-500, Some("  ")),
            Err(BankRecError::DifferenceNeedsReason)
        );
        assert_eq!(
            check_finish(-500, Some("ab")),
            Err(BankRecError::InvalidReason)
        );
        assert_eq!(
            check_finish(-500, Some(" Bank error on slip ")),
            Ok(Some("Bank error on slip".to_string()))
        );
    }

    #[test]
    fn f16_br_008_statement_dates_move_forward_per_account() {
        assert_eq!(check_statement_order("2026-05-31", None), Ok(()));
        assert_eq!(
            check_statement_order("2026-06-30", Some("2026-05-31")),
            Ok(())
        );
        assert_eq!(
            check_statement_order("2026-05-31", Some("2026-05-31")),
            Err(BankRecError::StatementOrder("2026-05-31".to_string()))
        );
    }

    #[test]
    fn f16_fr_032_adjustment_kinds_map_to_charge_and_interest_accounts() {
        assert_eq!(
            AdjustmentKind::parse(" charge "),
            Ok(AdjustmentKind::Charge)
        );
        assert_eq!(
            AdjustmentKind::parse("INTEREST"),
            Ok(AdjustmentKind::Interest)
        );
        assert_eq!(AdjustmentKind::parse("FEE"), Err(BankRecError::InvalidKind));
        assert_eq!(AdjustmentKind::Charge.account_code(), "6500");
        assert_eq!(AdjustmentKind::Interest.account_code(), "4900");
        assert_eq!(check_adjustment_amount(0), Err(BankRecError::InvalidAmount));
        assert_eq!(check_adjustment_amount(1_250), Ok(1_250));
    }
}
