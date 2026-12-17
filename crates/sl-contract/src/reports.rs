//! F18 reports, saved report views (presets) and the owner dashboard (F18 §3–§7).
//!
//! A report result is a column list plus rows of cells, so one viewer shows every
//! report. Cells are cents (money), thousandths (qty), basis points (pct) or text.
//! The cost and profit columns are left out, not blanked, for a user without
//! `items.view_cost` (F18-AC-004). Exports and prints show the same rows and totals
//! as the screen (F18-AC-003).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::print::RenderFormat;

/// The reports the backend serves (F18 §4). Every id is a catalogue entry. The first four
/// are the slice 5/6 reports; then the batch A sales and purchasing reports; then the
/// batch B stock, customer, supplier and mechanic reports; then batch C, the accounts and system
/// reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ReportId {
    /// F06/F07/F10 per-day summary: cash, credit, returns, cheques, card, receipts.
    DailySalesSummary,
    /// Sales invoices in a date range with the paid and on-account split.
    InvoiceRegister,
    /// Quantity and FIFO value of every stock item as of a date.
    StockValuation,
    /// Open customer balances by days past due, tied to the receivables control.
    ReceivablesAgeing,
    /// Net sales per item (sales less returns) with FIFO cost and gross profit.
    SalesByItem,
    /// Net sales per item category.
    SalesByCategory,
    /// Net sales per item make.
    SalesByMake,
    /// Net sales per customer (walk-in sales grouped as one row).
    SalesByCustomer,
    /// Net sales per salesperson.
    SalesBySalesperson,
    /// One row per invoice (and per return without an invoice) with its gross profit.
    GrossProfitByInvoice,
    /// Posted sales returns with the original invoice and the reason.
    SalesReturns,
    /// Quotation lines of the current revision with their status.
    Quotations,
    /// Insurance claim bills of the current revision.
    InsuranceBills,
    /// Lines sold below the cost floor with the approver who allowed them (F06-FR-007).
    PriceOverrideLog,
    /// Posted GRN lines: supplier price, discount, margin, selling price, cost and value.
    GrnRegister,
    /// Net purchases per supplier (GRN lines less purchase returns).
    PurchasesBySupplier,
    /// Net purchases per item.
    PurchasesByItem,
    /// Net purchases per item category.
    PurchasesByCategory,
    /// Posted purchase returns with the supplier and the reason.
    PurchaseReturns,
    /// Selling price and cost changes from GRNs and manual item edits.
    PriceChange,
    /// F18 stock: active items with selling price, make, vehicle model and bin location.
    PriceList,
    /// F18 stock: on hand and FIFO value by item, with category subtotals and item counts.
    StockBalance,
    /// F18 stock: items whose on hand is at or below the reorder level, with the suggested order.
    Reorder,
    /// F18 stock: qty sold and bought in a range, forecast = sold × cover factor, suggested order.
    SalesVelocity,
    /// F18 stock: one item's movements in a range with the running balance.
    ItemStockLedger,
    /// F18 stock: items with negative on hand as of a date, with the unfunded quantity.
    NegativeStock,
    /// F18 stock: items on hand with no sale for a number of days.
    SlowMovingStock,
    /// F18 stock: system and counted quantities of a stock count with the difference.
    StockCountVariance,
    /// F18 stock: posted stock adjustment lines in a period, with reason.
    StockAdjustmentsRegister,
    /// F18 customers: customer master list with group, credit terms and status.
    CustomerList,
    /// F18 customers: balance, overdue amount and credit limit per customer; ties to the receivables control.
    CustomerBalances,
    /// F18 customers: open receivable items as of a date with the open amount.
    OpenInvoices,
    /// F18 customers: one customer's entries in a period with opening and closing balances.
    CustomerStatement,
    /// F18 customers: posted and reversed receipts in a period.
    ReceiptsRegister,
    /// F18 customers: customers with overdue balances, with days overdue and contacts.
    OverdueFollowUp,
    /// F18 customers: post-dated cheques held, by due state.
    PostdatedChequesRegister,
    /// F18 customers: customer cheques deposited, returned or cleared.
    DepositedReturnedCheques,
    /// F18 suppliers: balance per supplier; ties to the payables control.
    SupplierBalances,
    /// F18 suppliers: suppliers with balances past due, with days overdue.
    SupplierOverdue,
    /// F18 suppliers: open owed items as of a date with the open amount.
    SupplierOutstandingInvoices,
    /// F18 suppliers: owed items by days past due, in buckets.
    SupplierAgeing,
    /// F18 suppliers: one supplier's items in a period with the running balance.
    SupplierStatement,
    /// F18 suppliers: supplier payments in a period, with allocations and status.
    PaymentsRegister,
    /// F18 suppliers: owed items due by a date, proposed for payment.
    PaymentProposal,
    /// F18 suppliers: cheques issued to suppliers by status.
    IssuedCheques,
    /// F18 mechanics: one mechanic's commission entries in a period (F15).
    CommissionStatement,
    /// F18 mechanics: sales, earned, paid and outstanding commission per mechanic (F15).
    CommissionSummary,
    /// F18 mechanics: net sales, cost and gross profit per mechanic.
    SalesByMechanic,
    /// F16 trial balance: opening, movement and closing debit and credit per account (F16-FR-050).
    TrialBalance,
    /// F16 profit and loss for a period, with an optional comparison period (F16-FR-051).
    ProfitAndLoss,
    /// F16 balance sheet as of a date, with profit not yet closed to equity (F16-FR-052).
    BalanceSheet,
    /// F16 account ledger: one account's lines in a period with the running balance (F16-FR-053).
    AccountLedger,
    /// F16 day book: every journal line in a period, in entry order (F16-FR-054).
    DayBook,
    /// F16 voucher register: every payment, receipt and transfer voucher in a period,
    /// for export (F16-FR-056).
    VoucherRegister,
    /// F16 cash book: one cash account's receipts, payments and running balance (F16-FR-030).
    CashBook,
    /// F16 bank book: one bank account's receipts, payments and running balance (F16-FR-030).
    BankBook,
    /// F16 bank reconciliation: uncleared bank lines as of a statement date, the expected statement balance and the difference (F16-FR-032).
    BankReconciliationReport,
    /// F16 monthly comparison: each account's movement in twelve months (F16-FR-055).
    MonthlyComparison,
    /// F17 output tax by tax code and rate, from sales, returns and voids (F17-FR-007).
    TaxOutput,
    /// F17 input tax by tax code and rate, from purchases and purchase returns (F17-FR-007).
    TaxInput,
    /// F17 tax summary for a period: output tax less recoverable input tax (F17-FR-007).
    TaxSummary,
    /// F21 audit log: the newest rows that match the filters (F21-FR-004).
    AuditLog,
    /// F20 backup history: every backup run, newest first (F20).
    BackupHistory,
    /// F22 data import runs: mode, status, counts and the issue count per run (F22-FR-005).
    ImportReport,
    /// Integrity checks IC-1 to IC-12: every violation found, or an OK result (F20-FR-008).
    IntegrityCheckReport,
    /// Turnover levy by levy code for a period: turnover, rate in force and levy (F17-FR-007).
    TurnoverLevy,
}

