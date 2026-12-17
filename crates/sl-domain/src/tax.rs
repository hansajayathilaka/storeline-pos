//! F17 tax engine rules (pure, integer only).
//!
//! Tax is computed per line on the amount after discounts (F17-BR-002), rounded
//! half-up to cents (F17-BR-001). The price basis decides the arithmetic:
//!
//! - **Inclusive**: the line amount already contains the tax, so
//!   `tax = amount × r / (1 + r)` and the taxable amount is `amount − tax` (F17-FR-003).
//! - **Exclusive**: the line amount is net, so `tax = amount × r` and the taxable
//!   amount is the amount itself.
//!
//! Zero-rated (at 0 %), exempt and out-of-scope lines carry no tax. Rates are basis
//! points (`10 000` = 100 %). A posted document keeps its tax (F17-BR-003): a return
//! reverses its share of the original tax with [`return_tax`], never by recomputing.

use crate::money::{Money, div_round_half_away};
use thiserror::Error;

/// 100 % in basis points.
pub const FULL_BP: i64 = 10_000;

/// Tax kinds of a tax code (F17-FR-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxKind {
    Standard,
    ZeroRated,
    Exempt,
    OutOfScope,
    /// A levy on period turnover, not on lines (F17-FR-002). It carries rates like a
    /// standard code, but it is never used as a line's tax code.
    TurnoverLevy,
}

impl TaxKind {
    /// The stored text (`tax_codes.kind`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "STANDARD",
            Self::ZeroRated => "ZERO_RATED",
            Self::Exempt => "EXEMPT",
            Self::OutOfScope => "OUT_OF_SCOPE",
            Self::TurnoverLevy => "TURNOVER_LEVY",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "STANDARD" => Some(Self::Standard),
            "ZERO_RATED" => Some(Self::ZeroRated),
            "EXEMPT" => Some(Self::Exempt),
            "OUT_OF_SCOPE" => Some(Self::OutOfScope),
            "TURNOVER_LEVY" => Some(Self::TurnoverLevy),
            _ => None,
        }
    }

    /// Whether a code of this kind carries a tax rate. Zero-rated lines are taxable at 0 %,
    /// so they carry no tax (and no rate lookup); exempt and out-of-scope lines carry none either.
    #[must_use]
    pub const fn carries_tax(self) -> bool {
        matches!(self, Self::Standard)
    }

    /// Whether a code of this kind takes effective-dated rates. Standard codes rate the
    /// lines; a turnover levy rates the period turnover (F17-FR-002).
    #[must_use]
    pub const fn takes_rate(self) -> bool {
        matches!(self, Self::Standard | Self::TurnoverLevy)
    }

    /// Whether a line may use this code. A turnover levy is never a line's tax.
    #[must_use]
    pub const fn usable_on_lines(self) -> bool {
        !matches!(self, Self::TurnoverLevy)
    }
}

/// Whether prices include tax (`tax.price_basis`, F17-FR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceBasis {
    Inclusive,
    Exclusive,
}

impl PriceBasis {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inclusive => "INCLUSIVE",
            Self::Exclusive => "EXCLUSIVE",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "INCLUSIVE" => Some(Self::Inclusive),
            "EXCLUSIVE" => Some(Self::Exclusive),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TaxError {
    #[error("tax rate must be between 0 and 100 %")]
    RateOutOfRange,
    #[error("tax amount is out of range")]
    Overflow,
}

/// The tax of one line: the amount that is taxable (excluding tax) and the tax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineTax {
    pub taxable: Money,
    pub tax: Money,
}

