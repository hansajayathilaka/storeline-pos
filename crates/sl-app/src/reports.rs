//! F18 reports, saved report views and the owner dashboard (F18 §3–§7).
//!
//! Every report is built once, by [`App::build_report`]: the screen result and the
//! flat table for files and print come from the same rows, so an export or a print
//! shows the screen's totals (F18-AC-003). Permissions are checked here, never only
//! in the UI (SEC-006). Cost and profit columns are left out, not blanked, for a user
//! without `items.view_cost` (F18-AC-004). Reports are read-only; the only writes are
//! the user's own saved views.

use std::collections::BTreeMap;

use sl_contract::common::Empty;
use sl_contract::permissions::{
    AUDIT_VIEW, BACKUP_RUN, CHEQUES_MANAGE, GL_VIEW, ITEMS_VIEW_COST, PAYABLES_ADJUST,
    PAYABLES_PAYMENT, RECEIVABLES_ADJUST, RECEIVABLES_RECEIPT, REPORTS_EXPORT, REPORTS_PROFIT,
    REPORTS_SALES, REPORTS_SALES_OWN_DAY, SETTINGS_VIEW, STOCK_VIEW,
};
use sl_contract::print::RenderFormat as ContractFormat;
use sl_contract::receivables::AgeingBasis;
use sl_contract::refdata::RefKind;
use sl_contract::reports::{
    DashboardResponse, DashboardTile, DashboardTileKey, DashboardTileKind, DashboardTone,
    ReportColumn, ReportColumnType, ReportContentEncoding, ReportDrill, ReportExportFormat,
    ReportExportRequest, ReportExportResult, ReportFilterSummary, ReportFilters, ReportId,
    ReportOption, ReportPreset, ReportPresetSaveRequest, ReportPresetsResponse, ReportPrintKind,
    ReportPrintRequest, ReportPrintResponse, ReportResult, ReportRow, ReportRunRequest,
    ReportStatusFilter, ReportValue,
};
use sl_domain::date::DateYmd;
use sl_domain::reports as rules;
use sl_domain::stock;

mod accounts;
mod customers;
mod mechanics;
mod purchasing;
mod sales;
mod stock_catalogue;
mod suppliers;
mod system;

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::ledger::parse_date;
use crate::ports::{
    DayReceiptsTotals, DayReturnsTotals, DaySalesTotals, InvoiceRegisterFilter, ItemSearchQuery,
    NewReportPreset, Tx, ValuationFilter,
};
use crate::print::company_header;
use crate::purchasing::{money_text, qty_text};
use crate::receivables::ageing_as_of;
use crate::render::{
    CompanyHeader, DocColumn, DocumentRender, DocumentView, Medium, RenderFormat, RenderJob,
    ReportFileFormat, ReportFileRender, ReportTable, ReportTableCell, ReportTableColumn,
    ReportTableKind,
};

/// The longest name of a saved view (F18-FR-005).
const MAX_PRESET_NAME: usize = 60;

/// The invoice register opens on the last 30 days when no range is given.
const DEFAULT_REGISTER_DAYS: i64 = 30;

/// Future periods covered by the sales velocity forecast; the owner dashboard's
/// payables tile counts items due within this many days.
const PAYABLES_WINDOW_DAYS: i64 = 6;

/// Print layout: a dot-matrix page is 136 columns wide and holds 50 table rows.
const DOT_MATRIX_WIDTH: u16 = 136;
const DOT_MATRIX_ROWS: u16 = 50;
/// Thermal rolls are 48 characters wide (F19-FR-005).
const THERMAL_WIDTH: u16 = 48;
const THERMAL_ROWS: u16 = 60;

/// What a report shows about this run: the shop, the user, and when it ran.
struct Stamp {
    shop: String,
    header: CompanyHeader,
    user: String,
    iso: String,
    /// `dd-mm-yyyy HH:MM` in the shop's time zone.
    run: String,
}

/// A report as built: the screen result, the flat table for files and print, and
/// the print header.
pub(crate) struct Built {
    pub result: ReportResult,
    pub table: ReportTable,
    pub header: CompanyHeader,
    /// The date in the export file name (the report's date, else today).
    pub file_date: String,
}

/// One filter line: the i18n key the screen shows, and the plain label for files.
struct FilterLine {
    label_key: &'static str,
    label: &'static str,
    value: String,
}

/// A report column: its key, the i18n key and plain label, and how it is formatted.
struct Col {
    key: String,
    label_key: String,
    label: String,
    kind: ReportColumnType,
}

fn col(key: &str, label_key: &str, label: &str, kind: ReportColumnType) -> Col {
    Col {
        key: key.to_string(),
        label_key: label_key.to_string(),
        label: label.to_string(),
        kind,
    }
}

/// One output row before it is shaped for the screen or a file.
struct Line {
    key: String,
    /// Screen values by column key: money in cents, quantities in thousandths, or text.
    cells: BTreeMap<String, ReportValue>,
    /// What files and print show, where it differs from the screen (English labels
    /// for the keys, words for the status codes).
    shown: BTreeMap<String, ReportValue>,
    drill: Option<ReportDrill>,
}

impl Line {
    fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            cells: BTreeMap::new(),
            shown: BTreeMap::new(),
            drill: None,
        }
    }

    fn put(mut self, column: &str, value: ReportValue) -> Self {
        self.cells.insert(column.to_string(), value.clone());
        self.shown.insert(column.to_string(), value);
        self
    }

    fn show(mut self, column: &str, value: ReportValue) -> Self {
        self.shown.insert(column.to_string(), value);
        self
    }

    fn drill(mut self, screen: &str, params: &[(&str, ReportValue)]) -> Self {
        self.drill = Some(ReportDrill {
            screen: screen.to_string(),
            params: params
                .iter()
                .map(|(k, v)| ((*k).to_string(), v.clone()))
                .collect(),
        });
        self
    }
}

fn text(value: &str) -> ReportValue {
    ReportValue::Text(value.to_string())
}

fn opt_text(value: Option<String>) -> ReportValue {
    value.map_or(ReportValue::Null, ReportValue::Text)
}

/// `dd-mm-yyyy` for a stored `YYYY-MM-DD` date (other text is returned unchanged).
fn dmy(ymd: &str) -> String {
    match (ymd.get(0..4), ymd.get(5..7), ymd.get(8..10)) {
        (Some(y), Some(m), Some(d)) if ymd.len() == 10 => format!("{d}-{m}-{y}"),
        _ => ymd.to_string(),
    }
}

/// `dd-mm-yyyy HH:MM` from an ISO time stamp.
fn run_text(iso: &str) -> String {
    let time = iso.get(11..16).unwrap_or("");
    let date = dmy(iso.get(0..10).unwrap_or(""));
    format!("{date} {time}")
}

fn table_kind(kind: ReportColumnType) -> ReportTableKind {
    match kind {
        ReportColumnType::Money => ReportTableKind::Money,
        ReportColumnType::Qty => ReportTableKind::Qty,
        ReportColumnType::Pct => ReportTableKind::Pct,
        ReportColumnType::Int => ReportTableKind::Int,
        ReportColumnType::Date => ReportTableKind::Date,
        ReportColumnType::Text
        | ReportColumnType::Mono
        | ReportColumnType::Status
        | ReportColumnType::Label => ReportTableKind::Text,
    }
}

fn table_cell(value: Option<&ReportValue>) -> ReportTableCell {
    match value {
        Some(ReportValue::Int(v)) => ReportTableCell::Int(*v),
        Some(ReportValue::Text(t)) => ReportTableCell::Text(t.clone()),
        Some(ReportValue::Null) | None => ReportTableCell::Empty,
    }
}

