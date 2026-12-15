//! F05 inventory ledger rules: movement types and their signs, the
//! negative-stock policy, exact cost arithmetic and the rounding of posted
//! amounts. Pure: no I/O, no serde.
//!
//! Quantities are `i64` thousandths, money is `i64` cents. Cost is carried
//! exactly in *cents × 10⁴* (the `_e4` values, data-conventions §2): a quantity
//! of `q` thousandths at `c` cents costs `q × c × 10` in e4. Posted amounts are
//! rounded to cents half away from zero, and each movement's cents are the
//! change in the rounded balance, so the cents of all movements always add up to
//! the balance (F05-BR-001, IC-9).

use crate::money::{div_round_half_away, i64_saturating};
use thiserror::Error;

/// A movement type (F05 §4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementKind {
    Opening,
    Grn,
    PurchaseReturn,
    Sale,
    SaleReturn,
    CountGain,
    CountLoss,
    AdjustIn,
    AdjustOut,
    Reversal,
}

/// Which way a movement type moves stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Inbound,
    Outbound,
    /// `REVERSAL` mirrors its original, so either sign is valid.
    Either,
}

impl MovementKind {
    /// Every movement type, in catalogue order.
    pub const ALL: [Self; 10] = [
        Self::Opening,
        Self::Grn,
        Self::PurchaseReturn,
        Self::Sale,
        Self::SaleReturn,
        Self::CountGain,
        Self::CountLoss,
        Self::AdjustIn,
        Self::AdjustOut,
        Self::Reversal,
    ];

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Opening => "OPENING",
            Self::Grn => "GRN",
            Self::PurchaseReturn => "PURCHASE_RETURN",
            Self::Sale => "SALE",
            Self::SaleReturn => "SALE_RETURN",
            Self::CountGain => "COUNT_GAIN",
            Self::CountLoss => "COUNT_LOSS",
            Self::AdjustIn => "ADJUST_IN",
            Self::AdjustOut => "ADJUST_OUT",
            Self::Reversal => "REVERSAL",
        }
    }

    #[must_use]
    pub const fn direction(self) -> Direction {
        match self {
            Self::Opening | Self::Grn | Self::SaleReturn | Self::CountGain | Self::AdjustIn => {
                Direction::Inbound
            }
            Self::PurchaseReturn | Self::Sale | Self::CountLoss | Self::AdjustOut => {
                Direction::Outbound
            }
            Self::Reversal => Direction::Either,
        }
    }
}

/// Rule-level failures of the stock ledger. The application maps each to a
/// field error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StockError {
    #[error("a stock movement cannot be zero")]
    ZeroQty,
    #[error("the quantity sign does not match the movement type")]
    WrongSign,
    #[error("quantity must be a positive number of thousandths")]
    NotPositive,
    #[error("unit cost cannot be negative")]
    NegativeCost,
    #[error("unknown movement type")]
    UnknownKind,
    #[error("unknown negative-stock policy")]
    UnknownPolicy,
    #[error("unknown adjustment reason")]
    UnknownReason,
}

/// F05-BR-002 and the sign rule of F05 §4.5: a movement quantity is never zero
/// and its sign follows the type (`REVERSAL` may take either sign).
pub fn check_movement_qty(kind: MovementKind, qty: i64) -> Result<(), StockError> {
    if qty == 0 {
        return Err(StockError::ZeroQty);
    }
    match kind.direction() {
        Direction::Inbound if qty < 0 => Err(StockError::WrongSign),
        Direction::Outbound if qty > 0 => Err(StockError::WrongSign),
        _ => Ok(()),
    }
}

/// Stock issued or received by a document must be a positive quantity; the
/// engine applies the sign from the movement type.
pub fn check_positive_qty(qty: i64) -> Result<(), StockError> {
    if qty > 0 {
        Ok(())
    } else {
        Err(StockError::NotPositive)
    }
}

/// Unit costs are whole cents, never negative.
pub fn check_unit_cost(cents: i64) -> Result<(), StockError> {
    if cents < 0 {
        Err(StockError::NegativeCost)
    } else {
        Ok(())
    }
}

/// `stock.negative_policy` (F05-FR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NegativePolicy {
    /// Negative stock is allowed silently.
    Allow,
    /// Negative stock needs the user's acknowledgement (the default).
    #[default]
    Warn,
    /// Negative stock needs a supervisor approval.
    Block,
}

impl NegativePolicy {
    pub fn parse(s: &str) -> Result<Self, StockError> {
        match s {
            "ALLOW" => Ok(Self::Allow),
            "WARN" => Ok(Self::Warn),
            "BLOCK" => Ok(Self::Block),
            _ => Err(StockError::UnknownPolicy),
        }
    }
}

/// Exact cost of `qty` thousandths at `unit_cost` cents, in cents × 10⁴.
#[must_use]
pub fn e4_of(qty: i64, unit_cost: i64) -> i128 {
    i128::from(qty) * i128::from(unit_cost) * 10
}

/// Round an exact e4 amount to cents, half away from zero.
#[must_use]
pub fn cents_of_e4(e4: i128) -> i64 {
    i64_saturating(div_round_half_away(e4, 10_000))
}

/// Value of `qty` thousandths at `unit_cost` cents, rounded to cents.
#[must_use]
pub fn qty_value_cents(qty: i64, unit_cost: i64) -> i64 {
    cents_of_e4(e4_of(qty, unit_cost))
}