/// Tax on one line (F17-BR-001..002). `amount` is the line amount after its discounts.
///
/// # Errors
/// [`TaxError::RateOutOfRange`] for a rate outside `0..=10 000` bp.
pub fn line_tax(
    amount: Money,
    rate_bp: i64,
    kind: TaxKind,
    basis: PriceBasis,
) -> Result<LineTax, TaxError> {
    if !(0..=FULL_BP).contains(&rate_bp) {
        return Err(TaxError::RateOutOfRange);
    }
    if !kind.carries_tax() || rate_bp == 0 {
        return Ok(LineTax {
            taxable: amount,
            tax: Money::ZERO,
        });
    }
    let a = i128::from(amount.cents());
    let r = i128::from(rate_bp);
    let full = i128::from(FULL_BP);
    let tax = match basis {
        PriceBasis::Inclusive => div_round_half_away(a * r, full + r),
        PriceBasis::Exclusive => div_round_half_away(a * r, full),
    };
    let tax = i64::try_from(tax).map_err(|_| TaxError::Overflow)?;
    let taxable = match basis {
        PriceBasis::Inclusive => amount.checked_sub(Money(tax)),
        PriceBasis::Exclusive => Some(amount),
    }
    .ok_or(TaxError::Overflow)?;
    Ok(LineTax {
        taxable,
        tax: Money(tax),
    })
}

/// F17-FR-002 turnover levy on a period's turnover: `turnover × rate`, rounded half-up
/// to cents. The rate is basis points (`tax_rates.rate_bp`).
pub fn turnover_levy(turnover: Money, rate_bp: i64) -> Result<Money, TaxError> {
    if !(0..=FULL_BP).contains(&rate_bp) {
        return Err(TaxError::RateOutOfRange);
    }
    let levy = div_round_half_away(
        i128::from(turnover.cents()) * i128::from(rate_bp),
        i128::from(FULL_BP),
    );
    i64::try_from(levy)
        .map(Money)
        .map_err(|_| TaxError::Overflow)
}

/// F17-FR-008: the rate in force on `date` (ISO `yyyy-mm-dd`). `rates` holds
/// `(effective_from, rate_bp)` pairs in any order; the latest one on or before
/// `date` applies. `None` when no rate is effective yet.
#[must_use]
pub fn rate_on(rates: &[(&str, i64)], date: &str) -> Option<i64> {
    rates
        .iter()
        .filter(|(from, _)| *from <= date)
        .max_by(|a, b| a.0.cmp(b.0))
        .map(|(_, rate)| *rate)
}

/// Tax on `qty_cum` of a line that sold `qty_total` for `tax_total` (proportional,
/// half-up). Quantities are in thousandths.
pub fn proportional_tax(tax_total: Money, qty_total: i64, qty_cum: i64) -> Result<Money, TaxError> {
    if qty_total <= 0 || qty_cum < 0 || qty_cum > qty_total {
        return Err(TaxError::Overflow);
    }
    let n = i128::from(tax_total.cents()) * i128::from(qty_cum);
    let v = div_round_half_away(n, i128::from(qty_total));
    i64::try_from(v).map(Money).map_err(|_| TaxError::Overflow)
}

