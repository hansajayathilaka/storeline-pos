use crate::money::{Money, div_round_half_away, i32_saturating};
use crate::pct::{Pct, PctError};

/// Retail rounding policy (`pricing.retail_rounding`, F02 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetailRounding {
    None,
    Nearest5,
}

/// Unit cost = supplier price − discount amount, both rounded to cents
/// (F13-BR-001, data-conventions §2 discount rule). The discount must be in
/// `0..=10000` basis points (a discount above 100 % is rejected).
pub fn unit_cost(price: Money, discount_bp: Pct) -> Result<Money, PctError> {
    discount_bp.validate_discount()?;
    let discount = price.apply_bp(discount_bp);
    Ok(price.checked_sub(discount).unwrap_or(Money::ZERO))
}

/// The discount percent implied by a price and its discounted cost, in basis points.
/// Used when "editing the cost recalculates the discount" (F13-FR-002).
pub fn discount_from_cost(price: Money, cost: Money) -> Pct {
    if price.cents() <= 0 {
        return Pct::ZERO;
    }
    let bp = div_round_half_away(
        (price.cents() - cost.cents()) as i128 * 10_000,
        price.cents() as i128,
    );
    Pct::from_bp(i32_saturating(bp))
}

/// F13-BR-003: retail rounding bands on whole rupees — last digit 0–3 → 0,
/// 4–7 → 5, 8–9 → +10. Prices ≤ Rs 10 are left unchanged.
pub fn retail_round(money: Money) -> Money {
    let cents = money.cents();
    if cents <= 1000 {
        return money;
    }
    let rupees = cents / 100;
    let last = rupees % 10;
    let rounded = match last {
        0..=3 => rupees - last,
        4..=7 => rupees + (5 - last),
        _ => rupees + (10 - last),
    };
    Money::from_cents(rounded * 100)
}

/// Selling price from cost and margin (F13-BR-002): `cost × (1 + margin)`. When the
/// result is above Rs 10 it is truncated to whole rupees and then retail-rounded;
/// otherwise it is kept to cents. The caller keeps the current price when margin is
/// 0 (F13-FR-004).
pub fn selling_from_margin(cost: Money, margin_bp: Pct, rounding: RetailRounding) -> Money {
    let margin_amount = cost.apply_bp(margin_bp);
    let gross = cost.checked_add(margin_amount).unwrap_or(cost);
    if gross.cents() <= 1000 {
        return gross;
    }
    let truncated = gross.trunc_rupees();
    match rounding {
        RetailRounding::None => truncated,
        RetailRounding::Nearest5 => retail_round(truncated),
    }
}