impl ReportId {
    /// Every report this build serves, in catalogue order.
    pub const ALL: [Self; 66] = [
        Self::DailySalesSummary,
        Self::InvoiceRegister,
        Self::StockValuation,
        Self::ReceivablesAgeing,
        Self::SalesByItem,
        Self::SalesByCategory,
        Self::SalesByMake,
        Self::SalesByCustomer,
        Self::SalesBySalesperson,
        Self::GrossProfitByInvoice,
        Self::SalesReturns,
        Self::Quotations,
        Self::InsuranceBills,
        Self::PriceOverrideLog,
        Self::GrnRegister,
        Self::PurchasesBySupplier,
        Self::PurchasesByItem,
        Self::PurchasesByCategory,
        Self::PurchaseReturns,
        Self::PriceChange,
        Self::PriceList,
        Self::StockBalance,
        Self::Reorder,
        Self::SalesVelocity,
        Self::ItemStockLedger,
        Self::NegativeStock,
        Self::SlowMovingStock,
        Self::StockCountVariance,
        Self::StockAdjustmentsRegister,
        Self::CustomerList,
        Self::CustomerBalances,
        Self::OpenInvoices,
        Self::CustomerStatement,
        Self::ReceiptsRegister,
        Self::OverdueFollowUp,
        Self::PostdatedChequesRegister,
        Self::DepositedReturnedCheques,
        Self::SupplierBalances,
        Self::SupplierOverdue,
        Self::SupplierOutstandingInvoices,
        Self::SupplierAgeing,
        Self::SupplierStatement,
        Self::PaymentsRegister,
        Self::PaymentProposal,
        Self::IssuedCheques,
        Self::CommissionStatement,
        Self::CommissionSummary,
        Self::SalesByMechanic,
        Self::TrialBalance,
        Self::ProfitAndLoss,
        Self::BalanceSheet,
        Self::AccountLedger,
        Self::DayBook,
        Self::VoucherRegister,
        Self::CashBook,
        Self::BankBook,
        Self::BankReconciliationReport,
        Self::MonthlyComparison,
        Self::TaxOutput,
        Self::TaxInput,
        Self::TaxSummary,
        Self::AuditLog,
        Self::BackupHistory,
        Self::ImportReport,
        Self::IntegrityCheckReport,
        Self::TurnoverLevy,
    ];

