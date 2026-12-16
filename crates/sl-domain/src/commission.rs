//! F15 commission rules as pure functions (no I/O).
//!
//! * A scheme earns on the commissionable lines of an invoice: stock lines always,
//!   non-stock lines only when the scheme includes them (F15-FR-022).
//! * FLAT and CATEGORY schemes earn `base × rate`. The rate is the matching rule's
//!   rate (item, then make, then category) or the scheme default (F15-FR-021).
//! * FIXED_PER_ITEM schemes earn `fixed amount × qty` for each line that has a
//!   matching rule (item, then make, then category).
//! * The base is the line net (`SALES`) or the line net less its FIFO cost
//!   (`GROSS_PROFIT`).
//! * Each invoice is rounded once, to cents, half away from zero (F15-BR-002).
//!   A scheme never yields a negative commission on one invoice.
//! * A return, void or reassignment moves a proportional share of the commission
//!   (F15-AC-002, F07-FR-007); [`scaled`] does that split with the same rounding.
//! * Money is `i64` cents and rates are `i64` basis points. No floating point.

use std::fmt;
use std::str::FromStr;

/// Scheme type (F15-FR-021). `Tiered` is recognised but not calculated yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemeType {
    Flat,
    Category,
    FixedPerItem,
    Tiered,
}

impl SchemeType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flat => "FLAT",
            Self::Category => "CATEGORY",
            Self::FixedPerItem => "FIXED_PER_ITEM",
            Self::Tiered => "TIERED",
        }
    }
}

impl FromStr for SchemeType {
    type Err = CommissionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "FLAT" => Ok(Self::Flat),
            "CATEGORY" => Ok(Self::Category),
            "FIXED_PER_ITEM" => Ok(Self::FixedPerItem),
            "TIERED" => Ok(Self::Tiered),
            _ => Err(CommissionError::UnknownType),
        }
    }
}

/// The base a scheme earns on (F15-FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommissionBase {
    Sales,
    GrossProfit,
}

impl CommissionBase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sales => "SALES",
            Self::GrossProfit => "GROSS_PROFIT",
        }
    }
}

impl FromStr for CommissionBase {
    type Err = CommissionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "SALES" => Ok(Self::Sales),
            "GROSS_PROFIT" => Ok(Self::GrossProfit),
            _ => Err(CommissionError::UnknownBase),
        }
    }
}

/// When a commission entry becomes payable (F15-FR-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayableOn {
    Posting,
    FullPayment,
}

impl PayableOn {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Posting => "POSTING",
            Self::FullPayment => "FULL_PAYMENT",
        }
    }
}

impl FromStr for PayableOn {
    type Err = CommissionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "POSTING" => Ok(Self::Posting),
            "FULL_PAYMENT" => Ok(Self::FullPayment),
            _ => Err(CommissionError::UnknownPayableOn),
        }
    }
}

/// Status of a commission entry. `Paid` is terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryStatus {
    Pending,
    Payable,
    Paid,
}

impl EntryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Payable => "PAYABLE",
            Self::Paid => "PAID",
        }
    }
}

impl FromStr for EntryStatus {
    type Err = CommissionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "PENDING" => Ok(Self::Pending),
            "PAYABLE" => Ok(Self::Payable),
            "PAID" => Ok(Self::Paid),
            _ => Err(CommissionError::UnknownStatus),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommissionError {
    UnknownType,
    UnknownBase,
    UnknownPayableOn,
    UnknownStatus,
    /// `TIERED` schemes are deferred (F15-FR-021, F15 deferred scope).
    TieredDeferred,
}

impl fmt::Display for CommissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::UnknownType => "unknown commission scheme type",
            Self::UnknownBase => "unknown commission base",
            Self::UnknownPayableOn => "unknown payable rule",
            Self::UnknownStatus => "unknown commission entry status",
            Self::TieredDeferred => "tiered commission schemes are not available yet",
        };
        f.write_str(text)
    }
}

impl std::error::Error for CommissionError {}

