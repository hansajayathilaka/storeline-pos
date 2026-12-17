//! F16-FR-024 recurring voucher templates (pure rules, integer only).
//!
//! A template is a voucher (payment or receipt) that recurs on a day of each month
//! between its start and end periods. Generation makes one draft per due month; a draft
//! is posted to the ledger, or skipped with a reason, once (F16-BR-011).

use crate::date::DateYmd;
use thiserror::Error;

/// Longest template code and name, and the payee and line description limits.
pub const CODE_MAX: usize = 12;
pub const NAME_MAX: usize = 80;
pub const PAYEE_MAX: usize = 80;
pub const LINE_DESCRIPTION_MAX: usize = 120;
/// The largest number of months one generation run looks back over.
pub const MAX_MONTHS_BACK: i64 = 120;

/// Why a template or a due period is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RecurringError {
    #[error("use 1 to 12 letters, digits, - or _")]
    Code,
    #[error("enter a name of up to 80 characters")]
    Name,
    #[error("the payee is at most 80 characters")]
    Payee,
    #[error("kind must be PAYMENT or RECEIPT")]
    Kind,
    #[error("method must be CASH or BANK_TRANSFER")]
    Method,
    #[error("a cash method needs a cash account; a bank transfer needs a bank account")]
    MethodAccount,
    #[error("the day of the month must be 1 to 28")]
    Day,
    #[error("periods are YYYY-MM")]
    Period,
    #[error("the end period cannot be before the start period")]
    EndBeforeStart,
    #[error("add at least one line")]
    NoLines,
    #[error("each line needs an amount above zero")]
    Amount,
    #[error("a line description is at most 120 characters")]
    Description,
}

/// The fields of a template that the rules check (ids are checked by the service).
#[derive(Debug, Clone, Copy)]
pub struct TemplateFacts<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
    pub method: &'a str,
    pub has_cash_account: bool,
    pub has_bank_account: bool,
    pub payee: Option<&'a str>,
    pub day_of_month: i64,
    pub start_period: &'a str,
    pub end_period: Option<&'a str>,
    /// `(amount, description)` of each line, in order.
    pub lines: &'a [(i64, Option<&'a str>)],
}

/// A `YYYY-MM` period as (year, month).
#[must_use]
pub fn parse_period(s: &str) -> Option<(i32, u8)> {
    let b = s.as_bytes();
    if b.len() != 7 || b[4] != b'-' {
        return None;
    }
    if !b[..4].iter().all(u8::is_ascii_digit) || !b[5..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let year: i32 = s[..4].parse().ok()?;
    let month: u8 = s[5..].parse().ok()?;
    (1..=12).contains(&month).then_some((year, month))
}

/// The text of a `(year, month)` period.
#[must_use]
pub fn period_text(year: i32, month: u8) -> String {
    format!("{year:04}-{month:02}")
}

/// Checks a template before it is stored (F16-FR-024).
///
/// # Errors
/// The first rule the template breaks.
pub fn validate_template(t: &TemplateFacts<'_>) -> Result<(), RecurringError> {
    let code_ok = !t.code.is_empty()
        && t.code.len() <= CODE_MAX
        && t.code
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !code_ok {
        return Err(RecurringError::Code);
    }
    let name = t.name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(RecurringError::Name);
    }
    if t.payee
        .is_some_and(|p| p.trim().chars().count() > PAYEE_MAX)
    {
        return Err(RecurringError::Payee);
    }
    if !matches!(t.kind, "PAYMENT" | "RECEIPT") {
        return Err(RecurringError::Kind);
    }
    match t.method {
        "CASH" if t.has_cash_account && !t.has_bank_account => {}
        "BANK_TRANSFER" if t.has_bank_account && !t.has_cash_account => {}
        "CASH" | "BANK_TRANSFER" => return Err(RecurringError::MethodAccount),
        _ => return Err(RecurringError::Method),
    }
    if !(1..=28).contains(&t.day_of_month) {
        return Err(RecurringError::Day);
    }
    let start = parse_period(t.start_period).ok_or(RecurringError::Period)?;
    if let Some(end) = t.end_period {
        let end = parse_period(end).ok_or(RecurringError::Period)?;
        if end < start {
            return Err(RecurringError::EndBeforeStart);
        }
    }
    if t.lines.is_empty() {
        return Err(RecurringError::NoLines);
    }
    for (amount, description) in t.lines {
        if *amount <= 0 {
            return Err(RecurringError::Amount);
        }
        if description.is_some_and(|d| d.trim().chars().count() > LINE_DESCRIPTION_MAX) {
            return Err(RecurringError::Description);
        }
    }
    Ok(())
}