    /// The report with this wire name, if this build serves it.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == s)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DailySalesSummary => "daily_sales_summary",
            Self::InvoiceRegister => "invoice_register",
            Self::StockValuation => "stock_valuation",
            Self::ReceivablesAgeing => "receivables_ageing",
            Self::SalesByItem => "sales_by_item",
            Self::SalesByCategory => "sales_by_category",
            Self::SalesByMake => "sales_by_make",
            Self::SalesByCustomer => "sales_by_customer",
            Self::SalesBySalesperson => "sales_by_salesperson",
            Self::GrossProfitByInvoice => "gross_profit_by_invoice",
            Self::SalesReturns => "sales_returns",
            Self::Quotations => "quotations",
            Self::InsuranceBills => "insurance_bills",
            Self::PriceOverrideLog => "price_override_log",
            Self::GrnRegister => "grn_register",
            Self::PurchasesBySupplier => "purchases_by_supplier",
            Self::PurchasesByItem => "purchases_by_item",
            Self::PurchasesByCategory => "purchases_by_category",
            Self::PurchaseReturns => "purchase_returns",
            Self::PriceChange => "price_change",
            Self::PriceList => "price_list",
            Self::StockBalance => "stock_balance",
            Self::Reorder => "reorder",
            Self::SalesVelocity => "sales_velocity",
            Self::ItemStockLedger => "item_stock_ledger",
            Self::NegativeStock => "negative_stock",
            Self::SlowMovingStock => "slow_moving_stock",
            Self::StockCountVariance => "stock_count_variance",
            Self::StockAdjustmentsRegister => "stock_adjustments_register",
            Self::CustomerList => "customer_list",
            Self::CustomerBalances => "customer_balances",
            Self::OpenInvoices => "open_invoices",
            Self::CustomerStatement => "customer_statement",
            Self::ReceiptsRegister => "receipts_register",
            Self::OverdueFollowUp => "overdue_follow_up",
            Self::PostdatedChequesRegister => "postdated_cheques_register",
            Self::DepositedReturnedCheques => "deposited_returned_cheques",
            Self::SupplierBalances => "supplier_balances",
            Self::SupplierOverdue => "supplier_overdue",
            Self::SupplierOutstandingInvoices => "supplier_outstanding_invoices",
            Self::SupplierAgeing => "supplier_ageing",
            Self::SupplierStatement => "supplier_statement",
            Self::PaymentsRegister => "payments_register",
            Self::PaymentProposal => "payment_proposal",
            Self::IssuedCheques => "issued_cheques",
            Self::CommissionStatement => "commission_statement",
            Self::CommissionSummary => "commission_summary",
            Self::SalesByMechanic => "sales_by_mechanic",
            Self::TrialBalance => "trial_balance",
            Self::ProfitAndLoss => "profit_and_loss",
            Self::BalanceSheet => "balance_sheet",
            Self::AccountLedger => "account_ledger",
            Self::DayBook => "day_book",
            Self::VoucherRegister => "voucher_register",
            Self::CashBook => "cash_book",
            Self::BankBook => "bank_book",
            Self::BankReconciliationReport => "bank_reconciliation_report",
            Self::MonthlyComparison => "monthly_comparison",
            Self::TaxOutput => "tax_output",
            Self::TaxInput => "tax_input",
            Self::TaxSummary => "tax_summary",
            Self::AuditLog => "audit_log",
            Self::BackupHistory => "backup_history",
            Self::ImportReport => "import_report",
            Self::IntegrityCheckReport => "integrity_check_report",
            Self::TurnoverLevy => "turnover_levy",
        }
    }
}