fn contract_column(c: &Col) -> ReportColumn {
    ReportColumn {
        key: c.key.clone(),
        label_key: c.label_key.clone(),
        label: c.label.clone(),
        kind: c.kind,
    }
}

/// Shapes one report into the screen result and the flat table. `shop` and `run`
/// head both; `user` is the one who ran it.
struct Frame<'a> {
    report: ReportId,
    title_key: &'static str,
    title: &'static str,
    stamp: &'a Stamp,
    can_export: bool,
    file_date: String,
    filters: Vec<FilterLine>,
    options: BTreeMap<String, Vec<ReportOption>>,
    cols: Vec<Col>,
    lines: Vec<Line>,
    totals: BTreeMap<String, ReportValue>,
}

impl Frame<'_> {
    fn finish(self) -> Built {
        let stamp = self.stamp;
        let columns: Vec<ReportColumn> = self.cols.iter().map(contract_column).collect();
        let rows: Vec<ReportRow> = self
            .lines
            .iter()
            .map(|l| ReportRow {
                key: l.key.clone(),
                cells: l.cells.clone(),
                drill: l.drill.clone(),
            })
            .collect();
        let total_rows = i64::try_from(rows.len()).unwrap_or(i64::MAX);
        let result = ReportResult {
            report_id: self.report,
            title_key: self.title_key.to_string(),
            generated_at: stamp.iso.clone(),
            filters: self
                .filters
                .iter()
                .map(|f| ReportFilterSummary {
                    label_key: f.label_key.to_string(),
                    value: f.value.clone(),
                })
                .collect(),
            options: self.options,
            columns,
            rows,
            totals: self.totals.clone(),
            can_export: self.can_export,
            total_rows,
            page: None,
            page_size: None,
        };

        let mut meta = vec![
            ("Shop".to_string(), stamp.shop.clone()),
            ("Report".to_string(), self.title.to_string()),
        ];
        meta.extend(
            self.filters
                .iter()
                .map(|f| (f.label.to_string(), f.value.clone())),
        );
        meta.push((
            "Run".to_string(),
            format!("{} by {}", stamp.run, stamp.user),
        ));

        let table_rows: Vec<Vec<ReportTableCell>> = self
            .lines
            .iter()
            .map(|l| {
                self.cols
                    .iter()
                    .map(|c| table_cell(l.shown.get(&c.key)))
                    .collect()
            })
            .collect();
        let totals: Vec<ReportTableCell> = if self.totals.is_empty() {
            Vec::new()
        } else {
            self.cols
                .iter()
                .enumerate()
                .map(|(i, c)| match self.totals.get(&c.key) {
                    Some(v) => table_cell(Some(v)),
                    None if i == 0 => ReportTableCell::Text("Total".to_string()),
                    None => ReportTableCell::Empty,
                })
                .collect()
        };
        let table = ReportTable {
            title: self.title.to_string(),
            meta,
            columns: self
                .cols
                .iter()
                .map(|c| ReportTableColumn {
                    header: c.label.clone(),
                    kind: table_kind(c.kind),
                })
                .collect(),
            rows: table_rows,
            totals,
        };
        Built {
            result,
            table,
            header: stamp.header.clone(),
            file_date: self.file_date,
        }
    }
}

/// The choice list of a statement report: every customer (`label` is code and name).
pub(super) fn customer_options(tx: &dyn Tx) -> AppResult<Vec<ReportOption>> {
    Ok(tx
        .customers()
        .search("", None, false, 1_000_000)?
        .into_iter()
        .map(|c| ReportOption {
            value: ReportValue::Int(c.id),
            label: format!("{} · {}", c.code, c.name),
        })
        .collect())
}

/// The choice list of a mechanic statement: every active mechanic.
pub(super) fn mechanic_options(tx: &dyn Tx) -> AppResult<Vec<ReportOption>> {
    Ok(tx
        .mechanics()
        .search("", false, 1_000_000)?
        .into_iter()
        .map(|m| ReportOption {
            value: ReportValue::Int(m.id),
            label: format!("{} · {}", m.code, m.name),
        })
        .collect())
}

/// The choice list of the item stock ledger: every active item.
pub(super) fn item_options(tx: &dyn Tx) -> AppResult<Vec<ReportOption>> {
    Ok(tx
        .items()
        .search(&ItemSearchQuery {
            query: None,
            category_id: None,
            make_id: None,
            vehicle_model_id: None,
            vehicle_brand_id: None,
            in_stock_only: false,
            include_inactive: false,
            limit: 1_000_000,
        })?
        .into_iter()
        .map(|i| ReportOption {
            value: ReportValue::Int(i.id),
            label: format!("{} · {}", i.code, i.description),
        })
        .collect())
}

