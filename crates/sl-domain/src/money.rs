use crate::pct::Pct;
use crate::qty::Qty;

/// Money in integer cents (`100` = Rs 1.00). Never floating point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Money(pub i64);

impl Money {
    pub const ZERO: Self = Self(0);

    pub const fn from_cents(cents: i64) -> Self {
        Self(cents)
    }

    pub const fn cents(self) -> i64 {
        self.0
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }

    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(Self)
    }

    pub fn checked_neg(self) -> Option<Self> {
        self.0.checked_neg().map(Self)
    }

    /// Checked sum; `None` on overflow.
    pub fn sum(iter: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut acc = 0i64;
        for m in iter {
            acc = acc.checked_add(m.0)?;
        }
        Some(Self(acc))
    }

    /// `Money × Qty` → `Money`. Amount in cents = `cents × qty_thousandths / 1000`,
    /// rounded half up with ties away from zero (data-conventions §2, D-7).
    pub fn mul_qty(self, qty: Qty) -> Self {
        let n = self.0 as i128 * qty.0 as i128;
        Self(i64_saturating(div_round_half_away(n, 1000)))
    }

    /// Apply a percentage (basis points): `cents × bp / 10000`, rounded half up
    /// with ties away from zero. This is the discount-amount rule of data-conventions §2.
    pub fn apply_bp(self, pct: Pct) -> Self {
        let n = self.0 as i128 * pct.0 as i128;
        Self(i64_saturating(div_round_half_away(n, 10000)))
    }

    /// Truncate to whole rupees (drop paise, toward zero).
    pub fn trunc_rupees(self) -> Self {
        Self(self.0 / 100 * 100)
    }
}

/// Divide `n` by `divisor` rounding half away from zero. `divisor` must be positive.
///
/// Half-away-from-zero (rather than plain half-up) so a reversal mirrors the
/// original exactly: `-0.005` rounds to `-0.01` (backend plan D-7).
pub(crate) fn div_round_half_away(n: i128, divisor: i128) -> i128 {
    let sign = if n < 0 { -1i128 } else { 1i128 };
    let abs = n.unsigned_abs();
    let d = divisor as u128;
    let q = abs / d;
    let r = abs % d;
    let mut rounded = q;
    if r * 2 >= d {
        rounded += 1;
    }
    sign * rounded as i128
}

/// Saturating `i128 → i64` conversion. Money values are contractually bounded,
/// but the intermediate `i128` product can exceed `i64` at the extremes; saturate
/// rather than wrap (the unchecked `as` cast truncates the high bits).
pub(crate) fn i64_saturating(x: i128) -> i64 {
    match i64::try_from(x) {
        Ok(v) => v,
        Err(_) if x < 0 => i64::MIN,
        Err(_) => i64::MAX,
    }
}

/// Saturating `i128 → i32` conversion for basis points (same rationale as above).
pub(crate) fn i32_saturating(x: i128) -> i32 {
    match i32::try_from(x) {
        Ok(v) => v,
        Err(_) if x < 0 => i32::MIN,
        Err(_) => i32::MAX,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc2_line_amount_round_half_up() {
        // Exact: qty 1.000 @ Rs 100.50 → Rs 100.50.
        assert_eq!(
            Money::from_cents(10050).mul_qty(Qty::from_thousandths(1000)),
            Money::from_cents(10050)
        );
        // qty 1.500 @ Rs 2.33 → 3.495 → 3.50.
        assert_eq!(
            Money::from_cents(233).mul_qty(Qty::from_thousandths(1500)),
            Money::from_cents(350)
        );
        // Half up on a tie: 0.5 cent → 1 cent.
        assert_eq!(
            Money::from_cents(1).mul_qty(Qty::from_thousandths(500)),
            Money::from_cents(1)
        );
        // Ties away from zero for negatives (D-7).
        assert_eq!(
            Money::from_cents(-1).mul_qty(Qty::from_thousandths(500)),
            Money::from_cents(-1)
        );
        assert_eq!(
            Money::from_cents(-233).mul_qty(Qty::from_thousandths(1500)),
            Money::from_cents(-350)
        );
    }

    #[test]
    fn dc2_discount_amount_round_half_up() {
        // Exact: 10 % of Rs 500.00.
        assert_eq!(
            Money::from_cents(50000).apply_bp(Pct::from_bp(1000)),
            Money::from_cents(5000)
        );
        // 5 % of Rs 3.33 = 16.65 → 17.
        assert_eq!(
            Money::from_cents(333).apply_bp(Pct::from_bp(500)),
            Money::from_cents(17)
        );
        // 10 % of Rs 3.33 = 33.3 → 33.
        assert_eq!(
            Money::from_cents(333).apply_bp(Pct::from_bp(1000)),
            Money::from_cents(33)
        );
    }

    #[test]
    fn trunc_rupees_drops_paise() {
        assert_eq!(
            Money::from_cents(60750).trunc_rupees(),
            Money::from_cents(60700)
        );
        assert_eq!(
            Money::from_cents(60700).trunc_rupees(),
            Money::from_cents(60700)
        );
        assert_eq!(
            Money::from_cents(999).trunc_rupees(),
            Money::from_cents(900)
        );
    }

    #[test]
    fn checked_arithmetic() {
        assert_eq!(
            Money::from_cents(10).checked_add(Money::from_cents(5)),
            Some(Money::from_cents(15))
        );
        assert_eq!(
            Money::from_cents(10).checked_sub(Money::from_cents(15)),
            Some(Money::from_cents(-5))
        );
        assert_eq!(
            Money::from_cents(i64::MIN).checked_sub(Money::from_cents(1)),
            None
        );
        assert_eq!(
            Money::from_cents(10).checked_sub(Money::from_cents(3)),
            Some(Money::from_cents(7))
        );
        assert_eq!(
            Money::from_cents(5).checked_neg(),
            Some(Money::from_cents(-5))
        );
        assert_eq!(
            Money::sum([
                Money::from_cents(1),
                Money::from_cents(2),
                Money::from_cents(3)
            ]),
            Some(Money::from_cents(6))
        );
    }

    proptest::proptest! {
        #[test]
        fn dc2_prop_mul_qty_matches_i128_reference(
            cents in -10_000_000i64..10_000_000i64,
            qty in -10_000_000i64..10_000_000i64,
        ) {
            let got = Money::from_cents(cents).mul_qty(Qty::from_thousandths(qty));
            let expected = div_round_half_away(cents as i128 * qty as i128, 1000) as i64;
            proptest::prop_assert_eq!(got.cents(), expected);
        }
    }
}
