//! F18 report rules: pure arithmetic on quantities and cents, with no I/O.
//!
//! The reports and the owner dashboard compute their figures from these rules, so
//! the same reorder, cash and profit definitions apply everywhere (F18-FR-007,
//! F18-AC-001, F18-AC-002). Quantities are thousandths and money is cents (rule 4).

use crate::date::DateYmd;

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

/// A part of a value as basis points, rounded half away from zero (data-conventions §2).
/// `None` when the whole is zero: a percentage of nothing is not shown (F18-FR-001).
#[must_use]
pub fn share_bp(part: i64, whole: i64) -> Option<i64> {
    if whole == 0 {
        return None;
    }
    let bp = crate::money::div_round_half_away(part as i128 * 10_000, whole as i128);
    Some(i64::try_from(bp).unwrap_or(if bp < 0 { i64::MIN } else { i64::MAX }))
}

/// Gross profit percentage of a revenue (F18 GP %): profit as a share of revenue in
/// basis points. `None` when there is no revenue.
#[must_use]
pub fn gp_pct_bp(profit: i64, revenue: i64) -> Option<i64> {
    share_bp(profit, revenue)
}

/// F18-BR-001: the statement balance a bank should show. The book balance less the
/// deposits booked but not yet on the statement, plus the payments booked but not yet
/// presented. Amounts are cents and all positive.
#[must_use]
pub fn bank_expected_balance(book: i64, uncleared_deposits: i64, uncleared_payments: i64) -> i64 {
    book - uncleared_deposits + uncleared_payments
}

/// F18-BR-003: an account whose amounts are cost values: the cost of sales accounts and
/// the inventory control account. Users without `items.view_cost` do not see them.
#[must_use]
pub fn is_cost_account(sub_type: &str, control_kind: Option<&str>) -> bool {
    sub_type == "COST_OF_SALES" || control_kind == Some("INVENTORY")
}

/// F18-BR-002: an account's movement in its natural sign. Assets and expenses grow on
/// the debit side; income, liabilities and equity grow on the credit side.
#[must_use]
pub fn natural_movement(account_type: &str, debit: i64, credit: i64) -> i64 {
    match account_type {
        "ASSET" | "EXPENSE" => debit - credit,
        _ => credit - debit,
    }
}

/// F18-BR-002: the twelve calendar months that start with the month of `first`, as
/// `(first day, last day)` pairs. `None` when the dates would leave the supported range.
#[must_use]
pub fn twelve_months(first: DateYmd) -> Option<Vec<(DateYmd, DateYmd)>> {
    let start = first.to_time();
    let (year, month) = (start.year(), u8::from(start.month()));
    let mut out = Vec::with_capacity(12);
    for n in 0..12u8 {
        let index = i32::from(month - 1) + i32::from(n);
        let y = year + index / 12;
        let m = u8::try_from(index % 12 + 1).ok()?;
        let first_day = DateYmd::from_ymd(y, m, 1).ok()?;
        let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        let last_day = DateYmd::from_ymd(ny, nm, 1).ok()?.add_days(-1)?;
        out.push((first_day, last_day));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F18 GP %: 50.00 profit on 200.00 revenue is 25.00%; no revenue shows nothing.
    #[test]
    fn f18_fr_001_gp_percentage_is_profit_over_revenue_in_bp() {
        assert_eq!(gp_pct_bp(5_000, 20_000), Some(2_500));
        // Rounds half away from zero: 1 of 3 is 33.33% → 3333 bp; 2 of 3 is 66.67% → 6667.
        assert_eq!(gp_pct_bp(1, 3), Some(3_333));
        assert_eq!(gp_pct_bp(2, 3), Some(6_667));
        // A loss shows a negative percentage.
        assert_eq!(gp_pct_bp(-5_000, 20_000), Some(-2_500));
        assert_eq!(gp_pct_bp(100, 0), None);
    }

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

    /// F18-BR-001 / F18-AC-010: the book balance less uncleared deposits plus uncleared
    /// payments is the statement balance a reconciled bank shows.
    #[test]
    fn f18_br_001_expected_statement_balance_moves_with_uncleared_lines() {
        // Book 1,000.00; a 200.00 deposit not yet on the statement, a 50.00 cheque not yet
        // presented: the bank should show 850.00.
        assert_eq!(bank_expected_balance(100_000, 20_000, 5_000), 85_000);
        assert_eq!(bank_expected_balance(100_000, 0, 0), 100_000);
    }

    #[test]
    fn f18_br_002_natural_movement_takes_each_type_its_normal_side() {
        assert_eq!(natural_movement("ASSET", 500, 200), 300);
        assert_eq!(natural_movement("EXPENSE", 500, 200), 300);
        assert_eq!(natural_movement("INCOME", 200, 500), 300);
        assert_eq!(natural_movement("LIABILITY", 200, 500), 300);
        assert_eq!(natural_movement("EQUITY", 0, 700), 700);
    }

    #[test]
    fn f18_br_003_cost_accounts_are_cost_of_sales_and_inventory() {
        assert!(is_cost_account("COST_OF_SALES", None));
        assert!(is_cost_account("ASSET", Some("INVENTORY")));
        assert!(!is_cost_account("OPERATING_EXPENSES", None));
        assert!(!is_cost_account("ASSET", Some("AR")));
    }

    /// F18-BR-002: twelve months from any day of March 2026 run March 2026 to February 2027,
    /// with leap-year February 2028 ending on the 29th.
    #[test]
    fn f18_br_002_twelve_months_cover_whole_calendar_months() {
        let months = twelve_months(DateYmd::parse("2026-03-17").unwrap()).unwrap();
        assert_eq!(months.len(), 12);
        assert_eq!(months[0].0.format(), "2026-03-01");
        assert_eq!(months[0].1.format(), "2026-03-31");
        assert_eq!(months[11].0.format(), "2027-02-01");
        assert_eq!(months[11].1.format(), "2027-02-28");
        let leap = twelve_months(DateYmd::parse("2027-03-01").unwrap()).unwrap();
        assert_eq!(leap[11].1.format(), "2028-02-29");
        // December rolls into January of the next year.
        let dec = twelve_months(DateYmd::parse("2026-12-01").unwrap()).unwrap();
        assert_eq!(dec[1].0.format(), "2027-01-01");
    }
}