/// The parts of a scheme the calculation reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemeSpec {
    pub scheme_type: SchemeType,
    pub base: CommissionBase,
    pub include_non_stock: bool,
    pub default_rate_bp: i64,
}

/// A rule of a CATEGORY or FIXED_PER_ITEM scheme. Exactly one of the three ids is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleSpec {
    pub item_id: Option<i64>,
    pub make_id: Option<i64>,
    pub category_id: Option<i64>,
    pub rate_bp: i64,
    pub fixed_amount: i64,
}

/// One line of an invoice as the calculation sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommissionLine {
    pub is_stock: bool,
    pub item_id: i64,
    pub make_id: Option<i64>,
    pub category_id: Option<i64>,
    /// Thousandths.
    pub qty: i64,
    /// Line net after discounts, before tax, in cents.
    pub net: i64,
    /// FIFO cost of the line in cents (0 for non-stock lines).
    pub cost: i64,
}

impl CommissionLine {
    fn commissionable(&self, spec: &SchemeSpec) -> bool {
        self.is_stock || spec.include_non_stock
    }

    fn base_cents(&self, spec: &SchemeSpec) -> i64 {
        match spec.base {
            CommissionBase::Sales => self.net,
            CommissionBase::GrossProfit => self.net - self.cost,
        }
    }
}

/// The rule that applies to a line: the item rule, then the make rule, then the category rule.
fn matching_rule<'a>(line: &CommissionLine, rules: &'a [RuleSpec]) -> Option<&'a RuleSpec> {
    let by = |pick: fn(&RuleSpec) -> Option<i64>, key: Option<i64>| {
        key.and_then(|k| rules.iter().find(|r| pick(r) == Some(k)))
    };
    by(|r| r.item_id, Some(line.item_id))
        .or_else(|| by(|r| r.make_id, line.make_id))
        .or_else(|| by(|r| r.category_id, line.category_id))
}

/// The commission an invoice earns under a scheme, in cents (F15-BR-002: rounded once,
/// half away from zero, and never negative).
///
/// `TIERED` is refused with [`CommissionError::TieredDeferred`].
pub fn invoice_commission(
    spec: &SchemeSpec,
    rules: &[RuleSpec],
    lines: &[CommissionLine],
) -> Result<i64, CommissionError> {
    match spec.scheme_type {
        SchemeType::Tiered => Err(CommissionError::TieredDeferred),
        SchemeType::Flat | SchemeType::Category => {
            // Σ base × rate in cents × bp; one division at the end.
            let mut numerator: i128 = 0;
            for line in lines.iter().filter(|l| l.commissionable(spec)) {
                let rate = matching_rule(line, rules).map_or(spec.default_rate_bp, |r| r.rate_bp);
                numerator += i128::from(line.base_cents(spec)) * i128::from(rate);
            }
            Ok(clamp_nonnegative(div_round_half_away(numerator, 10_000)))
        }
        SchemeType::FixedPerItem => {
            // Σ fixed amount (cents per unit) × qty (thousandths); one division at the end.
            let mut numerator: i128 = 0;
            for line in lines.iter().filter(|l| l.commissionable(spec)) {
                if let Some(rule) = matching_rule(line, rules) {
                    numerator += i128::from(rule.fixed_amount) * i128::from(line.qty);
                }
            }
            Ok(clamp_nonnegative(div_round_half_away(numerator, 1_000)))
        }
    }
}

/// The share of `full` that corresponds to `part` of `whole`, rounded to cents
/// (F15-AC-002: a return of 2,000 of 10,000 reverses 20 % of the commission).
/// Returns `full` when `part >= whole`, and `0` when `whole <= 0`.
pub fn scaled(full: i64, part: i64, whole: i64) -> i64 {
    if whole <= 0 {
        return 0;
    }
    if part >= whole {
        return full;
    }
    let numerator = i128::from(full) * i128::from(part);
    clamp_i64(div_round_half_away(numerator, i128::from(whole)))
}

