//! F13 purchasing arithmetic: GRN line prices (F13-BR-001..003), the extra-cost
//! allocation into landed cost (F13-FR-006), GRN totals and the supplier-invoice
//! check (F13-FR-007), exact landed receipts (F13-FR-010) and purchase-return
//! values (F13-FR-020/021). Pure rules: no I/O, no floating point (CLAUDE.md rule 4).

use crate::money::{Money, div_round_half_away, i64_saturating};
use crate::pct::{Pct, PctError};
use crate::pricing::{self, RetailRounding};
use crate::qty::Qty;

/// F13-FR-007: a posting whose grand total differs from the supplier's invoice
/// total by more than this needs confirmation (Rs 1.00).
pub const INVOICE_TOLERANCE: Money = Money(100);

/// Why a purchasing calculation was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurchasingError {
    /// A discount outside 0–100 %.
    Discount(PctError),
    /// A negative amount where only zero or more is allowed.
    NegativeAmount,
    /// A quantity that is not positive (F13-BR-004).
    NonPositiveQty,
    /// Extra costs to spread over lines whose values are all zero.
    NoValueToAllocate,
}

impl From<PctError> for PurchasingError {
    fn from(e: PctError) -> Self {
        Self::Discount(e)
    }
}

/// The prices of one GRN line (F13-FR-002..004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinePrices {
    /// Supplier price × (1 − discount), in cents (F13-BR-001).
    pub unit_cost: Money,
    /// The discount as entered or derived from a cost.
    pub discount: Pct,
    pub margin: Pct,
    /// Cost × (1 + margin) with retail rounding when the margin is above 0, else
    /// the current selling price (F13-FR-004, F13-BR-002).
    pub selling: Money,
}

/// `pricing.retail_rounding` as a rule: `NEAREST_5` rounds (F13-BR-003), anything
/// else keeps cents.
#[must_use]
pub fn rounding_from_setting(text: &str) -> RetailRounding {
    if text == "NEAREST_5" {
        RetailRounding::Nearest5
    } else {
        RetailRounding::None
    }
}

/// Prices of a GRN line from its supplier price, discount and margin.
///
/// A margin of 0 keeps `current_selling` (F13-FR-004). The discount must be in
/// 0–100 % (F13-BR-001).
pub fn line_prices(
    supplier_price: Money,
    discount: Pct,
    margin: Pct,
    current_selling: Money,
    rounding: RetailRounding,
) -> Result<LinePrices, PurchasingError> {
    if supplier_price.cents() < 0 || margin.bp() < 0 {
        return Err(PurchasingError::NegativeAmount);
    }
    let unit_cost = pricing::unit_cost(supplier_price, discount)?;
    let selling = if margin.bp() == 0 {
        current_selling
    } else {
        pricing::selling_from_margin(unit_cost, margin, rounding)
    };
    Ok(LinePrices {
        unit_cost,
        discount,
        margin,
        selling,
    })
}

/// The discount that gives `unit_cost` from `supplier_price` (F13-FR-002: editing
/// the cost recalculates the discount).
#[must_use]
pub fn discount_for_cost(supplier_price: Money, unit_cost: Money) -> Pct {
    pricing::discount_from_cost(supplier_price, unit_cost)
}

/// Change from `old` to `new` in basis points (F13-FR-004 ↑/↓ %). Zero when there
/// is no old price.
#[must_use]
pub fn change_bp(old: Money, new: Money) -> Pct {
    if old.cents() <= 0 {
        return Pct::ZERO;
    }
    let bp = div_round_half_away(
        (new.cents() - old.cents()) as i128 * 10_000,
        old.cents() as i128,
    );
    Pct::from_bp(i64_saturating(bp) as i32)
}

/// Value of a line at a unit amount: `unit × qty`, rounded half up (F13-BR-001).
#[must_use]
pub fn line_value(unit: Money, qty: Qty) -> Money {
    unit.mul_qty(qty)
}

