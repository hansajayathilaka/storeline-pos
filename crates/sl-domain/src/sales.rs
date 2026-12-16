//! F06 counter-sale rules (pure: no I/O, no serde).
//!
//! Line pricing (F06-BR-001), quantity and free-price rules (F06-BR-002), the
//! price floor (F06-FR-004, F06-BR-003), tender settlement with the server-computed
//! ON_ACCOUNT amount and change (backend plan §6.3, F06-FR-022/023), invoice totals
//! with the invoice discount spread across lines (F06-FR-007) and the credit
//! checks of F06-FR-024. All money is `Money` (cents); all quantities `Qty`.

use crate::date::DateYmd;
use crate::line_math::{self, InvoiceRounding, LineMathError};
use crate::money::Money;
use crate::pct::{Pct, PctError};
use crate::qty::{Qty, QtyError};
use thiserror::Error;

/// The reason a zero-price line must carry (F06-BR-002).
pub const FREE_REASON: &str = "FREE";

/// Basis points in 100 %.
pub const FULL_BP: i64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SalesError {
    #[error("quantity must not be zero")]
    ZeroQty,
    #[error("quantity must be positive; returns are entered as sales returns")]
    NegativeQty,
    #[error("this unit takes whole quantities only")]
    DecimalQty,
    #[error("a line with a zero price needs the reason FREE")]
    FreeReasonRequired,
    #[error("discount is out of range")]
    DiscountOutOfRange,
    #[error("change can only be given from cash")]
    ChangeNotFromCash,
    #[error("the on-account amount must be {expected} cents")]
    OnAccountMismatch { expected: i64 },
    #[error("amount overflow")]
    Overflow,
    #[error(transparent)]
    Pct(#[from] PctError),
    #[error(transparent)]
    LineMath(#[from] LineMathError),
    #[error(transparent)]
    Qty(#[from] QtyError),
}

/// A line discount as entered: none, a percentage or an amount per unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineDiscount {
    None,
    Percent(Pct),
    /// Cents off each unit.
    Amount(Money),
}

/// The pricing of one line, per unit and for the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinePricing {
    pub discount_bp: Pct,
    pub discount_amount: Money,
    pub net_unit_price: Money,
}

/// F06-BR-001: net unit price = unit price − discount; the discount is either a
/// percentage (0..=100 %) or an amount that may not exceed the unit price.
pub fn line_pricing(unit_price: Money, discount: LineDiscount) -> Result<LinePricing, SalesError> {
    if unit_price.cents() < 0 {
        return Err(SalesError::DiscountOutOfRange);
    }
    match discount {
        LineDiscount::None => Ok(LinePricing {
            discount_bp: Pct::ZERO,
            discount_amount: Money::ZERO,
            net_unit_price: unit_price,
        }),
        LineDiscount::Percent(pct) => {
            let net = line_math::net_unit_price(unit_price, pct)?;
            let discount_amount = unit_price.checked_sub(net).ok_or(SalesError::Overflow)?;
            Ok(LinePricing {
                discount_bp: pct,
                discount_amount,
                net_unit_price: net,
            })
        }
        LineDiscount::Amount(amount) => {
            if amount.cents() < 0 || amount.cents() > unit_price.cents() {
                return Err(SalesError::DiscountOutOfRange);
            }
            Ok(LinePricing {
                discount_bp: Pct::ZERO,
                discount_amount: amount,
                net_unit_price: unit_price.checked_sub(amount).ok_or(SalesError::Overflow)?,
            })
        }
    }
}

/// F06-BR-002: a quantity is positive (a negative one is a sales return, F07) and
/// whole unless the unit allows decimals.
pub fn check_line_qty(qty: Qty, unit_allows_decimal: bool) -> Result<(), SalesError> {
    if qty.0 == 0 {
        return Err(SalesError::ZeroQty);
    }
    if qty.0 < 0 {
        return Err(SalesError::NegativeQty);
    }
    qty.check_unit(unit_allows_decimal)
        .map_err(|_| SalesError::DecimalQty)?;
    Ok(())
}

/// F06-BR-002: a zero net price needs the reason `FREE`. A priced line needs no
/// reason.
#[must_use]
pub fn free_reason_ok(net_unit_price: Money, reason: Option<&str>) -> bool {
    net_unit_price.cents() != 0 || reason.map(str::trim) == Some(FREE_REASON)
}

/// F06-FR-004 / F06-BR-003: a stock item's net unit price below its floor (the last
/// cost by default) is refused unless the user may sell below cost or approval is
/// given. Non-stock lines have no floor; the caller applies this only to stock.
#[must_use]
pub fn below_floor(net_unit_price: Money, floor: Money) -> bool {
    net_unit_price.cents() < floor.cents()
}

/// The three tender kinds that a customer hands over in money (F06-FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TenderSums {
    pub cash: Money,
    pub cheque: Money,
    pub card: Money,
}

