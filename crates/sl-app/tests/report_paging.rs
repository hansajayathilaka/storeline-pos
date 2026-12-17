//! F18-FR-001 report paging: `report_run` returns one page of rows when asked, keeps the
//! totals and the row count of the whole report, and leaves export on every row.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_contract::ErrorCode;
use sl_contract::reports::{
    ReportExportFormat, ReportExportRequest, ReportFilters, ReportId, ReportRunRequest,
};

fn run(f: &Fx, page: Option<u32>, page_size: Option<u32>) -> sl_contract::reports::ReportResult {
    f.t.app
        .report_run(
            &f.owner,
            ReportRunRequest {
                report_id: ReportId::PriceList,
                filters: ReportFilters::default(),
                page,
                page_size,
            },
        )
        .unwrap()
}

/// F18-FR-001: without paging every row comes back, as before; paging takes slices of the
/// same ordered rows and keeps the whole-report count and totals.
#[test]
fn f18_fr_001_pages_slice_the_rows_and_keep_the_whole_report_count() {
    let f = fx();
    let all = run(&f, None, None);
    let n = all.rows.len();
    assert!(n >= 2, "the fixture has at least two items");
    assert_eq!(all.total_rows, n as i64);
    assert_eq!(all.page, None);
    assert_eq!(all.page_size, None);

    let first = run(&f, Some(1), Some(1));
    assert_eq!(first.rows.len(), 1);
    assert_eq!(first.rows[0].key, all.rows[0].key);
    assert_eq!(first.total_rows, n as i64);
    assert_eq!(first.page, Some(1));
    assert_eq!(first.page_size, Some(1));
    assert_eq!(first.totals, all.totals, "totals cover the whole report");

    let second = run(&f, Some(2), Some(1));
    assert_eq!(second.rows[0].key, all.rows[1].key);

    let past_end = run(&f, Some(n as u32 + 5), Some(1));
    assert!(past_end.rows.is_empty());
    assert_eq!(past_end.total_rows, n as i64);
}

/// F18-FR-001: a page without a size uses the default size and a bad page or size is refused.
#[test]
fn f18_fr_001_page_defaults_and_refuses_bad_values() {
    let f = fx();
    let defaulted = run(&f, Some(1), None);
    assert_eq!(defaulted.page_size, Some(100));
    let all = run(&f, None, None);
    assert_eq!(defaulted.rows.len(), all.rows.len().min(100));

    let zero_page =
        f.t.app
            .report_run(
                &f.owner,
                ReportRunRequest {
                    report_id: ReportId::PriceList,
                    filters: ReportFilters::default(),
                    page: Some(0),
                    page_size: Some(10),
                },
            )
            .unwrap_err();
    assert_err_code(&zero_page, ErrorCode::Validation);

    let too_big =
        f.t.app
            .report_run(
                &f.owner,
                ReportRunRequest {
                    report_id: ReportId::PriceList,
                    filters: ReportFilters::default(),
                    page: Some(1),
                    page_size: Some(501),
                },
            )
            .unwrap_err();
    assert_err_code(&too_big, ErrorCode::Validation);
}

/// F18-FR-002: export is the whole report, whatever page the screen shows.
#[test]
fn f18_fr_002_export_writes_every_row_not_only_the_page() {
    let f = fx();
    let all = run(&f, None, None);
    let exported =
        f.t.app
            .report_export(
                &f.owner,
                ReportExportRequest {
                    report_id: ReportId::PriceList,
                    filters: ReportFilters::default(),
                    format: ReportExportFormat::Csv,
                },
            )
            .unwrap();
    let lines = exported.content.lines().count();
    // Header line plus one line per row.
    assert!(
        lines > all.rows.len(),
        "export {lines} lines for {} rows",
        all.rows.len()
    );
}