/// Invoice status filter of the invoice register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReportStatusFilter {
    All,
    Posted,
    Void,
}

/// The filters of a report run. Every field is optional; a report uses the ones it
/// names and ignores the rest. Dates are `YYYY-MM-DD`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReportFilters {
    /// First business date (invoice register).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    /// Last business date (invoice register).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
    /// Balance or stock date (stock valuation, receivables ageing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub as_of: Option<String>,
    /// The business day (daily sales summary).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub date: Option<String>,
    /// A cashier whose day is shown (daily sales summary; a user with only
    /// `reports.sales.own_day` always sees their own day).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub salesperson_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mechanic_id: Option<i64>,
    /// Invoice number or customer name contains this text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<ReportStatusFilter>,
    /// Category name, matched exactly (stock valuation, sales by item).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub category: Option<String>,
    /// Item make (sales by item).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub make_id: Option<i64>,
    /// Vehicle model an item fits (sales by item).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_model_id: Option<i64>,
    /// Supplier: the GRN supplier (GRN register, purchases, purchase returns) or the
    /// item's preferred supplier (sales by item).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supplier_id: Option<i64>,
    /// Sales return reason code (`WRONG_PART`, `DEFECTIVE`, `NOT_NEEDED`, `WARRANTY`, `OTHER`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// Document status for quotations (`DRAFT`, `ISSUED`, `CONVERTED`, `CANCELLED`) and
    /// insurance bills (`DRAFT`, `ISSUED`, `CANCELLED`). `None` = every status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doc_status: Option<String>,
    /// Insurer name contains this text (insurance bills).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub insurer: Option<String>,
    /// Bin location contains this text (price list, stock balance, reorder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bin_location: Option<String>,
    /// Future periods the sales velocity forecast covers (default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cover_factor: Option<i64>,
    /// Sales velocity and reorder: only items that need an order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_order_only: Option<bool>,
    /// Slow-moving stock: days without a sale (default 90).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub days: Option<i64>,
    /// A GL account: the account ledger, the cash and bank books, the bank reconciliation
    /// (a bank account's GL account) and the statement of one account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub account_id: Option<i64>,
    /// Comparison period start (profit and loss). Give both comparison dates or neither.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub compare_from: Option<String>,
    /// Comparison period end (profit and loss).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub compare_to: Option<String>,
    /// Bank statement closing balance in cents (bank reconciliation). The report shows the
    /// difference to the expected balance when it is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub statement_balance: Option<i64>,
    /// User code the audit log shows (exact match).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub user_code: Option<String>,
    /// Audit action: exact, or a prefix ending in `.` (`auth.`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub action: Option<String>,
    /// Audit entity type (`user`, `setting`, `journal_entry`, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub entity: Option<String>,
    /// The stock count a variance report shows (default: the latest posted count).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub count_id: Option<i64>,
    /// One item (item stock ledger).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub item_id: Option<i64>,
    /// Cheque state filter: due-state for post-dated cheques (`ALL`, `DUE_TODAY`,
    /// `OVERDUE`, `NEXT_7_DAYS`); held, cleared, returned, deposited or issued for the
    /// cheque registers (`ALL` = every state).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cheque_state: Option<String>,
}

/// A report cell or total: an integer (cents, thousandths, bp or a count), text, or
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum ReportValue {
    Int(i64),
    Text(String),
    Null,
}