/// A report that needs a choice before it can run (a customer, supplier, mechanic or
/// item): no rows, and the choices in `choice.1` for the filter panel under `choice.0`.
#[allow(clippy::too_many_arguments)]
fn needs_choice(
    actor: &Actor,
    stamp: &Stamp,
    today: DateYmd,
    report: ReportId,
    title: (&'static str, &'static str),
    choice: (&'static str, Vec<ReportOption>),
    cols: Vec<Col>,
    filters: Vec<FilterLine>,
) -> Built {
    Frame {
        report,
        title_key: title.0,
        title: title.1,
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: today.format(),
        filters,
        options: BTreeMap::from([(choice.0.to_string(), choice.1)]),
        cols,
        lines: Vec::new(),
        totals: BTreeMap::new(),
    }
    .finish()
}

/// The owner dashboard tile for a count, with its tone.
fn count_tile(
    key: DashboardTileKey,
    value: i64,
    secondary: Option<i64>,
    tone: DashboardTone,
) -> DashboardTile {
    DashboardTile {
        key,
        kind: DashboardTileKind::Count,
        value,
        text: None,
        secondary,
        tone,
    }
}

/// F16-FR-031: the balance of every cash and bank GL account up to `date` (Σ debit − credit),
/// and how many bank lines are not yet cleared.
fn cash_and_bank(tx: &dyn Tx, date: &str) -> AppResult<(i64, i64)> {
    let accounts = tx.gl().accounts(true, None)?;
    let liquid: std::collections::HashSet<i64> = accounts
        .iter()
        .filter(|a| a.is_cash || a.is_bank)
        .map(|a| a.id)
        .collect();
    let mut balance = 0i64;
    for s in tx.gl().account_sums(None, Some(date))? {
        if liquid.contains(&s.account_id) {
            let net = s
                .debit
                .checked_sub(s.credit)
                .ok_or_else(|| AppError::internal("amount overflow in the dashboard"))?;
            balance = balance
                .checked_add(net)
                .ok_or_else(|| AppError::internal("amount overflow in the dashboard"))?;
        }
    }
    let uncleared: i64 = tx
        .gl()
        .uncleared_bank_lines_between("0001-01-01", date)?
        .iter()
        .map(|(_, _, count)| *count)
        .sum();
    Ok((balance, uncleared))
}

fn money_tile(
    key: DashboardTileKey,
    value: i64,
    secondary: Option<i64>,
    tone: DashboardTone,
) -> DashboardTile {
    DashboardTile {
        key,
        kind: DashboardTileKind::Money,
        value,
        text: None,
        secondary,
        tone,
    }
}

/// `1–30`, `31–60` … and `Over 120` for the ageing columns (bucket 0 is "current").
fn bucket_labels(limits: &[i64]) -> Vec<(String, String)> {
    const DEFAULT_KEYS: [&str; 5] = [
        "report.col.d1_30",
        "report.col.d31_60",
        "report.col.d61_90",
        "report.col.d91_120",
        "report.col.d120_plus",
    ];
    let n = limits.len();
    let defaults = limits == [30, 60, 90, 120];
    let mut out = vec![("report.col.current".to_string(), "Current".to_string())];
    for i in 1..=n + 1 {
        let (label, key) = if i <= n {
            let lo = if i == 1 { 1 } else { limits[i - 2] + 1 };
            let hi = limits[i - 1];
            (format!("{lo}–{hi}"), DEFAULT_KEYS.get(i - 1).copied())
        } else {
            let last = limits.last().copied().unwrap_or(0);
            (format!("Over {last}"), DEFAULT_KEYS.get(i - 1).copied())
        };
        let key = match key {
            Some(k) if defaults => k.to_string(),
            _ => String::new(),
        };
        out.push((key, label));
    }
    out
}

impl App {
    /// F18 `report_run`: the screen result for a report and its filters.
    pub fn report_run(&self, ctx: &Ctx, req: ReportRunRequest) -> AppResult<ReportResult> {
        let actor = self.authorize_report(ctx, req.report_id)?;
        let mut result = self
            .build_report(&actor, req.report_id, &req.filters)?
            .result;
        if req.page.is_some() || req.page_size.is_some() {
            apply_page(&mut result, req.page, req.page_size)?;
        }
        Ok(result)
    }

    /// F18-FR-002 `report_export`: the report as CSV or XLSX, with the screen's rows
    /// and totals. CSV is text; XLSX is the workbook in base64.
    pub fn report_export(
        &self,
        ctx: &Ctx,
        req: ReportExportRequest,
    ) -> AppResult<ReportExportResult> {
        let actor = self.authorize_report(ctx, req.report_id)?;
        actor.require(REPORTS_EXPORT)?;
        let built = self.build_report(&actor, req.report_id, &req.filters)?;
        let row_count = i64::try_from(built.table.rows.len()).unwrap_or(i64::MAX);
        let (format, file_format, mime, ext, encoding) = match req.format {
            ReportExportFormat::Csv => (
                ReportExportFormat::Csv,
                ReportFileFormat::Csv,
                "text/csv",
                "csv",
                ReportContentEncoding::Text,
            ),
            ReportExportFormat::Xlsx => (
                ReportExportFormat::Xlsx,
                ReportFileFormat::Xlsx,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "xlsx",
                ReportContentEncoding::Base64,
            ),
        };
        let rendered = self
            .renderer
            .render(&RenderJob::ReportFile(ReportFileRender {
                format: file_format,
                table: built.table,
            }))?;
        Ok(ReportExportResult {
            report_id: req.report_id,
            format,
            filename: format!("{}-{}.{ext}", req.report_id.as_str(), built.file_date),
            mime: mime.to_string(),
            encoding,
            content: rendered.content,
            row_count,
        })
    }

    /// F18-FR-002/003 `report_print`: the report laid out for a dot-matrix or thermal
    /// printer, with the shop name, the report title, the filters and the run time
    /// and user on every page. The layout is a preview; nothing is sent to a printer.
    pub fn report_print(
        &self,
        ctx: &Ctx,
        req: ReportPrintRequest,
    ) -> AppResult<ReportPrintResponse> {
        let actor = self.authorize_report(ctx, req.report_id)?;
        let built = self.build_report(&actor, req.report_id, &req.filters)?;
        let kind = req.kind.unwrap_or(ReportPrintKind::DotMatrix);
        let (medium, width, lines_per_page) = match kind {
            ReportPrintKind::DotMatrix => (Medium::DotMatrix, DOT_MATRIX_WIDTH, DOT_MATRIX_ROWS),
            ReportPrintKind::Thermal => (Medium::Thermal, THERMAL_WIDTH, THERMAL_ROWS),
        };
        let document = print_document(&built.table);
        let rendered = self.renderer.render(&RenderJob::Document(DocumentRender {
            header: built.header,
            document,
            medium,
            width,
            lines_per_page,
            page_numbers: true,
            signature_lines: false,
        }))?;
        Ok(ReportPrintResponse {
            report_id: req.report_id,
            format: match rendered.format {
                RenderFormat::Text => ContractFormat::Text,
                RenderFormat::Svg => ContractFormat::Svg,
                RenderFormat::Pdf => ContractFormat::Pdf,
            },
            content: rendered.content,
            pages: i64::from(rendered.pages),
            width: i64::from(width),
        })
    }

    /// F18-FR-005 `report_presets_list`: the signed-in user's saved views.
    pub fn report_presets_list(&self, ctx: &Ctx, _req: Empty) -> AppResult<ReportPresetsResponse> {
        let actor = self.authorize(ctx, None)?;
        self.read(|tx| {
            let mut presets = Vec::new();
            for row in tx.reports().presets_of(actor.user_id)? {
                let report_id = ReportId::parse(&row.report_id).ok_or_else(|| {
                    AppError::internal(format!("stored report {} is unknown", row.report_id))
                })?;
                let filters: ReportFilters = serde_json::from_str(&row.filters_json)?;
                presets.push(ReportPreset {
                    id: row.id,
                    user_id: row.user_id,
                    report_id,
                    name: row.name,
                    filters,
                });
            }
            Ok(ReportPresetsResponse { presets })
        })
    }

    /// F18-FR-005 `report_presets_save`: a named filter set for one report. The name
    /// is unique per user and report; a repeated request id returns the stored view.
    pub fn report_presets_save(
        &self,
        ctx: &Ctx,
        req: ReportPresetSaveRequest,
    ) -> AppResult<ReportPreset> {
        let actor = self.authorize_report(ctx, req.report_id)?;
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::invalid(
                "name",
                "REQUIRED",
                "Enter a name for the saved view",
            ));
        }
        if name.chars().count() > MAX_PRESET_NAME {
            return Err(AppError::invalid(
                "name",
                "TOO_LONG",
                format!("The name can be {MAX_PRESET_NAME} characters at most"),
            ));
        }
        let filters_json = serde_json::to_string(&req.filters)?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "report_presets_save",
                actor.user_id,
                &at,
                || {
                    let taken = tx
                        .reports()
                        .presets_of(actor.user_id)?
                        .iter()
                        .any(|p| p.report_id == req.report_id.as_str() && p.name == name);
                    if taken {
                        return Err(AppError::conflict(
                            "You already have a saved view with this name for this report",
                        ));
                    }
                    let id = tx.reports().insert_preset(&NewReportPreset {
                        user_id: actor.user_id,
                        report_id: req.report_id.as_str(),
                        name: &name,
                        filters_json: &filters_json,
                        at: &at,
                    })?;
                    Ok(ReportPreset {
                        id,
                        user_id: actor.user_id,
                        report_id: req.report_id,
                        name: name.clone(),
                        filters: req.filters.clone(),
                    })
                },
            )
        })
    }

    /// F18-FR-007 `dashboard_get`: the owner's figures for today. Each tile appears
    /// only for a user whose permissions allow it.
    pub fn dashboard_get(&self, ctx: &Ctx, _req: Empty) -> AppResult<DashboardResponse> {
        let actor = self.authorize(ctx, None)?;
        let today = self.clock.now().colombo_date();
        self.read(|tx| dashboard(tx, &actor, today))
    }

    /// The report permissions (F18-FR-004). Cost and profit columns are checked
    /// separately in the builders.
    fn authorize_report(&self, ctx: &Ctx, report: ReportId) -> AppResult<Actor> {
        let actor = self.authorize(ctx, None)?;
        let allowed = match report {
            ReportId::DailySalesSummary => {
                actor.allows(REPORTS_SALES) || actor.allows(REPORTS_SALES_OWN_DAY)
            }
            ReportId::StockValuation => actor.allows(STOCK_VIEW) || actor.allows(REPORTS_PROFIT),
            // Gross profit is the profit group; its cost columns also need items.view_cost.
            ReportId::GrossProfitByInvoice => actor.allows(REPORTS_PROFIT),
            // Purchasing reports read the stock receiving documents (F13).
            ReportId::GrnRegister
            | ReportId::PurchasesBySupplier
            | ReportId::PurchasesByItem
            | ReportId::PurchasesByCategory
            | ReportId::PurchaseReturns
            | ReportId::PriceChange => actor.allows(STOCK_VIEW),
            ReportId::InvoiceRegister
            | ReportId::ReceivablesAgeing
            | ReportId::SalesByItem
            | ReportId::SalesByCategory
            | ReportId::SalesByMake
            | ReportId::SalesByCustomer
            | ReportId::SalesBySalesperson
            | ReportId::SalesReturns
            | ReportId::Quotations
            | ReportId::InsuranceBills
            | ReportId::PriceOverrideLog => actor.allows(REPORTS_SALES),
            // Stock reports read the item master and the stock ledger (F05).
            ReportId::PriceList
            | ReportId::StockBalance
            | ReportId::Reorder
            | ReportId::SalesVelocity
            | ReportId::ItemStockLedger
            | ReportId::NegativeStock
            | ReportId::SlowMovingStock
            | ReportId::StockCountVariance
            | ReportId::StockAdjustmentsRegister => {
                actor.allows(STOCK_VIEW) || actor.allows(REPORTS_PROFIT)
            }
            // Customer balances and statements are the receivables ledger (F10).
            ReportId::CustomerList
            | ReportId::CustomerBalances
            | ReportId::OpenInvoices
            | ReportId::CustomerStatement
            | ReportId::ReceiptsRegister
            | ReportId::OverdueFollowUp => {
                actor.allows(RECEIVABLES_RECEIPT) || actor.allows(RECEIVABLES_ADJUST)
            }
            // Cheque registers are the cheque book (F11): cheques held or issued.
            ReportId::PostdatedChequesRegister
            | ReportId::DepositedReturnedCheques
            | ReportId::IssuedCheques => {
                actor.allows(CHEQUES_MANAGE)
                    || actor.allows(RECEIVABLES_RECEIPT)
                    || actor.allows(PAYABLES_PAYMENT)
            }
            // Supplier balances and statements are the payables ledger (F12).
            ReportId::SupplierBalances
            | ReportId::SupplierOverdue
            | ReportId::SupplierOutstandingInvoices
            | ReportId::SupplierAgeing
            | ReportId::SupplierStatement
            | ReportId::PaymentsRegister
            | ReportId::PaymentProposal => {
                actor.allows(PAYABLES_PAYMENT) || actor.allows(PAYABLES_ADJUST)
            }
            // Commission and mechanic sales are the sales reports (F15).
            ReportId::CommissionStatement
            | ReportId::CommissionSummary
            | ReportId::SalesByMechanic => actor.allows(REPORTS_SALES),
            // The ledger, statements, books and tax reports are the F16 and F17 screens:
            // the trial balance, ledger, day book and books need `gl.view`, as do the tax
            // reports (`tax_report_*`). Profit and loss and the balance sheet need
            // `reports.profit`, as their F16 commands do (F18-FR-004).
            ReportId::TrialBalance
            | ReportId::AccountLedger
            | ReportId::DayBook
            | ReportId::VoucherRegister
            | ReportId::CashBook
            | ReportId::BankBook
            | ReportId::BankReconciliationReport
            | ReportId::MonthlyComparison
            | ReportId::TaxOutput
            | ReportId::TaxInput
            | ReportId::TaxSummary
            | ReportId::TurnoverLevy => actor.allows(GL_VIEW),
            ReportId::ProfitAndLoss | ReportId::BalanceSheet => actor.allows(REPORTS_PROFIT),
            // The audit log is the F21 viewer; backup history the F20 backup right; the
            // import and integrity reports the settings view (Owner, as the dashboard tile).
            ReportId::AuditLog => actor.allows(AUDIT_VIEW),
            ReportId::BackupHistory => actor.allows(BACKUP_RUN),
            ReportId::ImportReport | ReportId::IntegrityCheckReport => actor.allows(SETTINGS_VIEW),
        };
        if allowed {
            Ok(actor)
        } else {
            Err(AppError::forbidden(format!(
                "You do not have permission to run the report {}",
                report.as_str()
            )))
        }
    }

    /// Builds one report in a single read transaction, so every figure is from the
    /// same snapshot.
    fn build_report(&self, actor: &Actor, report: ReportId, f: &ReportFilters) -> AppResult<Built> {
        let now = self.clock.now();
        let iso = now.to_iso8601();
        let today = now.colombo_date();
        self.read(|tx| {
            let profile = tx.company().get()?.unwrap_or_default();
            let stamp = Stamp {
                shop: profile.business_name.clone(),
                header: company_header(&profile),
                user: actor.full_name.clone(),
                run: run_text(&iso),
                iso: iso.clone(),
            };
            let mut built = match report {
                ReportId::DailySalesSummary => daily_sales(tx, actor, f, today, &stamp),
                ReportId::InvoiceRegister => invoice_register(tx, actor, f, today, &stamp),
                ReportId::StockValuation => stock_valuation(tx, actor, f, today, &stamp),
                ReportId::ReceivablesAgeing => receivables_ageing(tx, actor, f, today, &stamp),
                ReportId::SalesByItem
                | ReportId::SalesByCategory
                | ReportId::SalesByMake
                | ReportId::SalesByCustomer
                | ReportId::SalesBySalesperson
                | ReportId::GrossProfitByInvoice
                | ReportId::SalesReturns
                | ReportId::Quotations
                | ReportId::InsuranceBills
                | ReportId::PriceOverrideLog => sales::build(tx, actor, report, f, today, &stamp),
                ReportId::GrnRegister
                | ReportId::PurchasesBySupplier
                | ReportId::PurchasesByItem
                | ReportId::PurchasesByCategory
                | ReportId::PurchaseReturns
                | ReportId::PriceChange => purchasing::build(tx, actor, report, f, today, &stamp),
                ReportId::PriceList
                | ReportId::StockBalance
                | ReportId::Reorder
                | ReportId::SalesVelocity
                | ReportId::ItemStockLedger
                | ReportId::NegativeStock
                | ReportId::SlowMovingStock
                | ReportId::StockCountVariance
                | ReportId::StockAdjustmentsRegister => {
                    stock_catalogue::build(tx, actor, report, f, today, &stamp)
                }
                ReportId::CustomerList
                | ReportId::CustomerBalances
                | ReportId::OpenInvoices
                | ReportId::CustomerStatement
                | ReportId::ReceiptsRegister
                | ReportId::OverdueFollowUp
                | ReportId::PostdatedChequesRegister
                | ReportId::DepositedReturnedCheques => {
                    customers::build(tx, actor, report, f, today, &stamp)
                }
                ReportId::SupplierBalances
                | ReportId::SupplierOverdue
                | ReportId::SupplierOutstandingInvoices
                | ReportId::SupplierAgeing
                | ReportId::SupplierStatement
                | ReportId::PaymentsRegister
                | ReportId::PaymentProposal
                | ReportId::IssuedCheques => suppliers::build(tx, actor, report, f, today, &stamp),
                ReportId::CommissionStatement
                | ReportId::CommissionSummary
                | ReportId::SalesByMechanic => {
                    mechanics::build(tx, actor, report, f, today, &stamp)
                }
                ReportId::TrialBalance
                | ReportId::ProfitAndLoss
                | ReportId::BalanceSheet
                | ReportId::AccountLedger
                | ReportId::DayBook
                | ReportId::VoucherRegister
                | ReportId::CashBook
                | ReportId::BankBook
                | ReportId::BankReconciliationReport
                | ReportId::MonthlyComparison
                | ReportId::TaxOutput
                | ReportId::TaxInput
                | ReportId::TaxSummary
                | ReportId::TurnoverLevy => accounts::build(tx, actor, report, f, today, &stamp),
                ReportId::AuditLog
                | ReportId::BackupHistory
                | ReportId::ImportReport
                | ReportId::IntegrityCheckReport => {
                    system::build(tx, actor, report, f, today, &stamp)
                }
            }?;
            choice_lists(tx, report, &mut built.result.options)?;
            Ok(built)
        })
    }
}

