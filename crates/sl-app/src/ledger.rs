//! F16 posting engine: writes one balanced journal entry inside the caller's
//! transaction (CLAUDE.md rule 2, F16-FR-010).
//!
//! Document services (sales, GRN, payments, …) call [`post_entry`] from their
//! own write transaction, so the stock, sub-ledger, number-series and GL
//! changes commit together or not at all. Nothing here opens a transaction.
//!
//! Order of work inside [`post_entry`]: resolve the lines (posting-map lookup
//! for event keys), check the accounts, check the balance (F16-BR-001), find or
//! create the period for the business date (F16-BR-005), refuse a closed period
//! (F16-FR-011), then allocate the JE/JV number and write the rows. Every
//! refusal happens before the first write, so a refused posting leaves nothing
//! behind.

use crate::error::{AppError, AppResult};
use crate::number_series::allocate_number;
use crate::ports::{EntryRow, FiscalYearRow, LineRow, NewEntry, NewLine, NewPeriod, PeriodRow, Tx};
use serde_json::json;
use sl_contract::ErrorCode;
use sl_domain::date::DateYmd;
use sl_domain::gl::{self, Amounts, GlError};
use sl_domain::money::Money;

/// The account of one posting line: a known account, or an event key that the
/// posting map resolves (with an optional qualifier, F16-FR-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineAccount {
    Id(i64),
    Event {
        key: String,
        qualifier: Option<String>,
    },
}

/// One line of a posting before it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostLine {
    pub account: LineAccount,
    pub debit: Money,
    pub credit: Money,
    pub description: Option<String>,
    /// `(party_type, party_id)`: `CUSTOMER`, `SUPPLIER` or `MECHANIC`.
    pub party: Option<(String, i64)>,
}

impl PostLine {
    #[must_use]
    pub fn debit(account: LineAccount, amount: Money) -> Self {
        Self {
            account,
            debit: amount,
            credit: Money::ZERO,
            description: None,
            party: None,
        }
    }

    #[must_use]
    pub fn credit(account: LineAccount, amount: Money) -> Self {
        Self {
            account,
            debit: Money::ZERO,
            credit: amount,
            description: None,
            party: None,
        }
    }

    #[must_use]
    pub fn described(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }
}

/// A balanced entry to write. `number_series` is `JE` (automatic) or `JV`
/// (manual).
#[derive(Debug, Clone)]
pub struct PostEntry {
    pub number_series: &'static str,
    pub business_date: DateYmd,
    pub narration: String,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub reversal_of_id: Option<i64>,
    pub lines: Vec<PostLine>,
    pub user_id: i64,
    /// ISO-8601 UTC timestamp for `created_at`.
    pub at: String,
}

/// What was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posted {
    pub entry_id: i64,
    pub number: String,
    pub period_id: i64,
    pub total: Money,
}

/// Map a domain rule failure to a field-level validation error.
pub(crate) fn gl_error(e: GlError) -> AppError {
    let field = match e {
        GlError::InvalidCode => "code",
        GlError::InvalidName => "name",
        GlError::InvalidSubType => "sub_type",
        GlError::ControlAccount | GlError::InactiveAccount | GlError::ManualNotAllowed => {
            "account_id"
        }
        GlError::TooFewLines | GlError::InvalidLine | GlError::Unbalanced { .. } => "lines",
        GlError::Overflow => "amount",
        GlError::InvalidStartMonth => "gl.fiscal_year_start_month",
    };
    AppError::invalid(field, "GL_RULE", e.to_string())
}

/// Parse a `YYYY-MM-DD` request field.
pub(crate) fn parse_date(field: &str, value: &str) -> AppResult<DateYmd> {
    DateYmd::parse(value.trim())
        .map_err(|e| AppError::invalid(field, "INVALID_DATE", e.to_string()))
}

/// `gl.fiscal_year_start_month` (default April, F02 catalogue).
pub(crate) fn fiscal_start_month(tx: &dyn Tx) -> AppResult<u8> {
    let overrides = tx.settings().overrides()?;
    let values = crate::settings::current_values(&overrides);
    let month = values
        .get("gl.fiscal_year_start_month")
        .and_then(serde_json::Value::as_i64)
        .and_then(|m| u8::try_from(m).ok())
        .unwrap_or(4);
    Ok(month)
}

/// Automatic narration: `Invoice INV-000123 – Cash` (F16-FR-010).
#[must_use]
pub fn auto_narration(doc_label: &str, doc_number: &str, counterparty: Option<&str>) -> String {
    match counterparty.map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) => format!("{doc_label} {doc_number} – {c}"),
        None => format!("{doc_label} {doc_number}"),
    }
}

