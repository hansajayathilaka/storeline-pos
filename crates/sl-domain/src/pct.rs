/// Percentage in basis points (`1 % = 100`). `12.5 %` is `1250`.
///
/// Integer-backed per data-conventions §1; never floating point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pct(pub i32);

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
}