/// Margin percent implied by a cost and a price, in basis points.
pub fn margin_bp_of(cost: Money, price: Money) -> Pct {
    if cost.cents() <= 0 {
        return Pct::ZERO;
    }
    let bp = div_round_half_away(
        (price.cents() - cost.cents()) as i128 * 10_000,
        cost.cents() as i128,
    );
    Pct::from_bp(i32_saturating(bp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn f13_br_003_retail_round_bands() {
        assert_eq!(
            retail_round(Money::from_cents(12000)),
            Money::from_cents(12000)
        );
        assert_eq!(
            retail_round(Money::from_cents(12300)),
            Money::from_cents(12000)
        );
        assert_eq!(
            retail_round(Money::from_cents(12400)),
            Money::from_cents(12500)
        );
        assert_eq!(
            retail_round(Money::from_cents(12700)),
            Money::from_cents(12500)
        );
        assert_eq!(
            retail_round(Money::from_cents(12800)),
            Money::from_cents(13000)
        );
        assert_eq!(
            retail_round(Money::from_cents(12900)),
            Money::from_cents(13000)
        );
        assert_eq!(
            retail_round(Money::from_cents(13000)),
            Money::from_cents(13000)
        );
    }

    #[test]
    fn f13_br_002_price_up_to_rs10_kept_to_cents() {
        // Rs 6.00 at 25 % margin → Rs 7.50, kept as-is (≤ Rs 10).
        assert_eq!(
            selling_from_margin(
                Money::from_cents(600),
                Pct::from_bp(2500),
                RetailRounding::Nearest5
            ),
            Money::from_cents(750)
        );
        // Rs 8.00 at 30 % margin → Rs 10.40 > Rs 10 → trunc 10.00 → retail round 10.00.
        assert_eq!(
            selling_from_margin(
                Money::from_cents(800),
                Pct::from_bp(3000),
                RetailRounding::Nearest5
            ),
            Money::from_cents(1000)
        );
        // Rs 11.00 at 30 % margin → 14.30 → trunc 14 → retail round 15.
        assert_eq!(
            selling_from_margin(
                Money::from_cents(1100),
                Pct::from_bp(3000),
                RetailRounding::Nearest5
            ),
            Money::from_cents(1500)
        );
    }

    #[test]
    fn f13_ac_001_price_500_disc_10_margin_35_sells_605() {
        // Cost 450.00; 607.5 → trunc 607 → retail round 605.
        let cost = unit_cost(Money::from_cents(50000), Pct::from_bp(1000)).unwrap();
        assert_eq!(cost, Money::from_cents(45000));
        let selling = selling_from_margin(cost, Pct::from_bp(3500), RetailRounding::Nearest5);
        assert_eq!(selling, Money::from_cents(60500));
    }

    #[test]
    fn f13_br_001_unit_cost_rejects_discount_above_100_percent() {
        assert_eq!(
            unit_cost(Money::from_cents(50000), Pct::from_bp(10001)),
            Err(PctError::DiscountOutOfRange)
        );
        assert_eq!(
            unit_cost(Money::from_cents(50000), Pct::from_bp(-1)),
            Err(PctError::DiscountOutOfRange)
        );
        // 100 % discount is a valid zero cost.
        assert_eq!(
            unit_cost(Money::from_cents(50000), Pct::from_bp(10000)).unwrap(),
            Money::ZERO
        );
    }

    #[test]
    fn f13_ac_002_cost_120_m25_is_150_cost_101_m30_is_130() {
        assert_eq!(
            selling_from_margin(
                Money::from_cents(12000),
                Pct::from_bp(2500),
                RetailRounding::Nearest5
            ),
            Money::from_cents(15000)
        );
        // 101 × 1.30 = 131.3 → trunc 131 → retail round 130.
        assert_eq!(
            selling_from_margin(
                Money::from_cents(10100),
                Pct::from_bp(3000),
                RetailRounding::Nearest5
            ),
            Money::from_cents(13000)
        );
    }

    #[test]
    fn margin_and_discount_from_cost() {
        assert_eq!(
            margin_bp_of(Money::from_cents(10000), Money::from_cents(13500)),
            Pct::from_bp(3500)
        );
        assert_eq!(
            discount_from_cost(Money::from_cents(50000), Money::from_cents(45000)),
            Pct::from_bp(1000)
        );
    }

    proptest! {
        #[test]
        fn f13_prop_retail_round_ends_in_0_or_5(cents in 1001i64..10_000_000i64) {
            let rounded = retail_round(Money::from_cents(cents));
            prop_assert_eq!(rounded.cents() % 500, 0, "rounded {} cents", rounded.cents());
        }

        #[test]
        fn f13_prop_retail_round_delta_at_most_3_rupees(cents in 1001i64..10_000_000i64) {
            let rounded = retail_round(Money::from_cents(cents));
            let delta = (rounded.cents() - (cents / 100 * 100)).abs();
            prop_assert!(delta <= 300, "delta {} cents too large", delta);
        }

        #[test]
        fn f13_prop_retail_round_monotonic(
            a in 1001i64..10_000_000i64,
            b in 1001i64..10_000_000i64,
        ) {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            prop_assert!(retail_round(Money::from_cents(lo)) <= retail_round(Money::from_cents(hi)));
        }

        #[test]
        fn f13_prop_retail_round_idempotent(cents in 1001i64..10_000_000i64) {
            let once = retail_round(Money::from_cents(cents));
            prop_assert_eq!(retail_round(once), once);
        }
    }
}