/// The choice lists a report's filter panel picks from (customer, supplier, mechanic,
/// item and posted count). They are returned on every run, so a select keeps its
/// options after a choice is made.
fn choice_lists(
    tx: &dyn Tx,
    report: ReportId,
    options: &mut BTreeMap<String, Vec<ReportOption>>,
) -> AppResult<()> {
    let customers = matches!(
        report,
        ReportId::CustomerBalances
            | ReportId::OpenInvoices
            | ReportId::CustomerStatement
            | ReportId::ReceiptsRegister
            | ReportId::PostdatedChequesRegister
            | ReportId::DepositedReturnedCheques
    );
    if customers {
        options.insert("customers".to_string(), customer_options(tx)?);
    }
    let suppliers = matches!(
        report,
        ReportId::SupplierBalances
            | ReportId::SupplierOverdue
            | ReportId::SupplierOutstandingInvoices
            | ReportId::SupplierAgeing
            | ReportId::SupplierStatement
            | ReportId::PaymentsRegister
            | ReportId::PaymentProposal
            | ReportId::IssuedCheques
            | ReportId::Reorder
            | ReportId::SalesVelocity
    );
    if suppliers {
        options.insert("suppliers".to_string(), options_of(&supplier_options(tx)?));
    }
    if report == ReportId::CommissionStatement {
        options.insert("mechanics".to_string(), mechanic_options(tx)?);
    }
    if report == ReportId::ItemStockLedger {
        options.insert("items".to_string(), item_options(tx)?);
    }
    if report == ReportId::StockCountVariance {
        options.insert(
            "counts".to_string(),
            tx.reports()
                .posted_counts()?
                .into_iter()
                .map(|(id, number, date)| ReportOption {
                    value: ReportValue::Int(id),
                    label: format!(
                        "{} · {}",
                        number.unwrap_or_else(|| format!("#{id}")),
                        dmy(&date)
                    ),
                })
                .collect(),
        );
    }
    Ok(())
}

