use crate::money::{Money, div_round_half_away, i64_saturating};
use crate::pct::{Pct, PctError};
use crate::qty::Qty;
use thiserror::Error;

/// Net unit price = unit price − line discount amount (F06-BR-001). The discount
/// must be in `0..=10000` basis points.
pub fn net_unit_price(unit_price: Money, discount_bp: Pct) -> Result<Money, PctError> {
    discount_bp.validate_discount()?;
    let discount = unit_price.apply_bp(discount_bp);
    Ok(unit_price.checked_sub(discount).unwrap_or(Money::ZERO))
}

/// Line amount = round(qty × net unit price, 2) (F06-BR-001, data-conventions §2).
pub fn line_amount(qty: Qty, net_unit_price: Money) -> Money {
    net_unit_price.mul_qty(qty)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LineMathError {
    #[error("invoice discount cannot exceed the total line amount")]
    DiscountExceedsTotal,
    #[error("invoice discount cannot be negative")]
    NegativeDiscount,
    #[error("line amounts cannot be negative")]
    NegativeLineAmount,
}

/// Spread an invoice discount across line amounts using the largest-remainder
/// method so the spread sums exactly to `discount` (F06-FR-007). `discount` must be
/// non-negative and must not exceed the sum of the (non-negative) line amounts.
pub fn spread_invoice_discount(
    line_amounts: &[Money],
    discount: Money,
) -> Result<Vec<Money>, LineMathError> {
    if discount.cents() < 0 {
        return Err(LineMathError::NegativeDiscount);
    }
    if line_amounts.iter().any(|m| m.cents() < 0) {
        return Err(LineMathError::NegativeLineAmount);
    }
    let discount_cents = discount.cents() as i128;
    let total: i128 = line_amounts.iter().map(|m| m.cents() as i128).sum();
    if discount_cents > total {
        return Err(LineMathError::DiscountExceedsTotal);
    }
    if total == 0 {
        return Ok(line_amounts.iter().map(|_| Money::ZERO).collect());
    }

    let mut shares = Vec::with_capacity(line_amounts.len());
    let mut remainders = Vec::with_capacity(line_amounts.len());
    let mut allocated = 0i128;

    for line in line_amounts {
        let amt = line.cents() as i128;
        let exact = discount_cents * amt;
        let floor = exact / total;
        shares.push(floor);
        remainders.push(exact % total);
        allocated += floor;
    }

    let remaining = discount_cents - allocated;
    let mut order: Vec<usize> = (0..remainders.len()).collect();
    order.sort_by(|&a, &b| remainders[b].cmp(&remainders[a]));
    for idx in order.into_iter().take(remaining as usize) {
        shares[idx] += 1;
    }

    Ok(shares
        .into_iter()
        .map(|c| Money::from_cents(i64_saturating(c)))
        .collect())
}

/// Invoice total rounding policy (`sales.invoice_rounding`, F02 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceRounding {
    None,
    Rs1,
    Cents50,
}