/// Spread `total` over `weights` in proportion to value, in whole cents, so that
/// the shares add up to `total` exactly (F13-FR-006). Each share is the floor of
/// its exact proportion; the cents left over go one each to the lines with the
/// largest remainders (ties to the earlier line).
///
/// `total` and every weight must be ≥ 0. A non-zero `total` over weights that sum
/// to zero is refused.
pub fn allocate_by_value(total: i64, weights: &[i64]) -> Result<Vec<i64>, PurchasingError> {
    if total < 0 || weights.iter().any(|w| *w < 0) {
        return Err(PurchasingError::NegativeAmount);
    }
    let sum: i128 = weights.iter().map(|w| i128::from(*w)).sum();
    if total == 0 || weights.is_empty() {
        return Ok(vec![0; weights.len()]);
    }
    if sum == 0 {
        return Err(PurchasingError::NoValueToAllocate);
    }
    let total128 = i128::from(total);
    let mut shares: Vec<i64> = Vec::with_capacity(weights.len());
    let mut remainders: Vec<(i128, usize)> = Vec::with_capacity(weights.len());
    for (i, w) in weights.iter().enumerate() {
        let exact = total128 * i128::from(*w);
        let floor = exact / sum;
        shares.push(i64_saturating(floor));
        remainders.push((exact - floor * sum, i));
    }
    let assigned: i64 = shares.iter().sum();
    let mut left = total - assigned;
    // Largest remainder first; equal remainders go to the earlier line.
    remainders.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, i) in remainders {
        if left == 0 {
            break;
        }
        if weights[i] > 0 {
            shares[i] += 1;
            left -= 1;
        }
    }
    Ok(shares)
}

/// GRN totals (F13-FR-007). Tax is always supplied by the caller (0 while the tax
/// engine is off, F17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Totals {
    pub gross: Money,
    pub discount: Money,
    pub net: Money,
    pub extra: Money,
    pub tax: Money,
    pub grand: Money,
}

/// Totals with tax (F17-FR-006): `grosses` are price × qty, `billed` the line values as
/// the supplier bills them (tax inside them when prices are inclusive), `nets` the line
/// values before tax. `discount = gross − billed`; `grand = net + extra + tax`. `None` on overflow.
#[must_use]
pub fn totals_taxed(
    grosses: &[Money],
    billed: &[Money],
    nets: &[Money],
    extra: Money,
    tax: Money,
) -> Option<Totals> {
    let gross = Money::sum(grosses.iter().copied())?;
    let billed_total = Money::sum(billed.iter().copied())?;
    let net = Money::sum(nets.iter().copied())?;
    let discount = gross.checked_sub(billed_total)?;
    let grand = net.checked_add(extra)?.checked_add(tax)?;
    Some(Totals {
        gross,
        discount,
        net,
        extra,
        tax,
        grand,
    })
}

/// Totals from the line grosses (price × qty), the line values (cost × qty), the
/// extra costs and the tax. `discount = gross − net`; `grand = net + extra + tax`.
/// `None` on overflow.
#[must_use]
pub fn totals(grosses: &[Money], values: &[Money], extra: Money, tax: Money) -> Option<Totals> {
    let gross = Money::sum(grosses.iter().copied())?;
    let net = Money::sum(values.iter().copied())?;
    let discount = gross.checked_sub(net)?;
    let grand = net.checked_add(extra)?.checked_add(tax)?;
    Some(Totals {
        gross,
        discount,
        net,
        extra,
        tax,
        grand,
    })
}

/// `grand − invoice total`, when the supplier's invoice total was entered
/// (F13-FR-007). Positive when the GRN is more than the invoice.
#[must_use]
pub fn invoice_difference(grand: Money, invoice_total: Option<Money>) -> Option<Money> {
    invoice_total.and_then(|inv| grand.checked_sub(inv))
}

/// Whether a difference needs the user's confirmation: more than Rs 1 either way
/// (F13-FR-007).
#[must_use]
pub fn needs_invoice_confirmation(difference: Option<Money>) -> bool {
    difference.is_some_and(|d| d.cents().abs() > INVOICE_TOLERANCE.cents())
}

/// Extra costs spread over the stock lines by value (F13-FR-006): the share of each
/// line of the extra-cost total, in cents, from the line values.
pub fn extra_cost_shares(
    extra_total: Money,
    line_values: &[Money],
) -> Result<Vec<Money>, PurchasingError> {
    let weights: Vec<i64> = line_values.iter().map(|m| m.cents()).collect();
    allocate_by_value(extra_total.cents(), &weights)
        .map(|shares| shares.into_iter().map(Money).collect())
}

/// One receipt piece of a landed line: `qty` thousandths at `unit_cost` cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LandedPiece {
    pub qty: i64,
    pub unit_cost: i64,
}

