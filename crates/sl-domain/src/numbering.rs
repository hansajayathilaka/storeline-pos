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
    /// Whether the series embeds the year (`{YYYY}`) between the prefix and the
    /// number, so a yearly reset cannot collide with a previous year's numbers.
    pub year_token: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NumberingError {
    #[error("the next number cannot be set lower than the last number used ({last_used})")]
    BelowLastUsed { last_used: i64 },
    #[error("a yearly-reset number series must include the year token {{YYYY}}")]
    YearlyRequiresYearToken,
}

impl SeriesFormat {
    /// `INV-` + `42` padded to 6 → `INV-000042`. With `year_token`, `INV-2026-000042`.
    pub fn format(&self, n: i64, year: i32) -> String {
        if self.year_token {
            format!(
                "{}{}-{:0width$}",
                self.prefix,
                year,
                n,
                width = self.padding
            )
        } else {
            format!("{}{:0width$}", self.prefix, n, width = self.padding)
        }
    }
}

/// F02-FR-002: a yearly-reset series must embed the year, otherwise two different
/// years can emit the same document number (data-conventions §3 "no duplicates").
pub fn validate_reset_policy(reset: ResetPolicy, year_token: bool) -> Result<(), NumberingError> {
    if reset == ResetPolicy::Yearly && !year_token {
        Err(NumberingError::YearlyRequiresYearToken)
    } else {
        Ok(())
    }
}

/// Compute the next number to allocate, restarting at 1 on a year change when
/// the series resets yearly (F02-FR-002). Returns `(next_number, last_reset_year)`.
///
/// `last_reset_year = None` (a freshly migrated series whose owner set a starting
/// number) is *not* reset: the starting number is preserved and the current year is
/// recorded, so the reset only happens on a subsequent year change.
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
                match last_reset_year {
                    None => (current_next, Some(year)),
                    Some(_) => (1, Some(year)),
                }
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
    fn f02_fr_002_yearly_none_does_not_reset_owner_starting_number() {
        // Fresh series with an owner-set starting number: preserve it, record the year.
        assert_eq!(
            next_for_year(5000, ResetPolicy::Yearly, None, 2026),
            (5000, Some(2026))
        );
        // The recorded year then drives a real reset the following year.
        assert_eq!(
            next_for_year(42, ResetPolicy::Yearly, Some(2026), 2027),
            (1, Some(2027))
        );
    }

    #[test]
    fn f02_fr_002_yearly_requires_year_token() {
        assert_eq!(
            validate_reset_policy(ResetPolicy::Yearly, false),
            Err(NumberingError::YearlyRequiresYearToken)
        );
        assert_eq!(validate_reset_policy(ResetPolicy::Yearly, true), Ok(()));
        assert_eq!(validate_reset_policy(ResetPolicy::Never, false), Ok(()));
        assert_eq!(validate_reset_policy(ResetPolicy::Never, true), Ok(()));
    }

    #[test]
    fn format_pads_to_width() {
        let f = SeriesFormat {
            prefix: "INV-".to_string(),
            padding: 6,
            year_token: false,
        };
        assert_eq!(f.format(1, 2026), "INV-000001");
        assert_eq!(f.format(230, 2026), "INV-000230");
        assert_eq!(f.format(1000000, 2026), "INV-1000000");
    }

    #[test]
    fn format_with_year_token_embeds_year() {
        let f = SeriesFormat {
            prefix: "INV-".to_string(),
            padding: 6,
            year_token: true,
        };
        assert_eq!(f.format(1, 2026), "INV-2026-000001");
        assert_eq!(f.format(230, 2026), "INV-2026-000230");
        // Yearly reset reuses the sequential number but the year keeps it unique.
        assert_ne!(f.format(1, 2026), f.format(1, 2027));
    }
}