/// What a settlement decided: the amount on account (server-computed), the change
/// given back from cash, and what was paid against the invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settlement {
    pub on_account: Money,
    pub change: Money,
    /// The net total minus the amount on account (the amount actually paid).
    pub paid: Money,
}

/// Backend plan §6.3 tender semantics.
///
/// The ON_ACCOUNT amount is `net − (cash + cheque + card)` when that is positive,
/// and the client's figure must equal it. Change is `max(0, tendered − net)` and is
/// given from cash only, so it may not exceed the cash handed over.
pub fn settle(
    net_total: Money,
    tenders: TenderSums,
    client_on_account: Option<Money>,
) -> Result<Settlement, SalesError> {
    let received =
        Money::sum([tenders.cash, tenders.cheque, tenders.card]).ok_or(SalesError::Overflow)?;
    let on_account = if received.cents() >= net_total.cents() {
        Money::ZERO
    } else {
        net_total
            .checked_sub(received)
            .ok_or(SalesError::Overflow)?
    };
    let change = if received.cents() > net_total.cents() {
        received
            .checked_sub(net_total)
            .ok_or(SalesError::Overflow)?
    } else {
        Money::ZERO
    };
    if change.cents() > tenders.cash.cents() {
        return Err(SalesError::ChangeNotFromCash);
    }
    if let Some(sent) = client_on_account
        && sent != on_account
    {
        return Err(SalesError::OnAccountMismatch {
            expected: on_account.cents(),
        });
    }
    Ok(Settlement {
        on_account,
        change,
        paid: net_total
            .checked_sub(on_account)
            .ok_or(SalesError::Overflow)?,
    })
}

/// The amounts of one line before the invoice discount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineAmounts {
    /// Unit price × qty.
    pub gross: Money,
    /// Line amount after the line discount (F06-BR-001).
    pub amount: Money,
}

/// Invoice totals (F06-FR-009). `line_net` is each line's amount after its share
/// of the invoice discount (F06-FR-007), so the lines add up exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceTotals {
    pub gross: Money,
    pub line_discount_total: Money,
    pub invoice_discount: Money,
    /// Sum of line amounts less the invoice discount, before rounding.
    pub net_before_rounding: Money,
    pub rounding: Money,
    pub net_total: Money,
    pub line_net: Vec<Money>,
}

/// Sum the lines, spread the invoice discount over them (largest remainder, exact)
/// and apply the invoice rounding policy (F06 §7 rounding line).
pub fn invoice_totals(
    lines: &[LineAmounts],
    invoice_discount: Money,
    rounding: InvoiceRounding,
) -> Result<InvoiceTotals, SalesError> {
    invoice_totals_with_tax(lines, invoice_discount, rounding, Money::ZERO)
}

