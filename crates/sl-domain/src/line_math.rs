use crate::money::{Money, div_round_half_away};
use crate::pct::Pct;
use crate::qty::Qty;

/// Net unit price = unit price − line discount amount (F06-BR-001).
pub fn net_unit_price(unit_price: Money, discount_bp: Pct) -> Money {
    let discount = unit_price.apply_bp(discount_bp);
    unit_price.checked_sub(discount).unwrap_or(Money::ZERO)
}

/// Line amount = round(qty × net unit price, 2) (F06-BR-001, data-conventions §2).
pub fn line_amount(qty: Qty, net_unit_price: Money) -> Money {
    net_unit_price.mul_qty(qty)
}

/// Spread an invoice discount across line amounts using the largest-remainder
/// method so the spread sums exactly to `discount` (F06-FR-007). `discount` must
/// not exceed the sum of the line amounts.
pub fn spread_invoice_discount(line_amounts: &[Money], discount: Money) -> Vec<Money> {
    let discount_cents = discount.cents() as i128;
    let total: i128 = line_amounts.iter().map(|m| m.cents() as i128).sum();

    if total <= 0 || discount_cents <= 0 {
        return line_amounts.iter().map(|_| Money::ZERO).collect();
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

    shares
        .into_iter()
        .map(|c| Money::from_cents(c as i64))
        .collect()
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
    let cents = net_total.cents();
    let rounded = match policy {
        InvoiceRounding::None => cents,
        InvoiceRounding::Rs1 => div_round_half_away(cents as i128, 100) as i64 * 100,
        InvoiceRounding::Cents50 => div_round_half_away(cents as i128, 50) as i64 * 50,
    };
    let rounded = Money::from_cents(rounded);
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
        let net = net_unit_price(Money::from_cents(10000), Pct::from_bp(1000));
        assert_eq!(net, Money::from_cents(9000));
        assert_eq!(
            line_amount(Qty::from_thousandths(3000), net),
            Money::from_cents(27000)
        );
        // qty 1.5 @ net 2.33 → 3.495 → 3.50.
        let net = net_unit_price(Money::from_cents(233), Pct::ZERO);
        assert_eq!(
            line_amount(Qty::from_thousandths(1500), net),
            Money::from_cents(350)
        );
    }

    #[test]
    fn f06_fr_007_invoice_discount_spread_sums_exactly() {
        let lines = [
            Money::from_cents(10000),
            Money::from_cents(20000),
            Money::from_cents(30000),
        ];
        let spread = spread_invoice_discount(&lines, Money::from_cents(10000));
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
            let spread = spread_invoice_discount(&lines, discount);
            prop_assert_eq!(Money::sum(spread.iter().copied()).unwrap(), discount);
        }
    }
}