/// Split a landed line value over `qty` into at most two pieces whose exact value
/// is the landed value (F13-FR-010).
///
/// A layer carries one whole-cent unit cost, so a value that does not divide by
/// the quantity is split: with `c = ⌊1000·L / q⌋` and `b = 1000·L − q·c`, `q − b`
/// thousandths cost `c` and `b` thousandths cost `c + 1`. The sum of
/// `qty × unit_cost` over the pieces is then exactly `1000 × L`.
pub fn landed_pieces(landed: Money, qty: Qty) -> Result<Vec<LandedPiece>, PurchasingError> {
    if qty.0 <= 0 {
        return Err(PurchasingError::NonPositiveQty);
    }
    if landed.cents() < 0 {
        return Err(PurchasingError::NegativeAmount);
    }
    let q = i128::from(qty.0);
    let thousand_l = 1000 * i128::from(landed.cents());
    let c = thousand_l / q;
    let b = thousand_l - q * c;
    let mut pieces = Vec::with_capacity(2);
    if q - b > 0 {
        pieces.push(LandedPiece {
            qty: i64_saturating(q - b),
            unit_cost: i64_saturating(c),
        });
    }
    if b > 0 {
        pieces.push(LandedPiece {
            qty: i64_saturating(b),
            unit_cost: i64_saturating(c + 1),
        });
    }
    Ok(pieces)
}

/// Units of a GRN line that can still be returned (F13-AC-005): received less
/// what is already returned, never below zero.
#[must_use]
pub fn returnable_qty(received: i64, returned: i64) -> i64 {
    (received - returned).max(0)
}

