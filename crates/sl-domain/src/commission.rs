//! F15 commission rules as pure functions (no I/O).
//!
//! * A scheme earns on the commissionable lines of an invoice: stock lines always,
//!   non-stock lines only when the scheme includes them (F15-FR-022).
//! * FLAT and CATEGORY schemes earn `base × rate`. The rate is the matching rule's
//!   rate (item, then make, then category) or the scheme default (F15-FR-021).
//! * FIXED_PER_ITEM schemes earn `fixed amount × qty` for each line that has a
//!   matching rule (item, then make, then category).
//! * TIERED schemes (F15-FR-021, F15-FR-025) are calculated per calendar month on the
//!   mechanic's attributed net sales. Each posted invoice earns a provisional amount at
//!   the band rate ([`provisional_tier_commission`]); the month-end settlement trues the
//!   month up to [`month_commission`]. Tier rates are marginal: each band's rate applies
//!   to the part of the month's sales inside that band. A band's `fixed_amount` is added
//!   once the month's sales are above the band's `from_amount`.
//! * The base is the line net (`SALES`) or the line net less its FIFO cost
//!   (`GROSS_PROFIT`).
//! * Each invoice is rounded once, to cents, half away from zero (F15-BR-002).
//!   A scheme never yields a negative commission on one invoice.
//! * A return, void or reassignment moves a proportional share of the commission
//!   (F15-AC-002, F07-FR-007); [`scaled`] does that split with the same rounding.
//! * Money is `i64` cents and rates are `i64` basis points. No floating point.

use std::fmt;
use std::str::FromStr;

/// Scheme type (F15-FR-021). `Tiered` is calculated by month, not by invoice.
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
    /// A `TIERED` scheme is calculated by month ([`month_commission`]), not per invoice.
    TieredByMonth,
    /// The tier bands are not a valid ladder; the message names the fault.
    InvalidTiers(&'static str),
}