/// Cents per unit (not per thousandth) of a total, rounded half away from zero.
/// Zero quantity gives zero.
#[must_use]
pub fn unit_cost_of(total_cents: i64, qty: i64) -> i64 {
    if qty == 0 {
        return 0;
    }
    let per_unit = div_round_half_away(
        i128::from(total_cents.unsigned_abs()) * 1000,
        i128::from(qty.unsigned_abs()),
    );
    i64_saturating(per_unit)
}

/// F05-AC-002: the shortfall of an issue that takes on-hand below zero, i.e.
/// the quantity by which the result is negative. `None` when the result is not
/// negative.
#[must_use]
pub fn shortfall(on_hand: i64, qty_out: i64) -> Option<i64> {
    let after = on_hand - qty_out;
    (after < 0).then_some(-after)
}

/// F05-BR-005: a count sets the quantity, so the movement is the difference
/// between the counted and the current quantity.
#[must_use]
pub fn count_delta(counted: i64, current: i64) -> i64 {
    counted - current
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn f05_br_002_zero_quantity_is_refused() {
        for kind in MovementKind::ALL {
            assert_eq!(check_movement_qty(kind, 0), Err(StockError::ZeroQty));
        }
    }

    #[test]
    fn f05_br_002_sign_follows_the_movement_type() {
        assert_eq!(
            check_movement_qty(MovementKind::Grn, -1000),
            Err(StockError::WrongSign)
        );
        assert_eq!(
            check_movement_qty(MovementKind::Sale, 1000),
            Err(StockError::WrongSign)
        );
        assert_eq!(check_movement_qty(MovementKind::Grn, 1000), Ok(()));
        assert_eq!(check_movement_qty(MovementKind::Sale, -1000), Ok(()));
        assert_eq!(check_movement_qty(MovementKind::CountLoss, -1), Ok(()));
        assert_eq!(check_movement_qty(MovementKind::AdjustIn, 1), Ok(()));
    }

    #[test]
    fn f05_br_002_reversal_takes_either_sign() {
        assert_eq!(check_movement_qty(MovementKind::Reversal, 1000), Ok(()));
        assert_eq!(check_movement_qty(MovementKind::Reversal, -1000), Ok(()));
    }

    #[test]
    fn f05_br_005_count_sets_quantity_and_adjustment_changes_by_delta() {
        // Counted 8 against 10 on hand: a loss of 2, the quantity becomes 8.
        assert_eq!(count_delta(8000, 10_000), -2000);
        // Already at the counted quantity: no movement.
        assert_eq!(count_delta(10_000, 10_000), 0);
    }

    #[test]
    fn f05_ac_002_shortfall_is_the_quantity_below_zero() {
        assert_eq!(shortfall(2000, 3000), Some(1000));
        assert_eq!(shortfall(2000, 2000), None);
        assert_eq!(shortfall(-1000, 2000), Some(3000));
    }

    #[test]
    fn f05_dc2_unit_cost_rounds_half_away_from_zero() {
        // 1.5 units with a total of Rs 150.02: 10001.33 cents a unit → 10001.
        assert_eq!(unit_cost_of(15002, 1500), 10001);
        assert_eq!(unit_cost_of(-30000, -3000), 10_000);
        assert_eq!(unit_cost_of(1, 3000), 0);
        assert_eq!(unit_cost_of(2, 2000), 1);
        assert_eq!(unit_cost_of(5, 0), 0);
    }

    #[test]
    fn f05_dc2_value_rounds_half_away_from_zero() {
        // 0.5 cent of exact value rounds to 1 cent; −0.5 to −1.
        assert_eq!(cents_of_e4(5000), 1);
        assert_eq!(cents_of_e4(-5000), -1);
        assert_eq!(qty_value_cents(5000, 10_000), 50_000);
    }

    #[test]
    fn f05_fr_003_policy_defaults_to_warn() {
        assert_eq!(NegativePolicy::default(), NegativePolicy::Warn);
        assert_eq!(NegativePolicy::parse("BLOCK"), Ok(NegativePolicy::Block));
        assert_eq!(
            NegativePolicy::parse("NOPE"),
            Err(StockError::UnknownPolicy)
        );
    }

    #[test]
    fn f05_fr_005_every_movement_type_round_trips() {
        for kind in MovementKind::ALL {
            assert_eq!(MovementKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(MovementKind::parse("grn"), None);
    }

    proptest! {
        #[test]
        fn f05_br_001_prop_e4_is_additive(a in -1_000_000i64..1_000_000, b in -1_000_000i64..1_000_000, cost in 0i64..10_000_000) {
            // Splitting a quantity never changes its exact cost.
            prop_assert_eq!(e4_of(a + b, cost), e4_of(a, cost) + e4_of(b, cost));
        }

        #[test]
        fn f05_dc2_prop_unit_cost_times_qty_is_close_to_total(total in 0i64..100_000_000, qty in 1i64..10_000_000) {
            // The unit cost times the quantity is within half a cent per unit of the total.
            let unit = unit_cost_of(total, qty);
            let back = i128::from(unit) * i128::from(qty) / 1000;
            let diff = (back - i128::from(total)).abs();
            prop_assert!(diff <= i128::from(qty) / 1000 + 1, "total {total} qty {qty} unit {unit}");
        }
    }
}