/// Purchase price variance on a return (F13 §8): the value owed back to the
/// supplier less the inventory value that leaves (positive: a gain for the shop).
#[must_use]
pub fn return_variance(value: Money, inventory_out: Money) -> Option<Money> {
    value.checked_sub(inventory_out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn f13_br_001_unit_cost_and_value() {
        // 500.00 less 10 % = 450.00; 2 units = 900.00.
        let p = line_prices(
            Money::from_cents(50000),
            Pct::from_bp(1000),
            Pct::ZERO,
            Money::from_cents(60000),
            RetailRounding::Nearest5,
        )
        .unwrap();
        assert_eq!(p.unit_cost, Money::from_cents(45000));
        assert_eq!(
            line_value(p.unit_cost, Qty::from_thousandths(2000)),
            Money::from_cents(90000)
        );
    }

    #[test]
    fn f13_br_001_discount_above_100_percent_is_refused() {
        assert_eq!(
            line_prices(
                Money::from_cents(100),
                Pct::from_bp(10001),
                Pct::ZERO,
                Money::ZERO,
                RetailRounding::Nearest5
            ),
            Err(PurchasingError::Discount(PctError::DiscountOutOfRange))
        );
    }

    #[test]
    fn f13_fr_004_zero_margin_keeps_the_current_selling_price() {
        let p = line_prices(
            Money::from_cents(12000),
            Pct::ZERO,
            Pct::ZERO,
            Money::from_cents(17500),
            RetailRounding::Nearest5,
        )
        .unwrap();
        assert_eq!(p.selling, Money::from_cents(17500));
    }

    #[test]
    fn f13_fr_004_margin_sets_the_selling_price_and_change_is_shown() {
        // Cost 120.00 at 25 % → 150.00; from 140.00 that is +7.14 %.
        let p = line_prices(
            Money::from_cents(12000),
            Pct::ZERO,
            Pct::from_bp(2500),
            Money::from_cents(14000),
            RetailRounding::Nearest5,
        )
        .unwrap();
        assert_eq!(p.selling, Money::from_cents(15000));
        assert_eq!(
            change_bp(Money::from_cents(14000), p.selling),
            Pct::from_bp(714)
        );
        assert_eq!(change_bp(Money::ZERO, p.selling), Pct::ZERO);
    }

    #[test]
    fn f13_fr_006_remainder_goes_to_the_largest_remainders_first() {
        // 10 cents over three equal lines: 3.33 each → 4, 3, 3 (earlier line first).
        assert_eq!(allocate_by_value(10, &[1, 1, 1]).unwrap(), vec![4, 3, 3]);
        // 1000 over 1 : 2 → 333.33 and 666.67; the second line has the larger
        // remainder (2/3 against 1/3), so it takes the spare cent: 333 and 667.
        assert_eq!(allocate_by_value(1000, &[1, 2]).unwrap(), vec![333, 667]);
        assert_eq!(allocate_by_value(0, &[5, 5]).unwrap(), vec![0, 0]);
    }

    #[test]
    fn f13_fr_006_extra_costs_over_zero_value_lines_are_refused() {
        assert_eq!(
            allocate_by_value(100, &[0, 0]),
            Err(PurchasingError::NoValueToAllocate)
        );
        assert_eq!(
            allocate_by_value(-1, &[1]),
            Err(PurchasingError::NegativeAmount)
        );
    }

    #[test]
    fn f13_fr_007_totals_add_up() {
        let grosses = [Money::from_cents(50000), Money::from_cents(20000)];
        let values = [Money::from_cents(45000), Money::from_cents(20000)];
        let t = totals(&grosses, &values, Money::from_cents(1500), Money::ZERO).unwrap();
        assert_eq!(t.gross, Money::from_cents(70000));
        assert_eq!(t.net, Money::from_cents(65000));
        assert_eq!(t.discount, Money::from_cents(5000));
        assert_eq!(t.grand, Money::from_cents(66500));
    }

    #[test]
    fn f13_fr_007_invoice_difference_over_rs1_needs_confirmation() {
        let grand = Money::from_cents(10000);
        // Exactly Rs 1.00 is within tolerance; Rs 1.01 is not.
        assert!(!needs_invoice_confirmation(invoice_difference(
            grand,
            Some(Money::from_cents(9900))
        )));
        assert!(needs_invoice_confirmation(invoice_difference(
            grand,
            Some(Money::from_cents(9899))
        )));
        assert!(needs_invoice_confirmation(invoice_difference(
            grand,
            Some(Money::from_cents(10101))
        )));
        // No invoice total entered: nothing to compare.
        assert!(!needs_invoice_confirmation(invoice_difference(grand, None)));
    }

    #[test]
    fn f13_fr_010_landed_pieces_are_exact_for_a_fractional_unit() {
        // 1,000.00 over 3 units (3000 thousandths) → 333.33 each: 333 and 334 cents.
        let pieces = landed_pieces(Money::from_cents(100000), Qty::from_thousandths(3000)).unwrap();
        let total: i128 = pieces
            .iter()
            .map(|p| i128::from(p.qty) * i128::from(p.unit_cost))
            .sum();
        assert_eq!(total, 1000 * 100000);
        assert_eq!(pieces.iter().map(|p| p.qty).sum::<i64>(), 3000);
    }

    #[test]
    fn f13_br_004_returnable_qty_never_goes_negative() {
        assert_eq!(returnable_qty(10_000, 3_000), 7_000);
        assert_eq!(returnable_qty(10_000, 12_000), 0);
    }

    proptest! {
        #[test]
        fn f13_prop_extra_cost_shares_sum_exactly(
            total in 0i64..10_000_000_000i64,
            weights in proptest::collection::vec(0i64..1_000_000_000i64, 1..40),
        ) {
            let sum: i64 = weights.iter().sum();
            let shares = allocate_by_value(total, &weights);
            if sum == 0 && total > 0 {
                prop_assert_eq!(shares, Err(PurchasingError::NoValueToAllocate));
            } else {
                let shares = shares.unwrap();
                prop_assert_eq!(shares.iter().sum::<i64>(), total);
                for (share, w) in shares.iter().zip(&weights) {
                    prop_assert!(*share >= 0);
                    if sum > 0 {
                        // Within one cent of the exact proportion: |share·Σw − total·w| < Σw.
                        let diff = i128::from(*share) * i128::from(sum)
                            - i128::from(total) * i128::from(*w);
                        prop_assert!(diff.abs() < i128::from(sum));
                    }
                    if *w == 0 {
                        prop_assert_eq!(*share, 0);
                    }
                }
            }
        }

        #[test]
        fn f13_prop_landed_pieces_are_exact(
            landed in 0i64..1_000_000_000i64,
            q in 1i64..10_000_000i64,
        ) {
            let pieces = landed_pieces(Money::from_cents(landed), Qty::from_thousandths(q)).unwrap();
            let qty_sum: i64 = pieces.iter().map(|p| p.qty).sum();
            prop_assert_eq!(qty_sum, q);
            let value: i128 = pieces
                .iter()
                .map(|p| i128::from(p.qty) * i128::from(p.unit_cost))
                .sum();
            prop_assert_eq!(value, 1000 * i128::from(landed));
            prop_assert!(pieces.len() <= 2);
        }
    }
}