/// Make sure the fiscal year that starts in `start_year` exists, with its twelve
/// monthly periods (F16-FR-040). An existing year is returned unchanged; a
/// year that overlaps a different existing one is refused.
pub(crate) fn ensure_fiscal_year(
    tx: &dyn Tx,
    start_year: i32,
    start_month: u8,
    at: &str,
    by: i64,
) -> AppResult<(FiscalYearRow, bool)> {
    let (start, end) = gl::fiscal_year_bounds(start_year, start_month).map_err(gl_error)?;
    if let Some(existing) = tx.gl().fiscal_year_for_date(&start.format())? {
        if existing.start_date != start.format() {
            return Err(AppError::conflict(format!(
                "The fiscal year overlaps {}",
                existing.name
            )));
        }
        return Ok((existing, false));
    }
    let name = gl::fiscal_year_name(start_year, start_month);
    let id = tx
        .gl()
        .insert_fiscal_year(&name, &start.format(), &end.format(), at, by)?;
    for index in 0..12u8 {
        let (ps, pe) = gl::period_bounds(start_year, start_month, index).map_err(gl_error)?;
        tx.gl().insert_period(
            &NewPeriod {
                fiscal_year_id: id,
                period_no: i64::from(index) + 1,
                start_date: &ps.format(),
                end_date: &pe.format(),
            },
            at,
            by,
        )?;
    }
    Ok((
        FiscalYearRow {
            id,
            name,
            start_date: start.format(),
            end_date: end.format(),
            status: "OPEN".to_string(),
        },
        true,
    ))
}

/// The period of a business date, created with its fiscal year when needed.
/// Does not check whether it is open.
pub(crate) fn period_for_date(
    tx: &dyn Tx,
    date: DateYmd,
    at: &str,
    by: i64,
) -> AppResult<PeriodRow> {
    if let Some(p) = tx.gl().period_for_date(&date.format())? {
        return Ok(p);
    }
    let start_month = fiscal_start_month(tx)?;
    let start_year = gl::fiscal_year_start_year(date, start_month).map_err(gl_error)?;
    ensure_fiscal_year(tx, start_year, start_month, at, by)?;
    tx.gl()
        .period_for_date(&date.format())?
        .ok_or_else(|| AppError::internal("the period of a date was not created"))
}

/// Refuse a closed period (F16-FR-011, F16-AC-002) with `PERIOD_CLOSED`.
pub(crate) fn require_open(period: &PeriodRow) -> AppResult<()> {
    if period.status == "OPEN" {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::PeriodClosed,
            format!(
                "Period {} is closed; post into an open period or ask the Owner to re-open it",
                period.period_no
            ),
        )
        .with_details(json!({ "period_id": period.id, "status": period.status })))
    }
}

/// The closing-entry window: the last period of a fiscal year that is not locked.
fn require_closing_window(tx: &dyn Tx, period: &PeriodRow) -> AppResult<()> {
    let year = tx
        .gl()
        .fiscal_years()?
        .into_iter()
        .find(|fy| fy.id == period.fiscal_year_id)
        .ok_or_else(|| AppError::internal("the fiscal year of a period is missing"))?;
    if period.period_no != 12 || year.status != "OPEN" {
        return Err(AppError::new(
            ErrorCode::PeriodClosed,
            "The year-end closing entry belongs to the last period of an open fiscal year",
        )
        .with_details(json!({ "period_id": period.id, "status": period.status })));
    }
    Ok(())
}

/// Resolve an event key through the posting map: the qualified mapping first,
/// then the unqualified one.
fn resolve_event(tx: &dyn Tx, key: &str, qualifier: Option<&str>) -> AppResult<i64> {
    if gl::posting_key(key).is_none() {
        return Err(AppError::internal(format!("unknown posting key {key}")));
    }
    if let Some(q) = qualifier
        && let Some(id) = tx.gl().posting_account(key, Some(q))?
    {
        return Ok(id);
    }
    tx.gl().posting_account(key, None)?.ok_or_else(|| {
        AppError::conflict(format!("Posting key {key} is not mapped to an account"))
            .with_details(json!({ "reason": "POSTING_KEY_UNMAPPED", "key": key }))
    })
}

/// Write one balanced journal entry. See the module note for the order of work.
pub fn post_entry(tx: &dyn Tx, input: &PostEntry) -> AppResult<Posted> {
    post_entry_inner(tx, input, false)
}

/// The year-end closing entry (F16-FR-042): the one posting allowed into a closed
/// period, and only into the last period of a fiscal year that is still OPEN (the
/// periods have closed, the year is not yet locked). The database enforces the same
/// window (migration 0034).
pub(crate) fn post_year_close_entry(tx: &dyn Tx, input: &PostEntry) -> AppResult<Posted> {
    if input.source_type != "YEAR_CLOSE" {
        return Err(AppError::internal(
            "post_year_close_entry needs a YEAR_CLOSE entry",
        ));
    }
    post_entry_inner(tx, input, true)
}