/// The table rows of a print: formatted cells, money totals in cents, and the other
/// totals as notes under the table.
fn print_document(table: &ReportTable) -> DocumentView {
    let columns: Vec<DocColumn> = table
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let flex = i == 0 && c.kind == ReportTableKind::Text;
            let width = match c.kind {
                ReportTableKind::Money => 16,
                ReportTableKind::Qty => 12,
                ReportTableKind::Pct => 8,
                ReportTableKind::Int => 8,
                ReportTableKind::Date => 10,
                ReportTableKind::Text => 14,
            };
            DocColumn {
                header: c.header.clone(),
                width,
                right: !matches!(c.kind, ReportTableKind::Text | ReportTableKind::Date),
                flex,
            }
        })
        .collect();
    let rows: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| {
            table
                .columns
                .iter()
                .zip(row)
                .map(|(c, cell)| print_text(c.kind, cell))
                .collect()
        })
        .collect();
    let mut totals = Vec::new();
    let mut notes = Vec::new();
    for (c, cell) in table.columns.iter().zip(&table.totals) {
        match (c.kind, cell) {
            (ReportTableKind::Money, ReportTableCell::Int(v)) => {
                totals.push((c.header.clone(), *v));
            }
            (_, ReportTableCell::Empty) => {}
            (kind, cell) => notes.push(format!("{}: {}", c.header, print_text(kind, cell))),
        }
    }
    // The shop and report lines are in the page header; the rest go under the title.
    let meta = table
        .meta
        .iter()
        .skip(2)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    DocumentView {
        title: table.title.to_uppercase(),
        status_marker: None,
        copy_no: 1,
        meta,
        columns,
        rows,
        totals,
        notes,
        signature_labels: Vec::new(),
    }
}

/// One cell as print and file text, formatted from integers.
fn print_text(kind: ReportTableKind, cell: &ReportTableCell) -> String {
    match cell {
        ReportTableCell::Empty => String::new(),
        ReportTableCell::Text(t) => t.clone(),
        ReportTableCell::Int(v) => match kind {
            ReportTableKind::Money => money_text(*v),
            ReportTableKind::Qty => qty_text(*v),
            ReportTableKind::Pct => money_text(*v),
            ReportTableKind::Int | ReportTableKind::Text | ReportTableKind::Date => v.to_string(),
        },
    }
}

