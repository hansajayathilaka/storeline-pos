//! F07 sales-return rules: the quantity caps per invoice line (F07-AC-001) and the
//! exact value and cost of each partial return.
//!
//! Partial returns of one line must add up exactly to the line's value and cost, so
//! the amount of a return is the difference of two cumulative roundings:
//! `round(total × (returned + qty) / sold) − round(total × returned / sold)`. Over
//! all returns the differences telescope to `total`, whatever the rounding.

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReturnError {
    #[error("quantity returned is more than the quantity still returnable")]
    ExceedsSold,
    #[error("the sold quantity must be positive")]
    NoSoldQty,
    #[error("amount overflow")]
    Overflow,
}

/// Quantity still returnable on an invoice line: sold less posted returns, never
/// negative (F07-FR-002).
#[must_use]
pub fn returnable_qty(sold: i64, returned: i64) -> i64 {
    (sold - returned).max(0)
}

/// Refuse a return of `qty` more than the line still has (F07-AC-001). Quantities are
/// thousandths.
pub fn check_return_qty(qty: i64, sold: i64, returned: i64) -> Result<(), ReturnError> {
    if sold <= 0 {
        return Err(ReturnError::NoSoldQty);
    }
    if qty > returnable_qty(sold, returned) {
        return Err(ReturnError::ExceedsSold);
    }
    Ok(())
}

/// `round_half_up(total × num / den)` for non-negative values (ties away from zero).
fn scaled(total: i64, num: i64, den: i64) -> Result<i64, ReturnError> {
    if den <= 0 || num < 0 || total < 0 {
        return Err(ReturnError::Overflow);
    }
    let n = i128::from(total) * i128::from(num);
    let d = i128::from(den);
    let r = (n + d / 2) / d;
    i64::try_from(r).map_err(|_| ReturnError::Overflow)
}

/// The part of `total` that belongs to the `qty` returned after `already` returned,
/// out of `sold` (all in thousandths except `total`, which is cents). Exact over
/// partial returns: the parts of a line always sum to `total`.
pub fn cumulative_part(total: i64, sold: i64, already: i64, qty: i64) -> Result<i64, ReturnError> {
    if sold <= 0 {
        return Err(ReturnError::NoSoldQty);
    }
    let after = scaled(total, already + qty, sold)?;
    let before = scaled(total, already, sold)?;
    after.checked_sub(before).ok_or(ReturnError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F07-AC-001: a line of 4 sold, 3 returned, then 2 more is refused (max 1).
    #[test]
    fn f07_ac_001_return_caps_across_partial_returns() {
        assert!(check_return_qty(3_000, 4_000, 0).is_ok());
        assert_eq!(
            check_return_qty(2_000, 4_000, 3_000),
            Err(ReturnError::ExceedsSold)
        );
        assert!(check_return_qty(1_000, 4_000, 3_000).is_ok());
        assert_eq!(returnable_qty(4_000, 4_000), 0);
    }

    #[test]
    fn f07_br_003_partial_returns_add_up_to_the_line_value() {
        // Line of 3 units with an odd total (1000 cents over 3 units), returned 1 + 2.
        let a = cumulative_part(1_000, 3_000, 0, 1_000).unwrap();
        let b = cumulative_part(1_000, 3_000, 1_000, 2_000).unwrap();
        assert_eq!(a + b, 1_000);
        assert_eq!(a, 333);
        assert_eq!(b, 667);
    }

    #[test]
    fn f07_br_002_whole_line_is_exact() {
        // 4 units, cost 1316: the whole line returns 1316 in any split.
        let parts: i64 = [(0, 1_000), (1_000, 3_000)]
            .iter()
            .map(|(done, q)| cumulative_part(1_316, 4_000, *done, *q).unwrap())
            .sum();
        assert_eq!(parts, 1_316);
        // 3 units of cost 329 each = 987 for three of the four units.
        assert_eq!(cumulative_part(1_316, 4_000, 0, 3_000).unwrap(), 987);
    }

    #[test]
    fn zero_sold_is_refused() {
        assert_eq!(check_return_qty(1, 0, 0), Err(ReturnError::NoSoldQty));
        assert_eq!(cumulative_part(10, 0, 0, 1), Err(ReturnError::NoSoldQty));
    }
}
