//! F18 report rules: pure arithmetic on quantities and cents, with no I/O.
//!
//! The reports and the owner dashboard compute their figures from these rules, so
//! the same reorder, cash and profit definitions apply everywhere (F18-FR-007,
//! F18-AC-001, F18-AC-002). Quantities are thousandths and money is cents (rule 4).

/// F18-AC-002: an item is listed for reorder when its on-hand quantity is at or
/// below its reorder level (both in thousandths).
#[must_use]
pub fn is_below_reorder(on_hand: i64, reorder_level: i64) -> bool {
    on_hand <= reorder_level
}

/// F18-AC-001 (sales velocity): the suggested order is the forecast less the stock
/// on hand, never below zero. The forecast is the quantity sold in the range times
/// the cover factor (the number of future periods covered). Quantities are thousandths
/// and the cover factor is thousandths too, so the product is divided back by 1000.
#[must_use]
pub fn suggested_order(sold_in_range: i64, cover_factor: i64, on_hand: i64) -> i64 {
    let forecast = sold_in_range.saturating_mul(cover_factor) / 1_000;
    forecast.saturating_sub(on_hand).max(0)
}

/// Cash taken on sales, less the change handed back (F06-FR-040).
#[must_use]
pub fn cash_sales(cash_tendered: i64, change_given: i64) -> i64 {
    cash_tendered - change_given
}

/// Expected cash in the drawer for a day: cash sales, plus the cash part of receipts
/// on account, less cash refunded on returns (F18-FR-001).
#[must_use]
pub fn expected_cash(cash_sales: i64, receipts_cash: i64, refunds_cash: i64) -> i64 {
    cash_sales + receipts_cash - refunds_cash
}

/// Gross profit of a day: the margin on the day's sales, less the margin given back
/// on the day's sales returns (F18-FR-007).
#[must_use]
pub fn gross_profit(sales_net: i64, sales_cost: i64, returns_net: i64, returns_cost: i64) -> i64 {
    (sales_net - sales_cost) - (returns_net - returns_cost)
}

/// Money past due: every ageing bucket after the first ("not yet due") bucket.
#[must_use]
pub fn overdue_amount(buckets: &[i64]) -> i64 {
    buckets.iter().skip(1).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F18-AC-001: 12 sold in range, factor 2, on hand 5 → forecast 24, suggested 19.
    #[test]
    fn f18_ac_001_sales_velocity_suggests_forecast_less_on_hand() {
        assert_eq!(suggested_order(12_000, 2_000, 5_000), 19_000);
        // Enough on hand: nothing to order.
        assert_eq!(suggested_order(1_000, 1_000, 5_000), 0);
    }

    /// F18-AC-002: on hand 3 with reorder level 5 is listed; on hand 6 is not.
    #[test]
    fn f18_ac_002_reorder_lists_items_at_or_below_the_level() {
        assert!(is_below_reorder(3_000, 5_000));
        assert!(!is_below_reorder(6_000, 5_000));
        // At the level exactly, the item is listed.
        assert!(is_below_reorder(5_000, 5_000));
    }

    #[test]
    fn f18_fr_001_expected_cash_adds_cash_receipts_and_takes_refunds() {
        // Cash 1,000.00 tendered, 50.00 change, receipts 300.00 cash, refund 100.00.
        let sales = cash_sales(100_000, 5_000);
        assert_eq!(sales, 95_000);
        assert_eq!(expected_cash(sales, 30_000, 10_000), 115_000);
    }

    #[test]
    fn f18_fr_007_gross_profit_is_net_of_returns() {
        // Sales 500.00 at cost 300.00; returns 100.00 at cost 60.00.
        assert_eq!(gross_profit(50_000, 30_000, 10_000, 6_000), 16_000);
    }

    #[test]
    fn f18_fr_007_overdue_is_every_bucket_after_the_first() {
        assert_eq!(overdue_amount(&[100, 20, 30, 0, 5]), 55);
        assert_eq!(overdue_amount(&[]), 0);
    }
}