fn daily_sales(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let date = match &f.date {
        Some(d) => parse_date("date", d)?,
        None => today,
    };
    let date_text = date.format();
    // Without `reports.sales` a user sees only their own day (F18-FR-004).
    let scope = if actor.allows(REPORTS_SALES) {
        f.user_id
    } else {
        Some(actor.user_id)
    };
    let day: DaySalesTotals = tx.reports().day_sales(&date_text, scope)?;
    let returns: DayReturnsTotals = tx.reports().day_returns(&date_text, scope)?;
    let receipts: DayReceiptsTotals = tx.reports().day_receipts(&date_text, scope)?;
    let cash = rules::cash_sales(day.cash_tendered, day.change_given);
    let expected = rules::expected_cash(cash, receipts.cash, returns.cash_refunds);

    let measures: [(&str, &str, i64); 9] = [
        ("report.metric.netSales", "Net sales", day.net_total),
        ("report.metric.cashSales", "Cash sales", cash),
        ("report.metric.creditSales", "Credit sales", day.on_account),
        ("report.metric.returns", "Returns", returns.net_total),
        ("report.metric.cheques", "Cheques", day.cheques),
        ("report.metric.card", "Card / transfer", day.card),
        (
            "report.metric.receipts",
            "Receipts on account",
            receipts.total,
        ),
        ("report.metric.cashReceipts", "Cash receipts", receipts.cash),
        ("report.metric.expectedCash", "Expected cash", expected),
    ];
    let lines = measures
        .iter()
        .map(|(key, label, value)| {
            Line::new(*key)
                .put("metric", text(key))
                .show("metric", text(label))
                .put("amount", ReportValue::Int(*value))
        })
        .collect();

    let user_name = match scope {
        Some(id) => tx.users().get(id)?.map(|u| u.full_name),
        None => None,
    };
    let mut options = BTreeMap::new();
    if actor.allows(REPORTS_SALES) {
        options.insert("users".to_string(), user_options(tx)?);
    }
    Ok(Frame {
        report: ReportId::DailySalesSummary,
        title_key: "rep.name.daily_sales_summary",
        title: "Daily sales summary",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: date_text.clone(),
        filters: vec![
            FilterLine {
                label_key: "report.filter.date",
                label: "Date",
                value: dmy(&date_text),
            },
            FilterLine {
                label_key: "report.filter.user",
                label: "User",
                value: user_name.unwrap_or_else(|| "All users".to_string()),
            },
            FilterLine {
                label_key: "report.filter.invoices",
                label: "Invoices",
                value: day.invoice_count.to_string(),
            },
        ],
        options,
        cols: vec![
            col(
                "metric",
                "report.col.metric",
                "Measure",
                ReportColumnType::Label,
            ),
            col(
                "amount",
                "report.col.amount",
                "Amount",
                ReportColumnType::Money,
            ),
        ],
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}

/// Active users as filter choices (`value` is the user id).
fn user_options(tx: &dyn Tx) -> AppResult<Vec<ReportOption>> {
    Ok(tx
        .users()
        .list(false)?
        .into_iter()
        .map(|u| ReportOption {
            value: ReportValue::Int(u.id),
            label: u.full_name,
        })
        .collect())
}

fn invoice_register(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let to = match &f.to {
        Some(d) => parse_date("to", d)?,
        None => today,
    };
    let from = match &f.from {
        Some(d) => parse_date("from", d)?,
        None => to
            .add_days(-DEFAULT_REGISTER_DAYS)
            .ok_or_else(|| AppError::invalid("from", "INVALID_DATE", "Use YYYY-MM-DD"))?,
    };
    if from.is_after(to) {
        return Err(AppError::invalid(
            "from",
            "DATE_RANGE",
            "The first date is after the last date",
        ));
    }
    let status = match f.status.unwrap_or(ReportStatusFilter::All) {
        ReportStatusFilter::All => None,
        ReportStatusFilter::Posted => Some("POSTED"),
        ReportStatusFilter::Void => Some("VOID"),
    };
    let query = f
        .query
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_string);
    let filter = InvoiceRegisterFilter {
        from: Some(from.format()),
        to: Some(to.format()),
        customer_id: f.customer_id,
        salesperson_user_id: f.salesperson_user_id,
        mechanic_id: f.mechanic_id,
        status: status.map(str::to_string),
        query: query.clone(),
    };
    let rows = tx.reports().invoice_register(&filter)?;

    let (mut net_sum, mut paid_sum, mut credit_sum) = (0i64, 0i64, 0i64);
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        // A voided invoice stays in the list at zero, so the totals are the posted sales.
        let voided = r.status == "VOID";
        let (net, paid, credit) = if voided {
            (0, 0, 0)
        } else {
            (r.net_total, r.paid_total, r.on_account)
        };
        net_sum += net;
        paid_sum += paid;
        credit_sum += credit;
        let status_label = if voided { "Void" } else { "Posted" };
        lines.push(
            Line::new(r.id.to_string())
                .put("date", text(&r.business_date))
                .put("number", opt_text(r.number))
                .put("customer", opt_text(r.customer_name))
                .put("salesperson", text(&r.salesperson_name))
                .put("mechanic", opt_text(r.mechanic_name))
                .put("net", ReportValue::Int(net))
                .put("paid", ReportValue::Int(paid))
                .put("on_account", ReportValue::Int(credit))
                .put("status", text(&r.status))
                .show("status", text(status_label))
                .drill("sales.invoice.view", &[("id", ReportValue::Int(r.id))]),
        );
    }
    let totals = BTreeMap::from([
        ("net".to_string(), ReportValue::Int(net_sum)),
        ("paid".to_string(), ReportValue::Int(paid_sum)),
        ("on_account".to_string(), ReportValue::Int(credit_sum)),
    ]);

    let mut filters = vec![
        FilterLine {
            label_key: "report.filter.from",
            label: "From",
            value: dmy(&from.format()),
        },
        FilterLine {
            label_key: "report.filter.to",
            label: "To",
            value: dmy(&to.format()),
        },
        FilterLine {
            label_key: "report.filter.status",
            label: "Status",
            value: match f.status.unwrap_or(ReportStatusFilter::All) {
                ReportStatusFilter::All => "All".to_string(),
                ReportStatusFilter::Posted => "Posted".to_string(),
                ReportStatusFilter::Void => "Void".to_string(),
            },
        },
    ];
    if let Some(q) = query {
        filters.push(FilterLine {
            label_key: "report.filter.query",
            label: "Search",
            value: q,
        });
    }
    let mut options = BTreeMap::new();
    options.insert("salespeople".to_string(), user_options(tx)?);
    Ok(Frame {
        report: ReportId::InvoiceRegister,
        title_key: "rep.name.invoice_register",
        title: "Invoice register",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options,
        cols: vec![
            col("date", "report.col.date", "Date", ReportColumnType::Date),
            col(
                "number",
                "report.col.number",
                "Number",
                ReportColumnType::Mono,
            ),
            col(
                "customer",
                "report.col.customer",
                "Customer",
                ReportColumnType::Text,
            ),
            col(
                "salesperson",
                "report.col.salesperson",
                "Salesperson",
                ReportColumnType::Text,
            ),
            col(
                "mechanic",
                "report.col.mechanic",
                "Mechanic",
                ReportColumnType::Text,
            ),
            col("net", "report.col.net", "Net", ReportColumnType::Money),
            col("paid", "report.col.paid", "Paid", ReportColumnType::Money),
            col(
                "on_account",
                "report.col.on_account",
                "On account",
                ReportColumnType::Money,
            ),
            col(
                "status",
                "report.col.status",
                "Status",
                ReportColumnType::Status,
            ),
        ],
        lines,
        totals,
    }
    .finish())
}

fn stock_valuation(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = match &f.as_of {
        Some(d) => parse_date("as_of", d)?,
        None => today,
    };
    let categories = tx.refdata().list(RefKind::Category, false)?;
    let (category_id, category_name) = match f.category.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => {
            let found = categories
                .iter()
                .find(|c| c.name == name)
                .and_then(|c| c.id)
                .ok_or_else(|| {
                    AppError::invalid(
                        "category",
                        "NOT_FOUND",
                        format!("The category \"{name}\" is not in the list"),
                    )
                })?;
            (Some(found), name.to_string())
        }
        _ => (None, "All categories".to_string()),
    };
    // Cost and value need `items.view_cost` (SEC-009, F18-AC-004).
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let rows = tx.stock().valuation(
        &as_of.format(),
        &ValuationFilter {
            category_id,
            make_id: None,
            include_zero: false,
        },
    )?;

    let mut qty_sum = 0i64;
    let mut value_sum = 0i64;
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        qty_sum += r.qty;
        value_sum += r.value;
        let unit_cost = if r.qty == 0 {
            0
        } else {
            stock::unit_cost_of(r.value, r.qty)
        };
        let mut line = Line::new(r.item_id.to_string())
            .put("code", text(&r.code))
            .put("description", text(&r.description))
            .put("qty", ReportValue::Int(r.qty))
            .drill("stock.history", &[("item_id", ReportValue::Int(r.item_id))]);
        if show_cost {
            line = line
                .put("unit_cost", ReportValue::Int(unit_cost))
                .put("value", ReportValue::Int(r.value));
        }
        lines.push(line);
    }

    let mut cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col("qty", "report.col.qty", "Quantity", ReportColumnType::Qty),
    ];
    let mut totals = BTreeMap::from([("qty".to_string(), ReportValue::Int(qty_sum))]);
    if show_cost {
        cols.push(col(
            "unit_cost",
            "report.col.unitCost",
            "Unit cost",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(value_sum));
    }

    let mut options = BTreeMap::new();
    options.insert(
        "categories".to_string(),
        categories
            .iter()
            .filter(|c| c.is_active)
            .map(|c| ReportOption {
                value: text(&c.name),
                label: c.name.clone(),
            })
            .collect(),
    );
    let as_of_text = as_of.format();
    Ok(Frame {
        report: ReportId::StockValuation,
        title_key: "rep.name.stock_valuation",
        title: "Stock valuation",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: as_of_text.clone(),
        filters: vec![
            FilterLine {
                label_key: "report.filter.asOf",
                label: "As of",
                value: dmy(&as_of_text),
            },
            FilterLine {
                label_key: "report.filter.category",
                label: "Category",
                value: category_name,
            },
        ],
        options,
        cols,
        lines,
        totals,
    }
    .finish())
}

