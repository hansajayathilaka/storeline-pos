use thiserror::Error;

/// Percentage in basis points (`1 % = 100`). `12.5 %` is `1250`.
///
/// Integer-backed per data-conventions §1; never floating point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pct(pub i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PctError {
    #[error("discount must be between 0% and 100% (0..=10000 basis points)")]
    DiscountOutOfRange,
}

impl Pct {
    pub const ZERO: Self = Self(0);

    pub const fn from_bp(bp: i32) -> Self {
        Self(bp)
    }

    pub const fn bp(self) -> i32 {
        self.0
    }

    pub const fn from_percent(percent: i32) -> Self {
        Self(percent * 100)
    }

    pub const fn percent_trunc(self) -> i32 {
        self.0 / 100
    }

    /// A discount must lie in `0..=10000` basis points (0 % to 100 %). Used by
    /// `pricing::unit_cost` and `line_math::net_unit_price` so a discount above
    /// 100 % is rejected instead of silently flooring the cost at zero.
    pub fn validate_discount(self) -> Result<Self, PctError> {
        if (0..=10_000).contains(&self.0) {
            Ok(self)
        } else {
            Err(PctError::DiscountOutOfRange)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_to_basis_points() {
        assert_eq!(Pct::from_percent(12).bp(), 1200);
        assert_eq!(Pct::from_percent(35).bp(), 3500);
        assert_eq!(Pct::from_bp(1250).percent_trunc(), 12);
    }

    #[test]
    fn discount_bp_must_be_within_0_to_10000() {
        assert!(Pct::from_bp(0).validate_discount().is_ok());
        assert!(Pct::from_bp(10000).validate_discount().is_ok());
        assert_eq!(
            Pct::from_bp(10001).validate_discount(),
            Err(PctError::DiscountOutOfRange)
        );
        assert_eq!(
            Pct::from_bp(-1).validate_discount(),
            Err(PctError::DiscountOutOfRange)
        );
    }
}