/// [`invoice_totals`] with `tax_added` (F17-FR-003, exclusive prices): tax that is
/// added on top of the lines before the invoice rounding applies. Inclusive tax is
/// already inside the line amounts, so it passes `Money::ZERO`.
pub fn invoice_totals_with_tax(
    lines: &[LineAmounts],
    invoice_discount: Money,
    rounding: InvoiceRounding,
    tax_added: Money,
) -> Result<InvoiceTotals, SalesError> {
    let amounts: Vec<Money> = lines.iter().map(|l| l.amount).collect();
    let gross = Money::sum(lines.iter().map(|l| l.gross)).ok_or(SalesError::Overflow)?;
    let sub = Money::sum(amounts.iter().copied()).ok_or(SalesError::Overflow)?;
    let line_discount_total = gross.checked_sub(sub).ok_or(SalesError::Overflow)?;
    let shares = line_math::spread_invoice_discount(&amounts, invoice_discount)?;
    let line_net = amounts
        .iter()
        .zip(&shares)
        .map(|(amount, share)| amount.checked_sub(*share).ok_or(SalesError::Overflow))
        .collect::<Result<Vec<_>, _>>()?;
    let net_before_rounding = sub
        .checked_sub(invoice_discount)
        .and_then(|n| n.checked_add(tax_added))
        .ok_or(SalesError::Overflow)?;
    let (net_total, rounding_adj) = line_math::invoice_rounding(net_before_rounding, rounding);
    Ok(InvoiceTotals {
        gross,
        line_discount_total,
        invoice_discount,
        net_before_rounding,
        rounding: rounding_adj,
        net_total,
        line_net,
    })
}

/// F06-FR-007: an invoice discount above `sales.max_invoice_discount_pct` needs
/// approval. Exact: `discount × 10 000 > max_bp × sub` (no division).
#[must_use]
pub fn discount_above_max(invoice_discount: Money, sub: Money, max_bp: i32) -> bool {
    let d = i128::from(invoice_discount.cents()) * i128::from(FULL_BP);
    let limit = i128::from(max_bp) * i128::from(sub.cents());
    d > limit
}

/// A customer's state at the time of a credit sale (F06-FR-024, F10-BR-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreditState {
    /// Σ open receivables of the customer, before this sale.
    pub balance: Money,
    /// `customers.credit_limit`; `0` means no limit is set.
    pub limit: Money,
    pub on_hold: bool,
    /// The customer has at least one open item past its due date.
    pub has_overdue: bool,
}

/// The credit conditions a credit sale of `new_on_account` would trip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditIssue {
    LimitExceeded,
    Overdue,
    OnHold,
}

/// F10-BR-004: balance + new amount above a set limit; any overdue item; on hold.
/// Only a sale that puts money on account is checked (the caller skips cash sales).
#[must_use]
pub fn credit_issues(state: &CreditState, new_on_account: Money) -> Vec<CreditIssue> {
    let mut out = Vec::new();
    let after = state.balance.cents() + new_on_account.cents();
    if state.limit.cents() > 0 && after > state.limit.cents() {
        out.push(CreditIssue::LimitExceeded);
    }
    if state.has_overdue {
        out.push(CreditIssue::Overdue);
    }
    if state.on_hold {
        out.push(CreditIssue::OnHold);
    }
    out
}

/// An open item is overdue once its due date (document date + credit days,
/// F10-BR-002) is before `today`.
#[must_use]
pub fn is_overdue(document_date: DateYmd, credit_days: i64, today: DateYmd) -> bool {
    document_date
        .add_days(credit_days)
        .is_some_and(|due| today.is_after(due))
}

