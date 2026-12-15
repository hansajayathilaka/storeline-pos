//! F11 cheque rules: the life cycle of received and issued cheques, when a cheque may
//! be deposited, the return plan (F11-FR-006) and the PDC register filters (F11-FR-003).
//!
//! Status changes happen in `sl-app`; this module answers "is this change allowed" and
//! "what does it cost", with no I/O. Money is cents (rule 4).

use crate::date::DateYmd;
use crate::money::Money;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ChequeError {
    #[error("the cheque is {0}, which does not allow this step")]
    WrongStatus(&'static str),
    #[error("the cheque is dated after the deposit date and needs an approval")]
    EarlyDeposit,
    #[error("a return charge cannot be negative")]
    NegativeCharges,
    #[error("the return reason is not known")]
    UnknownReturnReason,
}

/// Status of a cheque (`cheques.status`, F11 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChequeStatus {
    /// A received cheque dated on or before the day it was taken.
    Received,
    /// A post-dated cheque (dated after the day it was taken).
    Pdc,
    Deposited,
    Cleared,
    Returned,
    Closed,
    Cancelled,
    /// An issued cheque (supplier payment), not yet cleared.
    Issued,
}

impl ChequeStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Received => "RECEIVED",
            Self::Pdc => "PDC",
            Self::Deposited => "DEPOSITED",
            Self::Cleared => "CLEARED",
            Self::Returned => "RETURNED",
            Self::Closed => "CLOSED",
            Self::Cancelled => "CANCELLED",
            Self::Issued => "ISSUED",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "RECEIVED" => Self::Received,
            "PDC" => Self::Pdc,
            "DEPOSITED" => Self::Deposited,
            "CLEARED" => Self::Cleared,
            "RETURNED" => Self::Returned,
            "CLOSED" => Self::Closed,
            "CANCELLED" => Self::Cancelled,
            "ISSUED" => Self::Issued,
            _ => return None,
        })
    }

    /// A received cheque that is still held (RECEIVED or PDC), i.e. not yet deposited.
    #[must_use]
    pub const fn is_held(self) -> bool {
        matches!(self, Self::Received | Self::Pdc)
    }
}

/// Why a returned cheque bounced (F11-FR-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnReason {
    InsufficientFunds,
    Signature,
    Stale,
    Stopped,
    Other,
}

impl ReturnReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InsufficientFunds => "INSUFFICIENT_FUNDS",
            Self::Signature => "SIGNATURE",
            Self::Stale => "STALE",
            Self::Stopped => "STOPPED",
            Self::Other => "OTHER",
        }
    }

    /// # Errors
    /// [`ChequeError::UnknownReturnReason`] for a text that is not one of the five reasons.
    pub fn parse(s: &str) -> Result<Self, ChequeError> {
        Ok(match s {
            "INSUFFICIENT_FUNDS" => Self::InsufficientFunds,
            "SIGNATURE" => Self::Signature,
            "STALE" => Self::Stale,
            "STOPPED" => Self::Stopped,
            "OTHER" => Self::Other,
            _ => return Err(ChequeError::UnknownReturnReason),
        })
    }
}

/// The steps a cheque goes through. [`next_status`] says which status each step leads to
/// from which status (F11 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChequeStep {
    /// Deposit into a bank account (F11-FR-004).
    Deposit,
    /// The bank confirmed the cheque, or an issued cheque was ticked (F11-FR-005).
    Clear,
    /// The bank returned the cheque (F11-FR-006).
    Return,
    /// A returned cheque is presented again (F11-FR-007).
    Redeposit,
    /// A returned cheque is settled another way (F11-FR-007).
    Close,
    /// A received cheque is cancelled with its receipt, or an issued one is cancelled.
    Cancel,
}

/// The status a step leads to, or the reason it is refused.
///
/// # Errors
/// [`ChequeError::WrongStatus`] when the step does not apply to `from`.
pub fn next_status(from: ChequeStatus, step: ChequeStep) -> Result<ChequeStatus, ChequeError> {
    use ChequeStatus as S;
    use ChequeStep as T;
    Ok(match (from, step) {
        (S::Received | S::Pdc, T::Deposit) => S::Deposited,
        (S::Deposited, T::Clear) | (S::Issued, T::Clear) => S::Cleared,
        (S::Deposited, T::Return) => S::Returned,
        (S::Returned, T::Redeposit) => S::Deposited,
        (S::Returned, T::Close) => S::Closed,
        (S::Received | S::Pdc, T::Cancel) | (S::Issued, T::Cancel) => S::Cancelled,
        _ => return Err(ChequeError::WrongStatus(from.as_str())),
    })
}

/// Whether a held cheque may be deposited on `deposit_date` (F11-BR-001). Returns
/// `Ok(false)` for a cheque that is due, and `Ok(true)` for one dated after the deposit
/// date, which needs an approval (F11-FR-004). Only held cheques qualify.
///
/// # Errors
/// [`ChequeError::WrongStatus`] for a cheque that is not held.
pub fn deposit_is_early(
    status: ChequeStatus,
    cheque_date: DateYmd,
    deposit_date: DateYmd,
) -> Result<bool, ChequeError> {
    if !status.is_held() {
        return Err(ChequeError::WrongStatus(status.as_str()));
    }
    Ok(cheque_date.is_after(deposit_date))
}