fn receivables_ageing(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = match &f.as_of {
        Some(d) => parse_date("as_of", d)?,
        None => today,
    };
    let as_of_text = as_of.format();
    let ageing = ageing_as_of(tx, &as_of_text, &today.format(), AgeingBasis::Due)?;
    let buckets = bucket_labels(&ageing.bucket_limits);
    let mut cols = vec![col(
        "customer",
        "report.col.customer",
        "Customer",
        ReportColumnType::Text,
    )];
    for (i, (label_key, label)) in buckets.iter().enumerate() {
        cols.push(col(
            &format!("bucket_{i}"),
            label_key,
            label,
            ReportColumnType::Money,
        ));
    }
    cols.push(col(
        "credits",
        "report.col.credits",
        "Credits",
        ReportColumnType::Money,
    ));
    cols.push(col(
        "total",
        "report.col.total",
        "Total",
        ReportColumnType::Money,
    ));

    let lines = ageing
        .rows
        .iter()
        .map(|row| {
            let mut line = Line::new(row.customer_id.to_string())
                .put(
                    "customer",
                    text(&format!("{} · {}", row.customer_code, row.customer_name)),
                )
                .drill(
                    "customers.card",
                    &[("id", ReportValue::Int(row.customer_id))],
                );
            for i in 0..buckets.len() {
                let v = row.columns.get(i).copied().unwrap_or(0);
                line = line.put(&format!("bucket_{i}"), ReportValue::Int(v));
            }
            line.put("credits", ReportValue::Int(row.credits))
                .put("total", ReportValue::Int(row.total))
        })
        .collect();

    let mut totals = BTreeMap::new();
    for i in 0..buckets.len() {
        let v = ageing.totals.columns.get(i).copied().unwrap_or(0);
        totals.insert(format!("bucket_{i}"), ReportValue::Int(v));
    }
    totals.insert(
        "credits".to_string(),
        ReportValue::Int(ageing.totals.credits),
    );
    totals.insert("total".to_string(), ReportValue::Int(ageing.totals.total));

    let mut filters = vec![FilterLine {
        label_key: "report.filter.asOf",
        label: "As of",
        value: dmy(&as_of_text),
    }];
    // The control account is today's balance, so it only ties for today or later.
    if as_of >= today {
        filters.push(FilterLine {
            label_key: "report.filter.control",
            label: "Receivables control",
            value: money_text(ageing.control_balance),
        });
    }
    Ok(Frame {
        report: ReportId::ReceivablesAgeing,
        title_key: "rep.name.receivables_ageing",
        title: "Receivables ageing",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: as_of_text,
        filters,
        options: BTreeMap::new(),
        cols,
        lines,
        totals,
    }
    .finish())
}

/// The period of a report: the first and last business dates, inclusive. Without a
/// `from` the period is the last 30 days; without a `to` it ends today (F18-FR-001).
fn period(f: &ReportFilters, today: DateYmd) -> AppResult<(DateYmd, DateYmd)> {
    let to = match &f.to {
        Some(d) => parse_date("to", d)?,
        None => today,
    };
    let from = match &f.from {
        Some(d) => parse_date("from", d)?,
        None => to
            .add_days(-DEFAULT_REGISTER_DAYS)
            .ok_or_else(|| AppError::invalid("from", "INVALID_DATE", "Use YYYY-MM-DD"))?,
    };
    if from.is_after(to) {
        return Err(AppError::invalid(
            "from",
            "DATE_RANGE",
            "The first date is after the last date",
        ));
    }
    Ok((from, to))
}

/// The period as filter lines (`From`, `To`).
fn period_lines(from: DateYmd, to: DateYmd) -> Vec<FilterLine> {
    vec![
        FilterLine {
            label_key: "report.filter.from",
            label: "From",
            value: dmy(&from.format()),
        },
        FilterLine {
            label_key: "report.filter.to",
            label: "To",
            value: dmy(&to.format()),
        },
    ]
}

/// The active entries of a reference list as filter choices, valued by id.
fn ref_options(tx: &dyn Tx, kind: RefKind) -> AppResult<Vec<(i64, String, ReportOption)>> {
    Ok(tx
        .refdata()
        .list(kind, false)?
        .into_iter()
        .filter(|e| e.is_active)
        .filter_map(|e| {
            let id = e.id?;
            Some((
                id,
                e.name.clone(),
                ReportOption {
                    value: ReportValue::Int(id),
                    label: e.name,
                },
            ))
        })
        .collect())
}

/// The name of a chosen filter value, or `All` when none is chosen.
fn chosen(list: &[(i64, String, ReportOption)], id: Option<i64>, all: &str) -> String {
    id.and_then(|id| list.iter().find(|(i, _, _)| *i == id))
        .map_or_else(|| all.to_string(), |(_, name, _)| name.clone())
}

/// The label of a chosen id among plain filter choices (valued by id), or `all`.
fn chosen_in(options: &[ReportOption], id: Option<i64>, all: &str) -> String {
    id.and_then(|id| options.iter().find(|o| o.value == ReportValue::Int(id)))
        .map_or_else(|| all.to_string(), |o| o.label.clone())
}

/// Active suppliers as filter choices (`value` is the supplier id).
fn supplier_options(tx: &dyn Tx) -> AppResult<Vec<(i64, String, ReportOption)>> {
    Ok(tx
        .suppliers()
        .search("", false, 1_000)?
        .into_iter()
        .map(|s| {
            (
                s.id,
                s.name.clone(),
                ReportOption {
                    value: ReportValue::Int(s.id),
                    label: s.name,
                },
            )
        })
        .collect())
}

/// Option list of a choice list, without the id-name bookkeeping.
fn options_of(list: &[(i64, String, ReportOption)]) -> Vec<ReportOption> {
    list.iter().map(|(_, _, o)| o.clone()).collect()
}

/// The text of a blank name cell.
const NO_NAME: &str = "—";