/// Tax a return reverses (F17-BR-003): the share of the original line tax for the
/// quantities now returned, `prev` already returned and `now` returned this time.
/// Cumulative rounding telescopes, so partial returns never over- or under-reverse.
pub fn return_tax(
    tax_total: Money,
    qty_total: i64,
    qty_prev: i64,
    qty_now: i64,
) -> Result<Money, TaxError> {
    let after = proportional_tax(tax_total, qty_total, qty_prev + qty_now)?;
    let before = proportional_tax(tax_total, qty_total, qty_prev)?;
    after.checked_sub(before).ok_or(TaxError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(cents: i64) -> Money {
        Money(cents)
    }

    /// F17-AC-002: inclusive 18 % on a 1,180.00 line → taxable 1,000.00, tax 180.00.
    #[test]
    fn f17_ac_002_inclusive_18_percent_splits_1180() {
        let t = line_tax(c(118_000), 1_800, TaxKind::Standard, PriceBasis::Inclusive).unwrap();
        assert_eq!(t.taxable, c(100_000));
        assert_eq!(t.tax, c(18_000));
    }

    #[test]
    fn f17_br_001_exclusive_tax_is_amount_times_rate() {
        let t = line_tax(c(100_000), 1_800, TaxKind::Standard, PriceBasis::Exclusive).unwrap();
        assert_eq!(t.taxable, c(100_000));
        assert_eq!(t.tax, c(18_000));
    }

    /// F17-BR-001: a tax that is exactly half a cent rounds up (half-up).
    #[test]
    fn f17_br_001_tax_rounds_half_up_per_line() {
        // 1 cent at 50 % exclusive: 0.5 → 1.
        let t = line_tax(c(1), 5_000, TaxKind::Standard, PriceBasis::Exclusive).unwrap();
        assert_eq!(t.tax, c(1));
        // Inclusive 100 % on 1 cent: 1 × 10000 / 20000 = 0.5 → 1.
        let t = line_tax(c(1), 10_000, TaxKind::Standard, PriceBasis::Inclusive).unwrap();
        assert_eq!(t.tax, c(1));
        assert_eq!(t.taxable, c(0));
    }

    /// F17-BR-001: a document's tax is the sum of its line taxes, which can differ
    /// from the tax on the document total.
    #[test]
    fn f17_br_001_per_line_rounding_sums_differently_from_total() {
        let one = line_tax(c(33), 1_000, TaxKind::Standard, PriceBasis::Exclusive).unwrap();
        // 33 × 10% = 3.3 → 3 each; three lines = 9, but 99 × 10% = 9.9 → 10.
        assert_eq!(one.tax, c(3));
        let total = line_tax(c(99), 1_000, TaxKind::Standard, PriceBasis::Exclusive).unwrap();
        assert_eq!(total.tax, c(10));
        assert_eq!(one.tax.cents() * 3, 9);
    }

    /// F17-BR-002: a discounted amount is what is taxed; the caller passes the amount after discount.
    #[test]
    fn f17_br_002_discount_reduces_taxable_amount() {
        let gross = line_tax(c(100_000), 1_800, TaxKind::Standard, PriceBasis::Exclusive).unwrap();
        let after_discount =
            line_tax(c(90_000), 1_800, TaxKind::Standard, PriceBasis::Exclusive).unwrap();
        assert_eq!(gross.tax, c(18_000));
        assert_eq!(after_discount.tax, c(16_200));
        assert_eq!(after_discount.taxable, c(90_000));
    }

    #[test]
    fn f17_fr_002_zero_exempt_and_out_of_scope_carry_no_tax() {
        for kind in [
            TaxKind::ZeroRated,
            TaxKind::Exempt,
            TaxKind::OutOfScope,
            TaxKind::TurnoverLevy,
        ] {
            let t = line_tax(c(50_000), 1_800, kind, PriceBasis::Exclusive).unwrap();
            assert_eq!(t.tax, Money::ZERO, "{kind:?}");
            assert_eq!(t.taxable, c(50_000));
        }
        let zero = line_tax(c(50_000), 0, TaxKind::Standard, PriceBasis::Inclusive).unwrap();
        assert_eq!(zero.tax, Money::ZERO);
    }

    #[test]
    fn f17_fr_002_rate_out_of_range_is_refused() {
        assert_eq!(
            line_tax(c(100), 10_001, TaxKind::Standard, PriceBasis::Exclusive),
            Err(TaxError::RateOutOfRange)
        );
        assert_eq!(
            line_tax(c(100), -1, TaxKind::Standard, PriceBasis::Exclusive),
            Err(TaxError::RateOutOfRange)
        );
    }

    /// F17-AC-003: a rate change dated the 1st applies from that date; earlier documents keep the old rate.
    #[test]
    fn f17_ac_003_rate_change_applies_from_effective_date() {
        let rates = [("2026-01-01", 1_500), ("2026-04-01", 1_800)];
        assert_eq!(rate_on(&rates, "2026-03-31"), Some(1_500));
        assert_eq!(rate_on(&rates, "2026-04-01"), Some(1_800));
        assert_eq!(rate_on(&rates, "2026-12-16"), Some(1_800));
        assert_eq!(rate_on(&rates, "2025-12-31"), None);
        // Order of the input does not matter.
        let shuffled = [("2026-04-01", 1_800), ("2026-01-01", 1_500)];
        assert_eq!(rate_on(&shuffled, "2026-03-31"), Some(1_500));
    }

    /// F17-BR-003: a return reverses the original line's tax share, and partial returns telescope exactly.
    #[test]
    fn f17_br_003_return_reverses_proportional_tax_exactly() {
        // 3 units (3000 thousandths) sold with tax 100.00 (10000 cents).
        let tax = c(10_000);
        let first = return_tax(tax, 3_000, 0, 1_000).unwrap();
        let second = return_tax(tax, 3_000, 1_000, 1_000).unwrap();
        let third = return_tax(tax, 3_000, 2_000, 1_000).unwrap();
        assert_eq!(first.cents() + second.cents() + third.cents(), 10_000);
        assert_eq!(first, c(3_333));
        // Odd split of 2 units out of 3 at a tax of 1 cent: never over-reverses.
        let a = return_tax(c(1), 3_000, 0, 1_000).unwrap();
        let b = return_tax(c(1), 3_000, 1_000, 2_000).unwrap();
        assert_eq!(a.cents() + b.cents(), 1);
    }

    #[test]
    fn f17_br_003_proportional_tax_rejects_bad_quantities() {
        assert!(proportional_tax(c(100), 0, 0).is_err());
        assert!(proportional_tax(c(100), 1_000, 1_001).is_err());
        assert!(proportional_tax(c(100), 1_000, -1).is_err());
    }

    #[test]
    fn f17_fr_003_kinds_and_bases_round_trip_text() {
        for k in [
            TaxKind::Standard,
            TaxKind::ZeroRated,
            TaxKind::Exempt,
            TaxKind::OutOfScope,
            TaxKind::TurnoverLevy,
        ] {
            assert_eq!(TaxKind::parse(k.as_str()), Some(k));
        }
        for b in [PriceBasis::Inclusive, PriceBasis::Exclusive] {
            assert_eq!(PriceBasis::parse(b.as_str()), Some(b));
        }
        assert_eq!(TaxKind::parse("nope"), None);
    }

    /// F17-FR-002: a turnover levy kind carries rates but no line tax and is never a line code.
    #[test]
    fn f17_fr_002_turnover_levy_is_turnover_times_rate_rounded() {
        // 1,000,000.00 turnover at 0.5 % levy → 5,000.00; half a cent rounds up.
        assert_eq!(turnover_levy(c(100_000_000), 50).unwrap(), c(500_000));
        assert_eq!(turnover_levy(c(1), 5_000).unwrap(), c(1));
        assert_eq!(turnover_levy(c(0), 500).unwrap(), Money::ZERO);
        assert!(turnover_levy(c(100), -1).is_err());
        assert!(turnover_levy(c(100), FULL_BP + 1).is_err());
    }

    #[test]
    fn f17_fr_002_turnover_levy_takes_rates_but_no_line_tax() {
        assert!(TaxKind::TurnoverLevy.takes_rate());
        assert!(!TaxKind::TurnoverLevy.usable_on_lines());
        assert!(!TaxKind::TurnoverLevy.carries_tax());
        let t = line_tax(
            c(50_000),
            1_800,
            TaxKind::TurnoverLevy,
            PriceBasis::Exclusive,
        )
        .unwrap();
        assert_eq!(t.tax, Money::ZERO);
        assert!(TaxKind::Standard.usable_on_lines());
        assert!(!TaxKind::Exempt.takes_rate());
    }
}