/// Days from `today` to the cheque date: positive for a PDC not yet due, zero or
/// negative when due or overdue (F11-FR-003).
#[must_use]
pub fn days_until_due(cheque_date: DateYmd, today: DateYmd) -> i64 {
    let c = cheque_date.to_time().to_julian_day();
    let t = today.to_time().to_julian_day();
    i64::from(c) - i64::from(t)
}

/// The PDC register filters (F11-FR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdcFilter {
    All,
    DueToday,
    Overdue,
    Next7Days,
}

impl PdcFilter {
    /// Whether a cheque dated `cheque_date` falls in this filter on `today`.
    #[must_use]
    pub fn matches(self, cheque_date: DateYmd, today: DateYmd) -> bool {
        let d = days_until_due(cheque_date, today);
        match self {
            Self::All => true,
            Self::DueToday => d == 0,
            Self::Overdue => d < 0,
            Self::Next7Days => (1..=7).contains(&d),
        }
    }
}

/// What a returned cheque posts (F11-FR-006, F11-BR-002). Amounts in cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReturnPlan {
    /// Customer debit item: the amount, plus the charges when they are recovered.
    pub ar_debit: Money,
    /// Bank credit: the amount plus the charges, always.
    pub bank_credit: Money,
    /// Written off when the customer is not charged (BAD_DEBT).
    pub bad_debt: Money,
    /// Bank charges expensed (BANK.CHARGES) when they are not recovered.
    pub bank_charges: Money,
}

/// Build the return plan (F11-BR-002: the original allocations stay, the customer gets a
/// new debit item when the return is recovered).
///
/// # Errors
/// [`ChequeError::NegativeCharges`] for a negative charge.
pub fn return_plan(
    amount: Money,
    charges: Money,
    recover: bool,
) -> Result<ReturnPlan, ChequeError> {
    if charges.0 < 0 {
        return Err(ChequeError::NegativeCharges);
    }
    let bank_credit = Money(amount.0 + charges.0);
    if recover {
        Ok(ReturnPlan {
            ar_debit: bank_credit,
            bank_credit,
            bad_debt: Money::ZERO,
            bank_charges: Money::ZERO,
        })
    } else {
        Ok(ReturnPlan {
            ar_debit: Money::ZERO,
            bank_credit,
            bad_debt: amount,
            bank_charges: charges,
        })
    }
}

/// Two cheques are duplicates when their bank, number and amount all match (F11-FR-002).
#[must_use]
pub fn is_duplicate(bank_id: i64, cheque_no: &str, amount: i64, other: (i64, &str, i64)) -> bool {
    other.0 == bank_id && other.1.trim() == cheque_no.trim() && other.2 == amount
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> DateYmd {
        DateYmd::parse(s).unwrap()
    }

    #[test]
    fn f11_br_001_only_held_cheques_deposit_and_early_needs_approval() {
        assert_eq!(
            next_status(ChequeStatus::Received, ChequeStep::Deposit),
            Ok(ChequeStatus::Deposited)
        );
        assert_eq!(
            next_status(ChequeStatus::Pdc, ChequeStep::Deposit),
            Ok(ChequeStatus::Deposited)
        );
        assert!(next_status(ChequeStatus::Cleared, ChequeStep::Deposit).is_err());
        assert!(deposit_is_early(ChequeStatus::Pdc, d("2026-12-26"), d("2026-12-16")).unwrap());
        assert!(!deposit_is_early(ChequeStatus::Pdc, d("2026-12-16"), d("2026-12-16")).unwrap());
    }

    #[test]
    fn f11_br_002_return_recovered_debits_customer_and_not_recovered_writes_off() {
        let recovered = return_plan(Money(1_500_000), Money(50_000), true).unwrap();
        assert_eq!(recovered.ar_debit, Money(1_550_000));
        assert_eq!(recovered.bank_credit, Money(1_550_000));
        assert_eq!(recovered.bad_debt, Money::ZERO);

        let written_off = return_plan(Money(1_500_000), Money(50_000), false).unwrap();
        assert_eq!(written_off.ar_debit, Money::ZERO);
        assert_eq!(written_off.bad_debt, Money(1_500_000));
        assert_eq!(written_off.bank_charges, Money(50_000));
        assert_eq!(written_off.bank_credit, Money(1_550_000));
    }

    #[test]
    fn f11_fr_003_pdc_filters_against_today() {
        let today = d("2026-12-16");
        assert!(PdcFilter::DueToday.matches(d("2026-12-16"), today));
        assert!(PdcFilter::Overdue.matches(d("2026-12-10"), today));
        assert!(PdcFilter::Next7Days.matches(d("2026-12-23"), today));
        assert!(!PdcFilter::Next7Days.matches(d("2026-12-26"), today));
    }

    #[test]
    fn f11_fr_002_duplicate_is_same_bank_number_and_amount() {
        assert!(is_duplicate(1, "000123", 500, (1, "000123", 500)));
        assert!(!is_duplicate(1, "000123", 500, (2, "000123", 500)));
        assert!(!is_duplicate(1, "000123", 500, (1, "000123", 501)));
    }

    #[test]
    fn f11_fr_006_return_reason_parses_only_the_five_reasons() {
        assert_eq!(ReturnReason::parse("STALE"), Ok(ReturnReason::Stale));
        assert!(ReturnReason::parse("LOST").is_err());
    }
}