fn dashboard(tx: &dyn Tx, actor: &Actor, today: DateYmd) -> AppResult<DashboardResponse> {
    let date = today.format();
    // Sales tiles: the whole shop with `reports.sales`, else the user's own day.
    let sales_scope: Option<Option<i64>> = if actor.allows(REPORTS_SALES) {
        Some(None)
    } else if actor.allows(REPORTS_SALES_OWN_DAY) {
        Some(Some(actor.user_id))
    } else {
        None
    };
    let mut tiles = Vec::new();

    if let Some(scope) = sales_scope {
        let day = tx.reports().day_sales(&date, scope)?;
        tiles.push(money_tile(
            DashboardTileKey::SalesToday,
            day.net_total,
            Some(day.on_account),
            DashboardTone::Normal,
        ));
    }
    if actor.allows(REPORTS_PROFIT) {
        let day = tx.reports().day_sales(&date, None)?;
        let returns = tx.reports().day_returns(&date, None)?;
        let profit = rules::gross_profit(
            day.net_total,
            day.cost_total,
            returns.net_total,
            returns.cost_total,
        );
        tiles.push(money_tile(
            DashboardTileKey::GrossProfit,
            profit,
            None,
            DashboardTone::Good,
        ));
    }
    if let Some(scope) = sales_scope {
        let receipts = tx.reports().day_receipts(&date, scope)?;
        tiles.push(money_tile(
            DashboardTileKey::ReceiptsToday,
            receipts.total,
            None,
            DashboardTone::Normal,
        ));
    }
    if actor.allows(CHEQUES_MANAGE) {
        // Due today or overdue: cheques dated on or before today, of which overdue.
        let (due, overdue) = tx.reports().cheques_due(&date, &date)?;
        let tone = if overdue > 0 {
            DashboardTone::Danger
        } else if due > 0 {
            DashboardTone::Warning
        } else {
            DashboardTone::Normal
        };
        tiles.push(count_tile(
            DashboardTileKey::ChequesDue,
            due,
            Some(overdue),
            tone,
        ));
    }
    if actor.allows(STOCK_VIEW) {
        let levels = tx.reports().reorder_levels()?;
        let low = levels
            .iter()
            .filter(|l| rules::is_below_reorder(l.on_hand, l.reorder_level))
            .count();
        let negative = levels.iter().filter(|l| l.on_hand < 0).count();
        tiles.push(count_tile(
            DashboardTileKey::LowStock,
            i64::try_from(low).unwrap_or(i64::MAX),
            None,
            if low > 0 {
                DashboardTone::Warning
            } else {
                DashboardTone::Normal
            },
        ));
        tiles.push(count_tile(
            DashboardTileKey::NegativeStock,
            i64::try_from(negative).unwrap_or(i64::MAX),
            None,
            if negative > 0 {
                DashboardTone::Danger
            } else {
                DashboardTone::Normal
            },
        ));
    }
    if actor.allows(REPORTS_SALES) {
        let ageing = ageing_as_of(tx, &date, &date, AgeingBasis::Due)?;
        let overdue = rules::overdue_amount(&ageing.totals.columns);
        tiles.push(money_tile(
            DashboardTileKey::OverdueReceivables,
            overdue,
            None,
            if overdue > 0 {
                DashboardTone::Danger
            } else {
                DashboardTone::Normal
            },
        ));
    }
    if actor.allows(PAYABLES_PAYMENT) {
        let through = today
            .add_days(PAYABLES_WINDOW_DAYS)
            .map_or_else(|| date.clone(), |d| d.format());
        let week: i64 = tx
            .payables()
            .all_open_items()?
            .iter()
            .filter(|i| i.amount > 0)
            .filter(|i| i.due_date.as_deref().is_some_and(|d| d <= through.as_str()))
            .map(|i| (i.amount - i.allocated).max(0))
            .sum();
        tiles.push(money_tile(
            DashboardTileKey::PayablesWeek,
            week,
            None,
            DashboardTone::Normal,
        ));
    }
    if actor.allows(REPORTS_SALES) {
        let balance = tx.receivables().control_balance()?;
        tiles.push(money_tile(
            DashboardTileKey::ReceivablesTotal,
            balance,
            None,
            DashboardTone::Normal,
        ));
    }
    if actor.allows(PAYABLES_PAYMENT) {
        let balance = tx.payables().ap_control_balance()?;
        tiles.push(money_tile(
            DashboardTileKey::PayablesTotal,
            balance,
            None,
            DashboardTone::Normal,
        ));
    }
    if actor.allows(GL_VIEW) {
        let (balance, uncleared) = cash_and_bank(tx, &date)?;
        tiles.push(money_tile(
            DashboardTileKey::CashBank,
            balance,
            Some(uncleared),
            if balance < 0 {
                DashboardTone::Danger
            } else {
                DashboardTone::Normal
            },
        ));
    }
    if let Some(scope) = sales_scope {
        let (parked, _) = tx.reports().draft_counts(scope)?;
        tiles.push(count_tile(
            DashboardTileKey::ParkedDrafts,
            parked,
            None,
            DashboardTone::Normal,
        ));
    }
    if actor.allows(STOCK_VIEW) {
        let (_, grn) = tx.reports().draft_counts(None)?;
        tiles.push(count_tile(
            DashboardTileKey::GrnDrafts,
            grn,
            None,
            DashboardTone::Normal,
        ));
    }
    if actor.allows(SETTINGS_VIEW) {
        let (value, tone, text_value) = match tx.reports().last_backup()? {
            Some(b) => (
                0,
                if b.verified {
                    DashboardTone::Good
                } else {
                    DashboardTone::Warning
                },
                b.finished_at,
            ),
            None => (0, DashboardTone::Danger, String::new()),
        };
        tiles.push(DashboardTile {
            key: DashboardTileKey::LastBackup,
            kind: DashboardTileKind::Datetime,
            value,
            text: Some(text_value),
            secondary: None,
            tone,
        });
        let problems = tx.reports().integrity_violations()?;
        let ok = problems.is_empty();
        tiles.push(DashboardTile {
            key: DashboardTileKey::Integrity,
            kind: DashboardTileKind::Text,
            value: i64::try_from(problems.len()).unwrap_or(i64::MAX),
            text: Some(if ok { "OK" } else { "FAILED" }.to_string()),
            secondary: None,
            tone: if ok {
                DashboardTone::Good
            } else {
                DashboardTone::Danger
            },
        });
    }
    Ok(DashboardResponse {
        business_date: date,
        tiles,
    })
}

/// Rows per page when a page is asked for without a size (F18-FR-001).
const DEFAULT_PAGE_SIZE: u32 = 100;
/// The largest page the screen can ask for.
const MAX_PAGE_SIZE: u32 = 500;

/// Keep one page of a report's rows (F18-FR-001). Totals and the row count stay those of
/// the whole report. Pages start at 1; a page past the end has no rows.
fn apply_page(result: &mut ReportResult, page: Option<u32>, size: Option<u32>) -> AppResult<()> {
    let page = page.unwrap_or(1);
    let size = size.unwrap_or(DEFAULT_PAGE_SIZE);
    if page == 0 {
        return Err(AppError::invalid("page", "RANGE", "Pages start at 1"));
    }
    if !(1..=MAX_PAGE_SIZE).contains(&size) {
        return Err(AppError::invalid(
            "page_size",
            "RANGE",
            "Choose 1 to 500 rows a page",
        ));
    }
    let size_us = size as usize;
    let start = (page as usize - 1).saturating_mul(size_us);
    result.rows.truncate(start.saturating_add(size_us));
    if start >= result.rows.len() {
        result.rows.clear();
    } else {
        result.rows.drain(..start);
    }
    result.page = Some(page);
    result.page_size = Some(size);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_labels_follow_the_limits() {
        let labels = bucket_labels(&[30, 60]);
        let names: Vec<&str> = labels.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(names, ["Current", "1–30", "31–60", "Over 60"]);
        // Default limits keep their translated headings.
        let default = bucket_labels(&[30, 60, 90, 120]);
        assert_eq!(default[1].0, "report.col.d1_30");
        assert_eq!(default[5].0, "report.col.d120_plus");
    }

    #[test]
    fn dates_and_run_stamps_read_naturally() {
        assert_eq!(dmy("2026-12-16"), "16-12-2026");
        assert_eq!(dmy("soon"), "soon");
        assert_eq!(run_text("2026-12-16T09:05:00+05:30"), "16-12-2026 09:05");
    }

    #[test]
    fn print_text_formats_from_integers() {
        assert_eq!(
            print_text(ReportTableKind::Money, &ReportTableCell::Int(-1_250)),
            "-12.50"
        );
        assert_eq!(
            print_text(ReportTableKind::Qty, &ReportTableCell::Int(10_500)),
            "10.500"
        );
        assert_eq!(
            print_text(ReportTableKind::Int, &ReportTableCell::Empty),
            ""
        );
    }
}
