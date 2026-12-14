use thiserror::Error;

/// Whether a number series restarts at 1 each year (F02-FR-002, data-conventions §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetPolicy {
    Never,
    Yearly,
}

/// The formatting rules of one document number series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesFormat {
    pub prefix: String,
    pub padding: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NumberingError {
    #[error("the next number cannot be set lower than the last number used ({last_used})")]
    BelowLastUsed { last_used: i64 },
}

impl SeriesFormat {
    /// `INV-` + `42` padded to 6 → `INV-000042`.
    pub fn format(&self, n: i64) -> String {
        format!("{}{:0width$}", self.prefix, n, width = self.padding)
    }
}

/// Compute the next number to allocate, restarting at 1 on a year change when
/// the series resets yearly (F02-FR-002). Returns `(next_number, last_reset_year)`.
pub fn next_for_year(
    current_next: i64,
    reset: ResetPolicy,
    last_reset_year: Option<i32>,
    year: i32,
) -> (i64, Option<i32>) {
    match reset {
        ResetPolicy::Never => (current_next, last_reset_year),
        ResetPolicy::Yearly => {
            if last_reset_year == Some(year) {
                (current_next, last_reset_year)
            } else {
                (1, Some(year))
            }
        }
    }
}

/// F02-AC-002: the next number may only be raised above the last number used.
pub fn validate_new_next(new_next: i64, last_used: i64) -> Result<(), NumberingError> {
    if new_next <= last_used {
        Err(NumberingError::BelowLastUsed { last_used })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f02_ac_002_number_series_below_last_used_refused() {
        assert_eq!(
            validate_new_next(5, 6),
            Err(NumberingError::BelowLastUsed { last_used: 6 })
        );
        assert_eq!(
            validate_new_next(6, 6),
            Err(NumberingError::BelowLastUsed { last_used: 6 })
        );
        assert_eq!(validate_new_next(7, 6), Ok(()));
    }

    #[test]
    fn f02_fr_002_yearly_reset_restarts_at_1() {
        // A new year restarts the series at 1 and records the new year.
        assert_eq!(
            next_for_year(42, ResetPolicy::Yearly, Some(2025), 2026),
            (1, Some(2026))
        );
        // Same year keeps counting.
        assert_eq!(
            next_for_year(42, ResetPolicy::Yearly, Some(2026), 2026),
            (42, Some(2026))
        );
        // Never-reset series ignores the year.
        assert_eq!(
            next_for_year(42, ResetPolicy::Never, Some(2025), 2026),
            (42, Some(2025))
        );
    }

    #[test]
    fn format_pads_to_width() {
        let f = SeriesFormat {
            prefix: "INV-".to_string(),
            padding: 6,
        };
        assert_eq!(f.format(1), "INV-000001");
        assert_eq!(f.format(230), "INV-000230");
        assert_eq!(f.format(1000000), "INV-1000000");
    }
}
