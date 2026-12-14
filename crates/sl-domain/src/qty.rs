use thiserror::Error;

/// Quantity in thousandths (3 decimal places). A value of `1500` is `1.500`.
///
/// There is no floating point anywhere; the caller only ever sees integers and
/// decides how many trailing decimals to display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Qty(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum QtyError {
    #[error("decimal quantity is not allowed for a whole-number unit")]
    DecimalQtyForWholeUnit,
}

impl Qty {
    pub const ZERO: Self = Self(0);

    pub const fn from_thousandths(thousandths: i64) -> Self {
        Self(thousandths)
    }

    pub const fn thousandths(self) -> i64 {
        self.0
    }

    /// Whole units have no fractional thousandths (e.g. `1.000`, `2.000`).
    pub const fn is_whole(self) -> bool {
        self.0 % 1000 == 0
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }

    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(Self)
    }

    /// F04-FR-003: a decimal quantity is only accepted when the item's unit of
    /// measure allows decimals (litres, metres, kilograms), never for pieces.
    pub fn check_unit(self, unit_allows_decimal: bool) -> Result<Self, QtyError> {
        if !unit_allows_decimal && !self.is_whole() {
            Err(QtyError::DecimalQtyForWholeUnit)
        } else {
            Ok(self)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f04_fr_003_decimal_qty_refused_for_whole_unit() {
        assert_eq!(
            Qty::from_thousandths(1500).check_unit(false),
            Err(QtyError::DecimalQtyForWholeUnit)
        );
        assert_eq!(
            Qty::from_thousandths(1000).check_unit(false),
            Ok(Qty::from_thousandths(1000))
        );
        assert_eq!(
            Qty::from_thousandths(1500).check_unit(true),
            Ok(Qty::from_thousandths(1500))
        );
        assert_eq!(
            Qty::from_thousandths(0).check_unit(false).unwrap(),
            Qty::ZERO
        );
    }

    #[test]
    fn whole_unit_detection() {
        assert!(Qty::from_thousandths(1000).is_whole());
        assert!(Qty::from_thousandths(2000).is_whole());
        assert!(!Qty::from_thousandths(1500).is_whole());
        assert!(!Qty::from_thousandths(1).is_whole());
    }
}