fn post_entry_inner(tx: &dyn Tx, input: &PostEntry, closing: bool) -> AppResult<Posted> {
    // 1. Resolve the accounts (event keys through the posting map).
    let mut resolved: Vec<(i64, &PostLine)> = Vec::with_capacity(input.lines.len());
    for line in &input.lines {
        let account_id = match &line.account {
            LineAccount::Id(id) => *id,
            LineAccount::Event { key, qualifier } => resolve_event(tx, key, qualifier.as_deref())?,
        };
        resolved.push((account_id, line));
    }

    // 2. Check every account exists and is active; check the party reference.
    for (account_id, _) in &resolved {
        let account = tx
            .gl()
            .account(*account_id)?
            .ok_or_else(|| AppError::not_found("Posting account not found"))?;
        if !account.is_active {
            return Err(AppError::conflict(format!(
                "Account {} is inactive",
                account.code
            )));
        }
    }
    for (_, line) in &resolved {
        if let Some((kind, _)) = &line.party
            && !matches!(kind.as_str(), "CUSTOMER" | "SUPPLIER" | "MECHANIC")
        {
            return Err(AppError::invalid(
                "party_type",
                "INVALID_PARTY",
                "Party must be a customer, supplier or mechanic",
            ));
        }
    }

    // 3. Balance (F16-BR-001).
    let amounts: Vec<Amounts> = input
        .lines
        .iter()
        .map(|l| Amounts {
            debit: l.debit,
            credit: l.credit,
        })
        .collect();
    let total = gl::check_balanced(&amounts).map_err(gl_error)?;

    // 4. Period (F16-BR-005) and refusal of a closed period (F16-FR-011).
    let period = period_for_date(tx, input.business_date, &input.at, input.user_id)?;
    if closing {
        require_closing_window(tx, &period)?;
    } else {
        require_open(&period)?;
    }

    // 5. Write: number first, then header and lines.
    let number = allocate_number(
        tx,
        input.number_series,
        input.business_date.to_time().year(),
    )?;
    let entry_id = tx.gl().insert_entry(&NewEntry {
        number: &number,
        business_date: &input.business_date.format(),
        period_id: period.id,
        source_type: &input.source_type,
        source_id: input.source_id,
        narration: &input.narration,
        reversal_of_id: input.reversal_of_id,
        created_by: input.user_id,
        created_at: &input.at,
    })?;
    for (index, (account_id, line)) in resolved.iter().enumerate() {
        let party = line.party.as_ref().map(|(kind, id)| (kind.as_str(), *id));
        tx.gl().insert_line(&NewLine {
            entry_id,
            line_no: i64::try_from(index + 1).map_err(|_| AppError::internal("too many lines"))?,
            account_id: *account_id,
            debit: line.debit.cents(),
            credit: line.credit.cents(),
            description: line.description.as_deref(),
            party,
        })?;
    }
    Ok(Posted {
        entry_id,
        number,
        period_id: period.id,
        total,
    })
}

/// Reverse a posted entry: a new entry with the sides swapped, dated on
/// `business_date` (which must fall in an open period), and the original is
/// marked REVERSED (F16-BR-003). A reversal cannot itself be reversed.
pub fn reverse_entry(
    tx: &dyn Tx,
    original: &EntryRow,
    business_date: DateYmd,
    reason: &str,
    user_id: i64,
    at: &str,
) -> AppResult<Posted> {
    let posted_lines = reversed_lines(tx, original)?;
    post_reversal(
        tx,
        original,
        business_date,
        reason,
        user_id,
        at,
        posted_lines,
    )
}

/// The lines that undo `original`: each debit becomes a credit and each credit a
/// debit, with the same account, description and party. Callers that must change
/// an amount (F13-FR-012 reversal of a GRN) edit these lines before posting.
pub(crate) fn reversed_lines(tx: &dyn Tx, original: &EntryRow) -> AppResult<Vec<PostLine>> {
    if original.status != "POSTED" {
        return Err(AppError::conflict(format!(
            "Entry {} is already reversed",
            original.number
        )));
    }
    if original.reversal_of_id.is_some() {
        return Err(AppError::conflict(format!(
            "Entry {} is a reversal and cannot be reversed",
            original.number
        )));
    }
    let lines: Vec<LineRow> = tx.gl().entry_lines(original.id)?;
    Ok(lines
        .iter()
        .map(|l| PostLine {
            account: LineAccount::Id(l.account_id),
            debit: Money(l.credit),
            credit: Money(l.debit),
            description: l.description.clone(),
            party: match (&l.party_type, l.party_id) {
                (Some(t), Some(id)) => Some((t.clone(), id)),
                _ => None,
            },
        })
        .collect())
}

/// Post the reversal entry of `original` with `posted_lines` and mark the original
/// REVERSED (F16-BR-003). The caller has checked the lines balance.
pub(crate) fn post_reversal(
    tx: &dyn Tx,
    original: &EntryRow,
    business_date: DateYmd,
    reason: &str,
    user_id: i64,
    at: &str,
    posted_lines: Vec<PostLine>,
) -> AppResult<Posted> {
    let series = if original.number.starts_with("JV-") {
        "JV"
    } else {
        "JE"
    };
    let posted = post_entry(
        tx,
        &PostEntry {
            number_series: series,
            business_date,
            narration: format!("Reversal of {} – {}", original.number, reason.trim()),
            source_type: "REVERSAL".to_string(),
            source_id: Some(original.id),
            reversal_of_id: Some(original.id),
            lines: posted_lines,
            user_id,
            at: at.to_string(),
        },
    )?;
    tx.gl().mark_entry_reversed(original.id)?;
    Ok(posted)
}