/// Returns `(rounded_total, adjustment)` where the adjustment is the difference
/// posted to the rounding account (F06 §7).
pub fn invoice_rounding(net_total: Money, policy: InvoiceRounding) -> (Money, Money) {
    let cents = net_total.cents() as i128;
    let rounded = match policy {
        InvoiceRounding::None => cents,
        InvoiceRounding::Rs1 => div_round_half_away(cents, 100) * 100,
        InvoiceRounding::Cents50 => div_round_half_away(cents, 50) * 50,
    };
    let rounded = Money::from_cents(i64_saturating(rounded));
    let adjustment = rounded.checked_sub(net_total).unwrap_or(Money::ZERO);
    (rounded, adjustment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn f06_br_001_line_amount_round_qty_times_net() {
        // Unit 100.00, 10 % discount → net 90.00; qty 3 → 270.00.
        let net = net_unit_price(Money::from_cents(10000), Pct::from_bp(1000)).unwrap();
        assert_eq!(net, Money::from_cents(9000));
        assert_eq!(
            line_amount(Qty::from_thousandths(3000), net),
            Money::from_cents(27000)
        );
        // qty 1.5 @ net 2.33 → 3.495 → 3.50.
        let net = net_unit_price(Money::from_cents(233), Pct::ZERO).unwrap();
        assert_eq!(
            line_amount(Qty::from_thousandths(1500), net),
            Money::from_cents(350)
        );
    }

    #[test]
    fn f06_br_001_net_unit_price_rejects_discount_above_100_percent() {
        assert_eq!(
            net_unit_price(Money::from_cents(10000), Pct::from_bp(10001)),
            Err(PctError::DiscountOutOfRange)
        );
        assert_eq!(
            net_unit_price(Money::from_cents(10000), Pct::from_bp(-1)),
            Err(PctError::DiscountOutOfRange)
        );
    }

    #[test]
    fn f06_fr_007_invoice_discount_spread_sums_exactly() {
        let lines = [
            Money::from_cents(10000),
            Money::from_cents(20000),
            Money::from_cents(30000),
        ];
        let spread = spread_invoice_discount(&lines, Money::from_cents(10000)).unwrap();
        assert_eq!(
            Money::sum(spread.iter().copied()),
            Some(Money::from_cents(10000))
        );
        // Proportional by value, within 1 cent of the exact share.
        assert!((spread[0].cents() - 1667).abs() <= 1);
        assert!((spread[1].cents() - 3333).abs() <= 1);
        assert!((spread[2].cents() - 5000).abs() <= 1);
    }

    #[test]
    fn f06_fr_007_invoice_discount_rejects_out_of_range() {
        let lines = [Money::from_cents(10000), Money::from_cents(20000)];
        // Negative discount.
        assert_eq!(
            spread_invoice_discount(&lines, Money::from_cents(-1)),
            Err(LineMathError::NegativeDiscount)
        );
        // Discount above the total.
        assert_eq!(
            spread_invoice_discount(&lines, Money::from_cents(30001)),
            Err(LineMathError::DiscountExceedsTotal)
        );
        // Negative line amount.
        assert_eq!(
            spread_invoice_discount(&[Money::from_cents(-1)], Money::from_cents(0)),
            Err(LineMathError::NegativeLineAmount)
        );
        // Discount equal to the total is allowed.
        assert_eq!(
            Money::sum(
                spread_invoice_discount(&lines, Money::from_cents(30000))
                    .unwrap()
                    .iter()
                    .copied()
            ),
            Some(Money::from_cents(30000))
        );
    }

    #[test]
    fn invoice_rounding_policies() {
        let total = Money::from_cents(123478);
        let (r, adj) = invoice_rounding(total, InvoiceRounding::None);
        assert_eq!(r, total);
        assert_eq!(adj, Money::ZERO);

        let (r, adj) = invoice_rounding(total, InvoiceRounding::Rs1);
        assert_eq!(r, Money::from_cents(123500));
        assert_eq!(adj, Money::from_cents(22));

        let (r, adj) = invoice_rounding(total, InvoiceRounding::Cents50);
        assert_eq!(r, Money::from_cents(123500));
        assert_eq!(adj, Money::from_cents(22));
    }

    proptest! {
        #[test]
        fn f06_prop_spread_sums_exactly_to_discount(
            a in 0i64..10_000_000i64,
            b in 0i64..10_000_000i64,
            c in 0i64..10_000_000i64,
        ) {
            let lines = [Money::from_cents(a), Money::from_cents(b), Money::from_cents(c)];
            let total: i64 = lines.iter().map(|m| m.cents()).sum();
            if total == 0 {
                return Ok(());
            }
            let discount = Money::from_cents(total / 2);
            let spread = spread_invoice_discount(&lines, discount).unwrap();
            prop_assert_eq!(Money::sum(spread.iter().copied()).unwrap(), discount);
        }

        #[test]
        fn f06_prop_spread_rejects_discount_above_total_and_negative(
            a in 0i64..1_000_000i64,
            b in 0i64..1_000_000i64,
        ) {
            let lines = [Money::from_cents(a), Money::from_cents(b)];
            let total: i64 = lines.iter().map(|m| m.cents()).sum();
            // Any discount strictly above the total is rejected.
            let too_big = total.saturating_add(1);
            prop_assert_eq!(
                spread_invoice_discount(&lines, Money::from_cents(too_big)),
                Err(LineMathError::DiscountExceedsTotal)
            );
            // Negative discount is rejected.
            prop_assert_eq!(
                spread_invoice_discount(&lines, Money::from_cents(-1)),
                Err(LineMathError::NegativeDiscount)
            );
        }

        #[test]
        fn f06_prop_spread_in_range_sums_and_stays_within_shares(
            a in 0i64..1_000_000i64,
            b in 0i64..1_000_000i64,
        ) {
            let lines = [Money::from_cents(a), Money::from_cents(b)];
            let total: i64 = lines.iter().map(|m| m.cents()).sum();
            let spread = spread_invoice_discount(&lines, Money::from_cents(total)).unwrap();
            prop_assert_eq!(Money::sum(spread.iter().copied()).unwrap(), Money::from_cents(total));
            // No share can exceed its line amount.
            for (share, line) in spread.iter().zip(lines.iter()) {
                prop_assert!(share.cents() <= line.cents());
            }
        }
    }
}