/// How a column is formatted and aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ReportColumnType {
    Text,
    Mono,
    /// Cents.
    Money,
    /// Thousandths.
    Qty,
    Int,
    /// Basis points.
    Pct,
    /// `YYYY-MM-DD`.
    Date,
    Status,
    Label,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportColumn {
    pub key: String,
    /// i18n key the viewer resolves with `t()`.
    pub label_key: String,
    /// Plain English label for CSV, XLSX and print output.
    pub label: String,
    #[serde(rename = "type")]
    pub kind: ReportColumnType,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportDrill {
    pub screen: String,
    pub params: BTreeMap<String, ReportValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportRow {
    pub key: String,
    pub cells: BTreeMap<String, ReportValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub drill: Option<ReportDrill>,
}

/// One line of the report header: the filter label key and its value as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportFilterSummary {
    pub label_key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportOption {
    pub value: ReportValue,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportResult {
    pub report_id: ReportId,
    pub title_key: String,
    /// Run time, `YYYY-MM-DDTHH:MM:SS` in the shop's time zone.
    pub generated_at: String,
    pub filters: Vec<ReportFilterSummary>,
    /// Filter choices that depend on the report (users, salespeople, categories).
    pub options: BTreeMap<String, Vec<ReportOption>>,
    pub columns: Vec<ReportColumn>,
    pub rows: Vec<ReportRow>,
    /// Totals by column key. Empty when the report has no totals row.
    pub totals: BTreeMap<String, ReportValue>,
    /// False without `reports.export` (F18-FR-004).
    pub can_export: bool,
    /// Rows in the whole report, before paging.
    pub total_rows: i64,
    /// The page of `rows` (1-based). Absent when every row is returned (F18-FR-001).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub page: Option<u32>,
    /// The page size of `rows`. Absent when every row is returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReportRunRequest {
    pub report_id: ReportId,
    pub filters: ReportFilters,
    /// 1-based page of the on-screen rows (F18-FR-001). Omitted with `page_size`: every row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub page: Option<u32>,
    /// Rows per page, 1 to 500 (default 100 when `page` is given). Totals always cover
    /// the whole report; export and print always write every row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub page_size: Option<u32>,
}

/// A file format for a report export (F18-FR-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReportExportFormat {
    Csv,
    Xlsx,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReportExportRequest {
    pub report_id: ReportId,
    pub filters: ReportFilters,
    pub format: ReportExportFormat,
}

/// How `content` is encoded: CSV is UTF-8 text, XLSX is the file's bytes in base64.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReportContentEncoding {
    Text,
    Base64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportExportResult {
    pub report_id: ReportId,
    pub format: ReportExportFormat,
    pub filename: String,
    pub mime: String,
    pub encoding: ReportContentEncoding,
    pub content: String,
    /// Data rows, not counting the header or totals.
    pub row_count: i64,
}

/// A dot-matrix (ESC/P) or thermal (ESC/POS) text layout of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReportPrintKind {
    DotMatrix,
    Thermal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReportPrintRequest {
    pub report_id: ReportId,
    pub filters: ReportFilters,
    /// Defaults to dot-matrix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<ReportPrintKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportPrintResponse {
    pub report_id: ReportId,
    pub format: RenderFormat,
    /// The readable text layout (control codes shown as tokens).
    pub content: String,
    pub pages: i64,
    /// Text width in characters.
    pub width: i64,
}

/// A saved filter set of one user for one report (F18-FR-005).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportPreset {
    pub id: i64,
    pub user_id: i64,
    pub report_id: ReportId,
    pub name: String,
    pub filters: ReportFilters,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReportPresetsResponse {
    /// The signed-in user's presets, every report, oldest first.
    pub presets: Vec<ReportPreset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReportPresetSaveRequest {
    pub client_request_id: String,
    pub report_id: ReportId,
    pub name: String,
    pub filters: ReportFilters,
}

/// Tile keys of the owner dashboard (F18-FR-007). Each user sees the tiles their
/// permissions allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DashboardTileKey {
    SalesToday,
    GrossProfit,
    ReceiptsToday,
    ChequesDue,
    LowStock,
    NegativeStock,
    OverdueReceivables,
    PayablesWeek,
    ReceivablesTotal,
    PayablesTotal,
    ParkedDrafts,
    GrnDrafts,
    LastBackup,
    Integrity,
    /// F16-FR-031: cash and bank balance; the secondary figure is the number of bank lines not yet cleared.
    CashBank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DashboardTileKind {
    /// Cents in `value`.
    Money,
    /// A count in `value`.
    Count,
    /// Text in `text`.
    Text,
    /// A timestamp in `text`.
    Datetime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DashboardTone {
    Normal,
    Warning,
    Danger,
    Good,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DashboardTile {
    pub key: DashboardTileKey,
    pub kind: DashboardTileKind,
    /// Cents for money tiles, a count for count tiles, 0 otherwise.
    pub value: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// A second figure: the credit part of today's sales, or the overdue count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub secondary: Option<i64>,
    pub tone: DashboardTone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DashboardResponse {
    /// The business date the figures are for (`YYYY-MM-DD`).
    pub business_date: String,
    pub tiles: Vec<DashboardTile>,
}