/// Parse the `sales.invoice_rounding` setting; unknown text means no rounding.
#[must_use]
pub fn invoice_rounding_from_setting(text: &str) -> InvoiceRounding {
    match text {
        "RS1" => InvoiceRounding::Rs1,
        "CENTS50" => InvoiceRounding::Cents50,
        _ => InvoiceRounding::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> DateYmd {
        DateYmd::parse(s).unwrap()
    }

    #[test]
    fn f06_br_001_percent_discount_and_line_amount_round_half_up() {
        // 333.33 less 10 %: discount 33.333 → 33.33; net 300.00 exactly.
        let p = line_pricing(Money(33333), LineDiscount::Percent(Pct(1000))).unwrap();
        assert_eq!(p.net_unit_price, Money(30000));
        assert_eq!(p.discount_amount, Money(3333));
        // qty 1.5 × Rs 99.99 = 14,998.5 cents → 14,999 (half away from zero).
        let amount = line_math::line_amount(Qty(1500), Money(9999));
        assert_eq!(amount, Money(14999));
    }

    #[test]
    fn f06_br_001_amount_discount_cannot_exceed_the_price() {
        assert_eq!(
            line_pricing(Money(100), LineDiscount::Amount(Money(101))),
            Err(SalesError::DiscountOutOfRange)
        );
        let p = line_pricing(Money(100), LineDiscount::Amount(Money(25))).unwrap();
        assert_eq!(p.net_unit_price, Money(75));
    }

    #[test]
    fn f06_br_002_zero_and_negative_quantities_are_refused() {
        assert_eq!(check_line_qty(Qty(0), true), Err(SalesError::ZeroQty));
        assert_eq!(
            check_line_qty(Qty(-1000), true),
            Err(SalesError::NegativeQty)
        );
        assert_eq!(
            check_line_qty(Qty(1500), false),
            Err(SalesError::DecimalQty)
        );
        assert_eq!(check_line_qty(Qty(1000), false), Ok(()));
    }

    #[test]
    fn f06_br_002_zero_price_needs_the_reason_free() {
        assert!(!free_reason_ok(Money::ZERO, None));
        assert!(!free_reason_ok(Money::ZERO, Some("gift")));
        assert!(free_reason_ok(Money::ZERO, Some(" FREE ")));
        assert!(free_reason_ok(Money(1), None));
    }

    #[test]
    fn f06_fr_004_price_below_floor_is_detected() {
        assert!(below_floor(Money(9999), Money(10000)));
        assert!(!below_floor(Money(10000), Money(10000)));
    }

    #[test]
    fn f06_ac_002_on_account_is_the_remainder_after_cash() {
        // Total 5,000, cash 2,000, account customer → on account 3,000.
        let s = settle(
            Money(500_000),
            TenderSums {
                cash: Money(200_000),
                ..TenderSums::default()
            },
            Some(Money(300_000)),
        )
        .unwrap();
        assert_eq!(s.on_account, Money(300_000));
        assert_eq!(s.change, Money::ZERO);
        assert_eq!(s.paid, Money(200_000));
    }

    #[test]
    fn plan_6_3_client_on_account_must_match_the_server_figure() {
        let err = settle(
            Money(500_000),
            TenderSums {
                cash: Money(200_000),
                ..TenderSums::default()
            },
            Some(Money(250_000)),
        )
        .unwrap_err();
        assert_eq!(err, SalesError::OnAccountMismatch { expected: 300_000 });
        // Sending no figure is allowed: the server computes it.
        assert!(
            settle(
                Money(500_000),
                TenderSums {
                    cash: Money(200_000),
                    ..TenderSums::default()
                },
                None
            )
            .is_ok()
        );
    }

    #[test]
    fn plan_6_3_change_is_given_only_from_cash() {
        // A 1,200 cheque for a 1,000 sale: 200 change, but no cash to give it from.
        let err = settle(
            Money(100_000),
            TenderSums {
                cheque: Money(120_000),
                ..TenderSums::default()
            },
            None,
        )
        .unwrap_err();
        assert_eq!(err, SalesError::ChangeNotFromCash);
        // Cash 1,500 for 1,000: change 500 from cash.
        let s = settle(
            Money(100_000),
            TenderSums {
                cash: Money(150_000),
                ..TenderSums::default()
            },
            None,
        )
        .unwrap();
        assert_eq!(s.change, Money(50_000));
        assert_eq!(s.on_account, Money::ZERO);
        assert_eq!(s.paid, Money(100_000));
    }

    #[test]
    fn f06_br_004_fully_paid_by_card_and_cheque_is_a_cash_sale() {
        let s = settle(
            Money(100_000),
            TenderSums {
                cheque: Money(60_000),
                card: Money(40_000),
                ..TenderSums::default()
            },
            None,
        )
        .unwrap();
        assert_eq!(s.on_account, Money::ZERO);
    }

    #[test]
    fn f06_fr_007_invoice_discount_spread_sums_exactly() {
        let lines = [
            LineAmounts {
                gross: Money(10000),
                amount: Money(10000),
            },
            LineAmounts {
                gross: Money(10000),
                amount: Money(10000),
            },
            LineAmounts {
                gross: Money(10000),
                amount: Money(10000),
            },
        ];
        // 100.00 spread over three equal lines: 33.34 + 33.33 + 33.33.
        let t = invoice_totals(&lines, Money(10000), InvoiceRounding::None).unwrap();
        assert_eq!(t.line_net.iter().map(|m| m.cents()).sum::<i64>(), 20000);
        assert_eq!(t.line_net, vec![Money(6666), Money(6667), Money(6667)]);
        assert_eq!(t.net_total, Money(20000));
        assert_eq!(t.rounding, Money::ZERO);
    }

    #[test]
    fn f06_br_001_invoice_totals_include_line_discounts_and_rounding() {
        let lines = [
            LineAmounts {
                gross: Money(30000),
                amount: Money(27000),
            },
            LineAmounts {
                gross: Money(12345),
                amount: Money(12345),
            },
        ];
        let t = invoice_totals(&lines, Money::ZERO, InvoiceRounding::Rs1).unwrap();
        assert_eq!(t.gross, Money(42345));
        assert_eq!(t.line_discount_total, Money(3000));
        assert_eq!(t.net_before_rounding, Money(39345));
        // Rs 393.45 rounds to Rs 393.00: the rounding line is −0.45.
        assert_eq!(t.net_total, Money(39300));
        assert_eq!(t.rounding, Money(-45));
    }

    #[test]
    fn f06_fr_007_discount_above_the_maximum_is_detected_exactly() {
        // 10 % of 1,000.00 is the limit: 100.00 is allowed, 100.01 is not.
        assert!(!discount_above_max(Money(10000), Money(100_000), 1000));
        assert!(discount_above_max(Money(10001), Money(100_000), 1000));
        assert!(!discount_above_max(Money::ZERO, Money::ZERO, 1000));
    }

    #[test]
    fn f06_ac_006_credit_limit_overdue_and_hold_are_reported() {
        // Limit 50,000, balance 48,000, new 5,000 → over the limit.
        let state = CreditState {
            balance: Money(4_800_000),
            limit: Money(5_000_000),
            on_hold: false,
            has_overdue: false,
        };
        assert_eq!(
            credit_issues(&state, Money(500_000)),
            vec![CreditIssue::LimitExceeded]
        );
        assert!(credit_issues(&state, Money(100_000)).is_empty());
        let no_limit = CreditState {
            limit: Money::ZERO,
            ..state
        };
        assert!(credit_issues(&no_limit, Money(9_999_999)).is_empty());
        let held = CreditState {
            on_hold: true,
            has_overdue: true,
            ..no_limit
        };
        assert_eq!(
            credit_issues(&held, Money(1)),
            vec![CreditIssue::Overdue, CreditIssue::OnHold]
        );
    }

    #[test]
    fn f10_br_002_overdue_after_credit_days() {
        assert!(is_overdue(d("2026-12-01"), 10, d("2026-12-12")));
        assert!(!is_overdue(d("2026-12-01"), 10, d("2026-12-11")));
    }

    #[test]
    fn f06_fr_009_rounding_setting_names() {
        assert_eq!(invoice_rounding_from_setting("RS1"), InvoiceRounding::Rs1);
        assert_eq!(
            invoice_rounding_from_setting("CENTS50"),
            InvoiceRounding::Cents50
        );
        assert_eq!(invoice_rounding_from_setting("NONE"), InvoiceRounding::None);
        assert_eq!(invoice_rounding_from_setting("junk"), InvoiceRounding::None);
    }
}