/// When an entry becomes payable (F15-FR-024): at posting for `POSTING`; for
/// `FULL_PAYMENT` only once the invoice is settled.
pub fn status_for(payable_on: PayableOn, invoice_settled: bool) -> EntryStatus {
    match payable_on {
        PayableOn::Posting => EntryStatus::Payable,
        PayableOn::FullPayment if invoice_settled => EntryStatus::Payable,
        PayableOn::FullPayment => EntryStatus::Pending,
    }
}

/// `n / d` rounded half away from zero. `d` must be positive.
fn div_round_half_away(n: i128, d: i128) -> i128 {
    debug_assert!(d > 0);
    let half = d / 2;
    if n >= 0 {
        (n + half) / d
    } else {
        -((-n + half) / d)
    }
}

fn clamp_nonnegative(v: i128) -> i64 {
    if v <= 0 { 0 } else { clamp_i64(v) }
}

fn clamp_i64(v: i128) -> i64 {
    i64::try_from(v).unwrap_or(if v < 0 { i64::MIN } else { i64::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(rate: i64) -> SchemeSpec {
        SchemeSpec {
            scheme_type: SchemeType::Flat,
            base: CommissionBase::Sales,
            include_non_stock: false,
            default_rate_bp: rate,
        }
    }

    fn stock(item: i64, net: i64) -> CommissionLine {
        CommissionLine {
            is_stock: true,
            item_id: item,
            make_id: Some(1),
            category_id: Some(10),
            qty: 1_000,
            net,
            cost: 0,
        }
    }

    #[test]
    fn f15_ac_001_flat_five_percent_on_net_ten_thousand_is_five_hundred() {
        let lines = [stock(1, 10_000)];
        assert_eq!(invoice_commission(&flat(500), &[], &lines), Ok(500));
    }

    #[test]
    fn f15_br_002_rounds_once_per_invoice_half_away_from_zero() {
        // 333 × 5 % = 16.65 → 17 (half away); two lines of 1 cent at 50 % round as one
        // invoice total (1.0 → 1), not per line.
        let lines = [stock(1, 333)];
        assert_eq!(invoice_commission(&flat(500), &[], &lines), Ok(17));
        let halves = [stock(1, 1), stock(2, 1)];
        let fifty = flat(5_000);
        assert_eq!(invoice_commission(&fifty, &[], &halves), Ok(1));
    }

    #[test]
    fn f15_br_002_scaled_split_matches_the_return_share() {
        // A 2,000 return of a 10,000 invoice with 500 earned reverses 100 (F15-AC-002).
        assert_eq!(scaled(500, 2_000, 10_000), 100);
        assert_eq!(scaled(500, 10_000, 10_000), 500);
        assert_eq!(scaled(500, 0, 10_000), 0);
        assert_eq!(scaled(500, 1, 0), 0);
        // 1/3 of 100 cents is 33.33 → 33; the last third is taken whole by the caller.
        assert_eq!(scaled(100, 1, 3), 33);
    }

    #[test]
    fn f15_fr_021_category_rule_overrides_the_default_rate_by_item_then_make_then_category() {
        let spec = SchemeSpec {
            scheme_type: SchemeType::Category,
            base: CommissionBase::Sales,
            include_non_stock: false,
            default_rate_bp: 300,
        };
        let rules = [
            RuleSpec {
                item_id: None,
                make_id: None,
                category_id: Some(10),
                rate_bp: 800,
                fixed_amount: 0,
            },
            RuleSpec {
                item_id: None,
                make_id: Some(2),
                category_id: None,
                rate_bp: 600,
                fixed_amount: 0,
            },
            RuleSpec {
                item_id: Some(7),
                make_id: None,
                category_id: None,
                rate_bp: 1_000,
                fixed_amount: 0,
            },
        ];
        let by_category = stock(1, 10_000); // category 10 → 8 %
        let by_make = CommissionLine {
            make_id: Some(2),
            category_id: Some(11),
            ..stock(2, 10_000)
        }; // make 2 → 6 %
        let by_item = CommissionLine {
            make_id: Some(2),
            category_id: Some(10),
            ..stock(7, 10_000)
        }; // item 7 beats make and category → 10 %
        let default = CommissionLine {
            make_id: Some(3),
            category_id: Some(12),
            ..stock(9, 10_000)
        }; // no rule → 3 %
        assert_eq!(invoice_commission(&spec, &rules, &[by_category]), Ok(800));
        assert_eq!(invoice_commission(&spec, &rules, &[by_make]), Ok(600));
        assert_eq!(invoice_commission(&spec, &rules, &[by_item]), Ok(1_000));
        assert_eq!(invoice_commission(&spec, &rules, &[default]), Ok(300));
    }

    #[test]
    fn f15_fr_021_fixed_per_item_uses_the_quantity_and_skips_lines_without_a_rule() {
        let spec = SchemeSpec {
            scheme_type: SchemeType::FixedPerItem,
            base: CommissionBase::Sales,
            include_non_stock: false,
            default_rate_bp: 0,
        };
        let rules = [RuleSpec {
            item_id: Some(1),
            make_id: None,
            category_id: None,
            rate_bp: 0,
            fixed_amount: 5_000,
        }];
        let two = CommissionLine {
            qty: 2_000,
            ..stock(1, 9_999)
        };
        let unruled = stock(2, 10_000);
        // 2 units × Rs 50.00 = Rs 100.00; the unruled line earns nothing.
        assert_eq!(
            invoice_commission(&spec, &rules, &[two, unruled]),
            Ok(10_000)
        );
    }

    #[test]
    fn f15_fr_022_gross_profit_base_is_net_less_cost_and_never_negative() {
        let spec = SchemeSpec {
            base: CommissionBase::GrossProfit,
            ..flat(1_000)
        };
        let profit = CommissionLine {
            cost: 6_000,
            ..stock(1, 10_000)
        };
        assert_eq!(invoice_commission(&spec, &[], &[profit]), Ok(400));
        let loss = CommissionLine {
            cost: 12_000,
            ..stock(1, 10_000)
        };
        assert_eq!(invoice_commission(&spec, &[], &[loss]), Ok(0));
    }

    #[test]
    fn f15_fr_022_non_stock_lines_are_excluded_unless_the_scheme_includes_them() {
        let labour = CommissionLine {
            is_stock: false,
            ..stock(5, 4_000)
        };
        let items = [stock(1, 6_000), labour];
        assert_eq!(invoice_commission(&flat(1_000), &[], &items), Ok(600));
        let including = SchemeSpec {
            include_non_stock: true,
            ..flat(1_000)
        };
        assert_eq!(invoice_commission(&including, &[], &items), Ok(1_000));
    }

    #[test]
    fn f15_fr_021_tiered_is_refused_until_it_is_built() {
        let spec = SchemeSpec {
            scheme_type: SchemeType::Tiered,
            ..flat(500)
        };
        assert_eq!(
            invoice_commission(&spec, &[], &[stock(1, 10_000)]),
            Err(CommissionError::TieredDeferred)
        );
    }

    #[test]
    fn f15_fr_024_full_payment_waits_for_settlement_and_posting_does_not() {
        assert_eq!(
            status_for(PayableOn::FullPayment, false),
            EntryStatus::Pending
        );
        assert_eq!(
            status_for(PayableOn::FullPayment, true),
            EntryStatus::Payable
        );
        assert_eq!(status_for(PayableOn::Posting, false), EntryStatus::Payable);
    }

    #[test]
    fn scheme_words_round_trip_and_unknown_words_are_refused() {
        for t in [
            SchemeType::Flat,
            SchemeType::Category,
            SchemeType::FixedPerItem,
            SchemeType::Tiered,
        ] {
            assert_eq!(t.as_str().parse::<SchemeType>(), Ok(t));
        }
        assert_eq!(
            "NOPE".parse::<SchemeType>(),
            Err(CommissionError::UnknownType)
        );
        assert_eq!(
            "GROSS_PROFIT".parse::<CommissionBase>(),
            Ok(CommissionBase::GrossProfit)
        );
        assert_eq!("PAID".parse::<EntryStatus>(), Ok(EntryStatus::Paid));
        assert_eq!(
            "FULL_PAYMENT".parse::<PayableOn>(),
            Ok(PayableOn::FullPayment)
        );
    }
}