impl fmt::Display for CommissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::UnknownType => "unknown commission scheme type",
            Self::UnknownBase => "unknown commission base",
            Self::UnknownPayableOn => "unknown payable rule",
            Self::UnknownStatus => "unknown commission entry status",
            Self::TieredByMonth => "a tiered scheme is calculated by month, not by invoice",
            Self::InvalidTiers(why) => return f.write_str(why),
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
/// `TIERED` is refused with [`CommissionError::TieredByMonth`]; use
/// [`provisional_tier_commission`] and [`month_commission`].
pub fn invoice_commission(
    spec: &SchemeSpec,
    rules: &[RuleSpec],
    lines: &[CommissionLine],
) -> Result<i64, CommissionError> {
    match spec.scheme_type {
        SchemeType::Tiered => Err(CommissionError::TieredByMonth),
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

/// One band of a TIERED scheme (F15-FR-021). `to_amount` is exclusive; `None` is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TierSpec {
    pub from_amount: i64,
    pub to_amount: Option<i64>,
    pub rate_bp: i64,
    pub fixed_amount: i64,
}

impl TierSpec {
    fn contains(&self, base: i64) -> bool {
        base >= self.from_amount && self.to_amount.is_none_or(|to| base < to)
    }
}

/// Checks a tier ladder (F15-FR-021): at least one band, the first band starts at zero,
/// each band starts where the previous one ends, only the last band is open, rates are
/// 0 to 100 % and fixed amounts are not negative.
pub fn validate_tiers(tiers: &[TierSpec]) -> Result<(), CommissionError> {
    let Some(first) = tiers.first() else {
        return Err(CommissionError::InvalidTiers(
            "a tiered scheme needs at least one band",
        ));
    };
    if first.from_amount != 0 {
        return Err(CommissionError::InvalidTiers(
            "the first band must start at 0",
        ));
    }
    for (i, tier) in tiers.iter().enumerate() {
        if !(0..=10_000).contains(&tier.rate_bp) {
            return Err(CommissionError::InvalidTiers(
                "a band rate must be 0 to 100 %",
            ));
        }
        if tier.fixed_amount < 0 {
            return Err(CommissionError::InvalidTiers(
                "a band fixed amount cannot be negative",
            ));
        }
        let last = i + 1 == tiers.len();
        match (tier.to_amount, last) {
            (None, true) => {}
            (None, false) => {
                return Err(CommissionError::InvalidTiers(
                    "only the last band can be open",
                ));
            }
            (Some(_), true) => {
                return Err(CommissionError::InvalidTiers("the last band must be open"));
            }
            (Some(to), false) => {
                if to <= tier.from_amount {
                    return Err(CommissionError::InvalidTiers(
                        "a band must end above its start",
                    ));
                }
                if tiers[i + 1].from_amount != to {
                    return Err(CommissionError::InvalidTiers(
                        "each band must start where the previous one ends",
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The band a sales base sits in, if any (`None` below the first band or for a base of
/// zero or less).
#[must_use]
pub fn tier_band(tiers: &[TierSpec], base: i64) -> Option<&TierSpec> {
    if base <= 0 {
        return None;
    }
    tiers.iter().find(|t| t.contains(base))
}

/// The commission a mechanic earns for a whole month on `base` cents of attributed sales
/// (F15-FR-021, F15-FR-025). Each band's rate applies to the part of the base inside the
/// band; each band's fixed amount is added once the base is above the band's start. The
/// rate part is rounded once, half away from zero, and the result is never negative.
#[must_use]
pub fn month_commission(tiers: &[TierSpec], base: i64) -> i64 {
    if base <= 0 {
        return 0;
    }
    let mut numerator: i128 = 0;
    let mut fixed: i128 = 0;
    for tier in tiers {
        let top = tier.to_amount.map_or(base, |to| to.min(base));
        let part = top - tier.from_amount;
        if part > 0 {
            numerator += i128::from(part) * i128::from(tier.rate_bp);
        }
        if base > tier.from_amount {
            fixed += i128::from(tier.fixed_amount);
        }
    }
    clamp_nonnegative(div_round_half_away(numerator, 10_000) + fixed)
}

/// The provisional commission on one invoice of a TIERED scheme (F15-FR-021): the invoice
/// `base` at the rate of the band the month's running base sits in once the invoice is
/// added (`base_before` is the month's base before it). The month-end settlement
/// corrects the difference (F15-FR-025).
#[must_use]
pub fn provisional_tier_commission(tiers: &[TierSpec], base_before: i64, base: i64) -> i64 {
    let rate = tier_band(tiers, base_before + base).map_or(0, |t| t.rate_bp);
    clamp_nonnegative(div_round_half_away(
        i128::from(base) * i128::from(rate),
        10_000,
    ))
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
    fn f15_fr_021_tiered_is_not_calculated_per_invoice() {
        let spec = SchemeSpec {
            scheme_type: SchemeType::Tiered,
            ..flat(500)
        };
        assert_eq!(
            invoice_commission(&spec, &[], &[stock(1, 10_000)]),
            Err(CommissionError::TieredByMonth)
        );
    }

    fn band(from: i64, to: Option<i64>, rate: i64, fixed: i64) -> TierSpec {
        TierSpec {
            from_amount: from,
            to_amount: to,
            rate_bp: rate,
            fixed_amount: fixed,
        }
    }

    /// 0–100,000 at 2 %, 100,000–500,000 at 3 % with a 5,000 bonus, above 500,000 at 4 %.
    fn ladder() -> Vec<TierSpec> {
        vec![
            band(0, Some(10_000_000), 200, 0),
            band(10_000_000, Some(50_000_000), 300, 500_000),
            band(50_000_000, None, 400, 0),
        ]
    }

    #[test]
    fn f15_fr_021_month_commission_is_marginal_by_band_with_fixed_bonus_once_reached() {
        let tiers = ladder();
        // 80,000 is inside the first band: 2 %.
        assert_eq!(month_commission(&tiers, 8_000_000), 160_000);
        // 200,000: 2 % of 100,000 + 3 % of 100,000 + the 5,000 bonus of the second band.
        assert_eq!(
            month_commission(&tiers, 20_000_000),
            200_000 + 300_000 + 500_000
        );
        // 600,000: 2,000 + 12,000 + bonus 5,000 + 4 % of 100,000 = 4,000.
        assert_eq!(
            month_commission(&tiers, 60_000_000),
            200_000 + 1_200_000 + 500_000 + 400_000
        );
        assert_eq!(month_commission(&tiers, 0), 0);
        assert_eq!(month_commission(&tiers, -500), 0);
    }

    #[test]
    fn f15_fr_021_a_band_fixed_amount_needs_the_base_above_its_start() {
        let tiers = vec![band(0, Some(100_000), 0, 0), band(100_000, None, 0, 25_000)];
        assert_eq!(month_commission(&tiers, 100_000), 0);
        assert_eq!(month_commission(&tiers, 100_001), 25_000);
    }

    #[test]
    fn f15_fr_025_provisional_uses_the_band_of_the_running_month_total() {
        let tiers = ladder();
        // The month is at 90,000; an invoice of 20,000 takes it into the 3 % band.
        assert_eq!(
            provisional_tier_commission(&tiers, 9_000_000, 2_000_000),
            60_000
        );
        // A small invoice stays in the first band at 2 %.
        assert_eq!(provisional_tier_commission(&tiers, 0, 1_000_000), 20_000);
        // Rounded once, half away from zero: 333 at 2 % is 6.66 → 7.
        assert_eq!(provisional_tier_commission(&tiers, 0, 333), 7);
    }

    #[test]
    fn f15_fr_021_tier_ladders_must_be_contiguous_and_end_open() {
        assert!(validate_tiers(&ladder()).is_ok());
        assert!(validate_tiers(&[]).is_err());
        assert!(validate_tiers(&[band(10, None, 0, 0)]).is_err());
        assert!(validate_tiers(&[band(0, Some(100), 0, 0), band(200, None, 0, 0)]).is_err());
        assert!(validate_tiers(&[band(0, Some(100), 0, 0)]).is_err());
        assert!(validate_tiers(&[band(0, None, 0, 0), band(100, None, 0, 0)]).is_err());
        assert!(validate_tiers(&[band(0, None, 10_001, 0)]).is_err());
        assert!(validate_tiers(&[band(0, None, 0, -1)]).is_err());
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
