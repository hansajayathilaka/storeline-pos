//! F02-FR-002 number series: prefix, next number, padding, yearly reset.
//! Numbers are allocated inside the posting transaction ([`allocate_number`]),
//! so there are no gaps and no duplicates (data-conventions §3).

use crate::app::{App, Diff};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{SeriesRow, Tx};
use sl_contract::dto::{Empty, NumberSeries, NumberSeriesListResponse, NumberSeriesUpdateRequest};
use sl_contract::permissions::{SETTINGS_EDIT, SETTINGS_VIEW};
use sl_domain::numbering::{ResetPolicy, SeriesFormat, next_for_year, validate_new_next};

fn format_of(row: &SeriesRow) -> SeriesFormat {
    SeriesFormat {
        prefix: row.prefix.clone(),
        padding: usize::try_from(row.padding).unwrap_or(6),
        // A yearly series always embeds the year, so numbers never repeat.
        year_token: row.yearly_reset,
    }
}

fn policy(row: &SeriesRow) -> ResetPolicy {
    if row.yearly_reset {
        ResetPolicy::Yearly
    } else {
        ResetPolicy::Never
    }
}

/// Numbers are handed out in order without gaps, so the last one used is
/// `next_number - 1` (0 = none yet).
fn last_used(row: &SeriesRow) -> i64 {
    row.next_number - 1
}

fn to_dto(row: &SeriesRow, year: i32) -> NumberSeries {
    let (next, _) = next_for_year(row.next_number, policy(row), row.last_reset_year, year);
    NumberSeries {
        doc_type: row.code.clone(),
        prefix: row.prefix.clone(),
        next_number: row.next_number,
        padding: row.padding,
        yearly_reset: row.yearly_reset,
        last_used: last_used(row),
        preview: format_of(row).format(next, year),
        row_version: row.row_version,
    }
}

/// Allocate the next number of a series inside the caller's transaction.
pub fn allocate_number(tx: &dyn Tx, code: &str, year: i32) -> AppResult<String> {
    let mut row = tx
        .series()
        .get(code)?
        .ok_or_else(|| AppError::internal(format!("number series {code} is missing")))?;
    let (next, reset_year) =
        next_for_year(row.next_number, policy(&row), row.last_reset_year, year);
    let number = format_of(&row).format(next, year);
    row.next_number = next + 1;
    row.last_reset_year = reset_year;
    tx.series().save(&row)?;
    Ok(number)
}

impl App {
    pub fn number_series_list(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<NumberSeriesListResponse> {
        self.authorize(ctx, Some(SETTINGS_VIEW))?;
        let year = self.clock.now().colombo_year();
        self.read(|tx| {
            Ok(NumberSeriesListResponse {
                series: tx
                    .series()
                    .list()?
                    .iter()
                    .map(|r| to_dto(r, year))
                    .collect(),
            })
        })
    }

    /// F02-AC-002: the next number may only be set above the last one used.
    pub fn number_series_update(
        &self,
        ctx: &Ctx,
        req: NumberSeriesUpdateRequest,
    ) -> AppResult<NumberSeries> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let prefix = req.prefix.trim().to_string();
        if prefix.chars().count() > 10 || prefix.chars().any(char::is_whitespace) {
            return Err(AppError::invalid(
                "prefix",
                "INVALID_PREFIX",
                "Prefix: up to 10 characters, no spaces",
            ));
        }
        if !(1..=10).contains(&req.padding) {
            return Err(AppError::invalid(
                "padding",
                "OUT_OF_RANGE",
                "Padding must be 1 to 10 digits",
            ));
        }
        let year = self.clock.now().colombo_year();
        self.write(|tx| {
            let code = req.doc_type.trim().to_uppercase();
            let before = tx
                .series()
                .get(&code)?
                .ok_or_else(|| AppError::not_found(format!("Number series {code} not found")))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("number series"));
            }
            if req.next_number != before.next_number {
                validate_new_next(req.next_number, last_used(&before)).map_err(|e| {
                    AppError::invalid("next_number", "BELOW_LAST_USED", e.to_string())
                })?;
            }
            let mut after = before.clone();
            after.prefix = prefix.clone();
            after.padding = req.padding;
            after.next_number = req.next_number;
            if req.yearly_reset != before.yearly_reset {
                after.yearly_reset = req.yearly_reset;
                after.last_reset_year = req.yearly_reset.then_some(year);
            }
            let mut diff = Diff::default();
            diff.field("prefix", &before.prefix, &after.prefix);
            diff.field("padding", &before.padding, &after.padding);
            diff.field("next_number", &before.next_number, &after.next_number);
            diff.field("yearly_reset", &before.yearly_reset, &after.yearly_reset);
            if !diff.is_empty() {
                tx.series().save(&after)?;
                let mut rec =
                    self.audit_record(ctx, actor.user_id, "number_series.updated", "number_series");
                rec.entity_code = Some(code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            let saved = tx
                .series()
                .get(&code)?
                .ok_or_else(|| AppError::internal("series vanished"))?;
            Ok(to_dto(&saved, year))
        })
    }
}