/// The due periods of a template up to `as_of` (F16-BR-011): one `(period, due date)` per
/// month from the start period to the end period (or to `as_of`'s month), whose due date
/// (the day of that month) is on or before `as_of`. At most [`MAX_MONTHS_BACK`] months are
/// returned, the most recent ones.
#[must_use]
pub fn due_periods(
    start: (i32, u8),
    end: Option<(i32, u8)>,
    day_of_month: u8,
    as_of: DateYmd,
) -> Vec<(String, String)> {
    let (as_year, as_month) = as_of.month_key();
    let as_index = i64::from(as_year) * 12 + i64::from(as_month) - 1;
    let start_index = i64::from(start.0) * 12 + i64::from(start.1) - 1;
    let mut last_index = as_index;
    if let Some((ey, em)) = end {
        last_index = last_index.min(i64::from(ey) * 12 + i64::from(em) - 1);
    }
    let first_index = start_index.max(last_index - (MAX_MONTHS_BACK - 1));
    let mut out = Vec::new();
    let mut index = first_index;
    while index <= last_index {
        let year = i32::try_from(index.div_euclid(12)).unwrap_or(i32::MAX);
        let month = u8::try_from(index.rem_euclid(12) + 1).unwrap_or(1);
        let due = format!("{year:04}-{month:02}-{day_of_month:02}");
        if due.as_str() <= as_of.format().as_str() {
            out.push((period_text(year, month), due));
        }
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ymd(s: &str) -> DateYmd {
        DateYmd::parse(s).unwrap()
    }

    fn facts<'a>(lines: &'a [(i64, Option<&'a str>)]) -> TemplateFacts<'a> {
        TemplateFacts {
            code: "RENT",
            name: "Shop rent",
            kind: "PAYMENT",
            method: "BANK_TRANSFER",
            has_cash_account: false,
            has_bank_account: true,
            payee: Some("Landlord"),
            day_of_month: 5,
            start_period: "2026-01",
            end_period: None,
            lines,
        }
    }

    /// F16-FR-024: a well-formed rent template passes.
    #[test]
    fn f16_fr_024_a_valid_template_passes() {
        let lines = [(2_500_000, Some("Monthly rent"))];
        assert_eq!(validate_template(&facts(&lines)), Ok(()));
    }

    /// F16-FR-024: each rule refuses its own fault and no other.
    #[test]
    fn f16_fr_024_each_rule_refuses_its_fault() {
        let lines = [(100, None)];
        let f = |edit: fn(&mut TemplateFacts<'_>)| {
            let mut t = facts(&lines);
            edit(&mut t);
            validate_template(&t)
        };
        assert_eq!(f(|t| t.code = "rent 1"), Err(RecurringError::Code));
        assert_eq!(f(|t| t.name = "  "), Err(RecurringError::Name));
        assert_eq!(f(|t| t.kind = "JOURNAL"), Err(RecurringError::Kind));
        assert_eq!(f(|t| t.method = "CHEQUE"), Err(RecurringError::Method));
        assert_eq!(
            f(|t| t.has_cash_account = true),
            Err(RecurringError::MethodAccount)
        );
        assert_eq!(f(|t| t.day_of_month = 29), Err(RecurringError::Day));
        assert_eq!(
            f(|t| t.start_period = "2026-13"),
            Err(RecurringError::Period)
        );
        assert_eq!(
            f(|t| t.end_period = Some("2025-12")),
            Err(RecurringError::EndBeforeStart)
        );
        let none: [(i64, Option<&str>); 0] = [];
        let mut t = facts(&none);
        assert_eq!(validate_template(&t), Err(RecurringError::NoLines));
        t = facts(&[(0, None)]);
        assert_eq!(validate_template(&t), Err(RecurringError::Amount));
    }

    /// F16-BR-011: monthly due periods run from the start month, and a month is due only
    /// once its due day has passed.
    #[test]
    fn f16_br_011_due_periods_wait_for_the_due_day() {
        let due = due_periods((2026, 1), None, 5, ymd("2026-03-04"));
        let periods: Vec<&str> = due.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(periods, vec!["2026-01", "2026-02"]);
        let due = due_periods((2026, 1), None, 5, ymd("2026-03-05"));
        assert_eq!(
            due.last().unwrap(),
            &("2026-03".to_string(), "2026-03-05".to_string())
        );
    }

    /// F16-BR-011: an end period stops generation; a start period after `as_of` yields none.
    #[test]
    fn f16_br_011_end_period_stops_and_future_start_yields_nothing() {
        let due = due_periods((2026, 1), Some((2026, 2)), 1, ymd("2026-12-17"));
        assert_eq!(due.len(), 2);
        assert!(due_periods((2027, 1), None, 1, ymd("2026-12-17")).is_empty());
    }

    /// F16-BR-011: a long-running template is capped at the look-back window.
    #[test]
    fn f16_br_011_look_back_is_capped() {
        let due = due_periods((1990, 1), None, 1, ymd("2026-12-17"));
        assert_eq!(due.len() as i64, MAX_MONTHS_BACK);
        assert_eq!(due.last().unwrap().0, "2026-12");
    }

    #[test]
    fn f16_fr_024_period_text_round_trips() {
        assert_eq!(parse_period("2026-07"), Some((2026, 7)));
        assert_eq!(parse_period("2026-7"), None);
        assert_eq!(parse_period("2026-00"), None);
        assert_eq!(period_text(2026, 7), "2026-07");
    }
}
