//! Schema and migration tests (backend plan §3.4).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use sl_infra_sqlite::audit::{self, AuditRow};
use sl_infra_sqlite::{Db, migrations};
use std::collections::{BTreeMap, BTreeSet};

fn db() -> Db {
    Db::open_in_memory().expect("in-memory database must migrate cleanly")
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

/// A stock item (the seeded SUNDRY item, id 1, is non-stock: F05-BR-002).
const STOCK_ITEM: &str = "INSERT INTO items (id, code, description, unit, created_at, created_by)
    VALUES (2, 'MBRK CT100 01', 'Brake shoe CT100', 'PCS', '2026-12-14T10:00:00.000Z', 1)";

const MOVEMENT: &str = "INSERT INTO stock_movements
    (item_id, business_date, type, qty, unit_cost, total_cost, source_type, user_id, created_at)
    VALUES (2, '2026-12-14', 'GRN', 5000, 100, 500, 'GRN', 1, '2026-12-14T10:00:00.000Z')";

#[test]
fn migrations_apply_on_empty_db() {
    let db = db();
    db.read(|conn| {
        assert_eq!(
            migrations::current_version(conn).unwrap(),
            migrations::schema_version()
        );
        assert_eq!(migrations::schema_version(), 43);
        Ok(())
    })
    .unwrap();
}

/// Hand-kept table → columns list from backend plan §3.4 and the feature specs
/// (F01–F22 §6/§7). A schema change must update this list *and* the spec.
#[rustfmt::skip]
const SPEC_COLUMNS: &[(&str, &[&str])] = &[
    ("users", &["id", "code", "full_name", "password_hash", "pin_hash", "is_system", "failed_attempts", "locked_until", "default_printer_profile_id", "last_login_at", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("roles", &["id", "code", "name", "is_system", "allow_pin_login", "idle_minutes", "backdate_days", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("role_permissions", &["role_id", "permission"]),
    ("user_roles", &["user_id", "role_id"]),
    ("sessions", &["id", "token_hash", "user_id", "client", "started_at", "last_seen_at", "ended_at", "end_reason"]),
    ("owner_recovery", &["id", "code_hash", "created_at", "used_at"]),
    ("approvals", &["id", "token_hash", "action", "approver_id", "requested_by", "reason", "created_at", "expires_at", "used_at", "used_source_type", "used_source_id", "bound_type", "bound_id"]),
    ("idempotency_keys", &["client_request_id", "command", "user_id", "response_json", "created_at"]),
    ("company_profile", &["id", "name", "proprietor", "address1", "address2", "address3", "phone1", "phone2", "email", "br_no", "tax_reg_no", "tagline", "footer", "logo", "updated_at", "updated_by", "row_version"]),
    ("settings", &["key", "value_json", "updated_at", "updated_by"]),
    ("number_series", &["code", "prefix", "next_number", "padding", "reset_policy", "last_reset_year", "row_version"]),
    ("printer_profiles", &["id", "name", "kind", "os_printer_name", "columns", "lines_per_page", "condensed", "cut_paper", "drawer_kick", "options_json", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("document_printer_map", &["id", "doc_type", "user_id", "printer_profile_id", "copies"]),
    ("document_templates", &["id", "doc_type", "printer_kind", "name", "version", "source", "is_builtin", "is_default", "created_at", "created_by"]),
    ("print_log", &["id", "doc_type", "doc_id", "template_id", "template_version", "printer_profile_id", "user_id", "copy_no", "is_reprint", "printed_at", "status", "error"]),
    ("audit_log", &["id", "at", "user_id", "approver_id", "action", "entity_type", "entity_id", "entity_code", "summary", "diff_json", "client", "app_version", "prev_hash", "hash"]),
    ("backup_runs", &["id", "started_at", "finished_at", "kind", "file_path", "size", "sha256", "targets_json", "verified", "error", "audit_seq", "pruned_at"]),
    ("import_runs", &["id", "started_at", "finished_at", "source_path", "source_hashes_json", "mode", "counts_json", "status", "user_id"]),
    ("import_issues", &["id", "run_id", "severity", "file", "record_no", "field", "value", "problem", "action"]),
    ("categories", &["id", "name", "name_key", "short_code", "parent_id", "default_margin_bp", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("makes", &["id", "name", "name_key", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("vehicle_brands", &["id", "name", "name_key", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("vehicle_models", &["id", "brand_id", "name", "name_key", "short_code", "vehicle_type", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("countries", &["id", "name", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("units", &["code", "name", "allows_decimal", "is_active"]),
    ("banks", &["id", "code", "name", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("customer_groups", &["id", "code", "name", "default_discount_bp"]),
    ("tax_codes", &["id", "code", "name", "kind", "output_account_id", "input_account_id", "recoverable", "is_active", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("tax_rates", &["id", "tax_code_id", "effective_from", "rate_bp", "created_at", "created_by"]),
    ("document_tax_lines", &["id", "doc_type", "doc_id", "doc_line_id", "direction", "tax_code_id", "business_date", "rate_bp", "recoverable", "price_basis", "taxable_amount", "tax_amount", "created_at"]),
    ("customers", &["id", "code", "name", "address1", "address2", "address3", "city", "contact_person", "mobile", "phone", "email", "nic_br_no", "group_id", "credit_limit", "credit_days", "on_hold", "notes", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active", "tax_status", "tax_no"]),
    ("suppliers", &["id", "code", "name", "short_name", "address1", "address2", "address3", "city", "contact_person", "mobile", "phone", "email", "terms_days", "bank_name", "bank_account_no", "notes", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active", "tax_status", "tax_no"]),
    ("commission_schemes", &["id", "name", "type", "base", "include_non_stock", "payable_on", "default_rate_bp", "is_active", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("commission_rules", &["id", "scheme_id", "category_id", "make_id", "item_id", "rate_bp", "fixed_amount"]),
    ("commission_tiers", &["id", "scheme_id", "from_amount", "to_amount", "rate_bp", "fixed_amount"]),
    ("commission_entries", &["id", "mechanic_id", "scheme_id", "invoice_id", "kind", "source_type", "source_id", "doc_no", "business_date", "tier_month", "base_amount", "amount", "status", "payment_id", "paid_at", "journal_entry_id", "created_at", "created_by"]),
    ("commission_payments", &["id", "number", "business_date", "mechanic_id", "amount", "method", "cash_account_id", "bank_account_id", "cheque_id", "entry_count", "journal_entry_id", "notes", "client_request_id", "printed_count", "created_at", "created_by"]),
    ("commission_payment_reversals", &["id", "payment_id", "business_date", "reason", "journal_entry_id", "client_request_id", "created_at", "created_by"]),
    ("commission_payment_reversal_entries", &["reversal_id", "entry_id"]),
    ("mechanics", &["id", "code", "name", "garage_name", "area", "mobile", "nic", "scheme_id", "customer_id", "notes", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("items", &["id", "code", "part_no", "description", "make_id", "category_id", "country_id", "unit", "is_stock", "bin_location", "selling_price", "min_price", "last_cost", "last_supplier_price", "last_supplier_discount_bp", "margin_bp", "preferred_supplier_id", "last_supplier_id", "reorder_level", "reorder_qty", "tax_code_id", "notes", "is_sundry", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("item_barcodes", &["id", "item_id", "barcode", "kind", "is_primary"]),
    ("item_fitments", &["id", "item_id", "vehicle_brand_id", "vehicle_model_id", "is_universal"]),
    ("item_equivalents", &["item_id_a", "item_id_b", "note"]),
    ("item_price_history", &["id", "item_id", "changed_at", "changed_by", "field", "old_value", "new_value", "source", "source_id"]),
    ("items_fts", &["code", "part_no", "description", "make", "category", "vehicles", "bin_location", "barcodes"]),
    ("stock_movements", &["id", "item_id", "business_date", "type", "qty", "unit_cost", "total_cost", "unit_price", "source_type", "source_id", "source_line_id", "party_name", "user_id", "reversal_of_id", "created_at", "settlement_cost"]),
    ("stock_balances", &["item_id", "qty", "value", "last_in_date", "last_out_date", "value_e4"]),
    ("cost_layers", &["id", "item_id", "business_date", "source_movement_id", "unit_cost", "qty_in", "qty_remaining"]),
    ("cost_layer_consumptions", &["id", "movement_id", "layer_id", "qty", "unit_cost", "unit_cost_e4", "is_unfunded", "settled_by_layer_id", "settled_at"]),
    ("sales_invoices", &["id", "number", "business_date", "status", "customer_id", "customer_name", "customer_address", "customer_phone", "salesperson_user_id", "mechanic_id", "gross", "line_discount_total", "invoice_discount", "tax_total", "rounding", "net_total", "paid_total", "on_account", "change_given", "cost_total", "vehicle_no", "notes", "posted_at", "posted_by", "printed_count", "void_reason", "voided_by", "voided_at", "approval_id", "client_request_id", "created_at", "created_by", "journal_entry_id", "void_journal_entry_id"]),
    ("sales_invoice_lines", &["id", "invoice_id", "line_no", "item_id", "item_code", "description", "qty", "unit", "unit_price", "discount_bp", "discount_amount", "net_unit_price", "amount", "tax_code_id", "tax_amount", "cost_amount", "stock_movement_id", "approval_id", "price_reason"]),
    ("sales_tenders", &["id", "invoice_id", "kind", "amount", "cheque_id", "reference", "bank_id", "branch", "cheque_no", "cheque_date"]),
    ("sales_drafts", &["id", "user_id", "kind", "payload_json", "updated_at"]),
    ("cheques", &["id", "direction", "status", "customer_id", "supplier_id", "payee", "bank_id", "branch", "cheque_no", "cheque_date", "amount", "source_type", "source_id", "bank_account_id", "deposit_id", "cleared_date", "bank_reconciliation_id", "return_reason", "charges", "notes", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("cheque_events", &["id", "cheque_id", "event", "business_date", "at", "user_id", "deposit_id", "journal_entry_id", "ar_entry_id", "return_reason", "charges", "recovered", "reason"]),
    ("bank_deposits", &["id", "number", "status", "business_date", "bank_account_id", "cash_account_id", "cheque_total", "cash_total", "approval_id", "journal_entry_id", "notes", "client_request_id", "printed_count", "posted_at", "posted_by", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("bank_deposit_cheques", &["id", "deposit_id", "cheque_id"]),
    ("ar_entries", &["id", "customer_id", "business_date", "due_date", "doc_type", "doc_id", "doc_no", "amount", "created_at", "created_by"]),
    ("ar_allocations", &["id", "debit_entry_id", "credit_entry_id", "amount", "discount_amount", "source_type", "source_id", "business_date", "allocated_at", "allocated_by"]),
    ("receipts", &["id", "number", "status", "business_date", "customer_id", "customer_name", "tender_total", "allocated_total", "advance_amount", "settlement_discount", "notes", "journal_entry_id", "reversal_journal_entry_id", "reversal_reason", "reversed_at", "reversed_by", "client_request_id", "printed_count", "posted_at", "posted_by", "created_at", "created_by"]),
    ("receipt_tenders", &["id", "receipt_id", "kind", "amount", "cheque_id", "reference"]),
    ("sales_returns", &["id", "number", "status", "business_date", "original_invoice_id", "customer_id", "customer_name", "reason_code", "reason_note", "refund_method", "refund_amount", "net_total", "cost_total", "exchange_invoice_id", "approval_id", "journal_entry_id", "client_request_id", "printed_count", "posted_at", "posted_by", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("sales_return_lines", &["id", "return_id", "line_no", "original_line_id", "item_id", "description", "is_stock", "qty", "unit_price", "net_unit_price", "amount", "condition", "unit_cost", "cost_amount", "stock_movement_id", "write_off_movement_id", "tax_code_id", "tax_amount"]),
    ("grns", &["id", "number", "business_date", "supplier_id", "supplier_name", "supplier_invoice_no", "supplier_invoice_date", "supplier_invoice_total", "payment_type", "gross", "discount_total", "net_total", "extra_cost_total", "tax_total", "grand_total", "status", "notes", "posted_at", "posted_by", "printed_count", "client_request_id", "created_at", "created_by", "journal_entry_id", "reversal_journal_entry_id", "reversed_at", "reversed_by", "reversal_reason"]),
    ("purchase_returns", &["id", "number", "status", "business_date", "supplier_id", "supplier_name", "original_grn_id", "reason", "refund_type", "total", "journal_entry_id", "notes", "printed_count", "client_request_id", "created_at", "created_by", "updated_at", "updated_by", "posted_at", "posted_by", "row_version"]),
    ("purchase_return_lines", &["id", "return_id", "line_no", "grn_line_id", "item_id", "qty", "unit_cost", "value", "stock_movement_id", "tax_code_id", "tax_amount"]),
    ("ap_entries", &["id", "supplier_id", "business_date", "due_date", "doc_type", "doc_id", "doc_no", "supplier_invoice_no", "amount", "created_at", "created_by"]),
    ("supplier_payments", &["id", "number", "status", "business_date", "supplier_id", "supplier_name", "method", "cash_account_id", "bank_account_id", "cheque_id", "amount", "allocated_total", "advance_amount", "ledger_entry_id", "reversal_entry_id", "notes", "journal_entry_id", "reversal_journal_entry_id", "reversal_reason", "reversed_at", "reversed_by", "client_request_id", "printed_count", "posted_at", "posted_by", "created_at", "created_by"]),
    ("supplier_bills", &["id", "number", "business_date", "due_date", "supplier_id", "supplier_name", "supplier_invoice_no", "total", "ap_entry_id", "journal_entry_id", "notes", "client_request_id", "printed_count", "created_at", "created_by"]),
    ("supplier_bill_lines", &["id", "bill_id", "line_no", "description", "gl_account_id", "amount"]),
    ("report_presets", &["id", "user_id", "report_id", "name", "filters_json", "created_at"]),
    ("supplier_notes", &["id", "number", "kind", "business_date", "supplier_id", "supplier_name", "reason", "total", "ap_entry_id", "journal_entry_id", "client_request_id", "printed_count", "created_at", "created_by"]),
    ("supplier_note_lines", &["id", "note_id", "line_no", "owed_entry_id", "description", "gl_account_id", "amount"]),
    ("customer_notes", &["id", "number", "kind", "source", "business_date", "customer_id", "customer_name", "reason", "total", "ar_entry_id", "journal_entry_id", "client_request_id", "printed_count", "created_at", "created_by"]),
    ("customer_note_lines", &["id", "note_id", "line_no", "debit_entry_id", "description", "gl_account_id", "amount"]),
    ("ap_allocations", &["id", "owed_entry_id", "settle_entry_id", "amount", "source_type", "source_id", "business_date", "allocated_at", "allocated_by"]),
    ("grn_lines", &["id", "grn_id", "line_no", "item_id", "qty", "supplier_price", "discount_bp", "unit_cost", "landed_unit_cost", "margin_bp", "selling_price", "update_price", "previous_selling_price", "value", "label_qty", "tax_code_id", "stock_movement_id", "extra_cost_share", "tax_amount"]),
    ("grn_extra_costs", &["id", "grn_id", "description", "amount", "payable_to", "payee_supplier_id", "gl_account_id"]),
    ("gl_accounts", &["id", "code", "name", "type", "sub_type", "parent_id", "is_control", "control_kind", "is_cash", "is_bank", "allow_manual", "is_active", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("cash_accounts", &["id", "name", "gl_account_id", "is_active", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("bank_accounts", &["id", "name", "bank_id", "branch", "account_no", "gl_account_id", "next_cheque_no", "is_active", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("bank_reconciliations", &["id", "bank_account_id", "statement_date", "statement_balance", "book_balance", "status", "expected_balance", "difference", "difference_reason", "cleared_count", "finished_at", "finished_by", "cancelled_at", "cancelled_by", "created_at", "created_by"]),
    ("bank_reconciliation_items", &["reconciliation_id", "journal_line_id", "cleared"]),
    ("recurring_voucher_templates", &["id", "code", "name", "kind", "method", "cash_account_id", "bank_account_id", "payee", "day_of_month", "start_period", "end_period", "is_active", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("recurring_voucher_lines", &["id", "template_id", "line_no", "account_id", "description", "amount"]),
    ("recurring_voucher_instances", &["id", "template_id", "period", "due_date", "status", "gl_voucher_id", "skip_reason", "created_at", "created_by", "decided_at", "decided_by"]),
    ("fiscal_years", &["id", "name", "start_date", "end_date", "status", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("gl_periods", &["id", "fiscal_year_id", "period_no", "start_date", "end_date", "status", "closed_by", "closed_at", "reopened_by", "reopened_at", "reopen_reason", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("journal_entries", &["id", "number", "business_date", "period_id", "source_type", "source_id", "narration", "status", "reversal_of_id", "created_by", "created_at"]),
    ("journal_lines", &["id", "entry_id", "line_no", "account_id", "debit", "credit", "description", "party_type", "party_id", "bank_reconciliation_id", "cleared_date"]),
    ("journal_scheduled_reversals", &["id", "entry_id", "reversal_date", "status", "reversal_entry_id", "scheduled_by", "scheduled_at", "settled_at"]),
    ("posting_map", &["id", "event_key", "qualifier", "account_id", "updated_at", "updated_by"]),
    ("gl_vouchers", &["id", "number", "kind", "method", "business_date", "cash_account_id", "bank_account_id", "to_cash_account_id", "to_bank_account_id", "cheque_no", "payee", "narration", "total", "status", "journal_entry_id", "created_at", "created_by"]),
    ("gl_voucher_lines", &["voucher_id", "line_no", "account_id", "description", "amount"]),
    ("grn_drafts", &["id", "user_id", "kind", "payload_json", "updated_at"]),
    ("label_templates", &["id", "name", "kind", "layout_json", "version", "is_builtin", "is_default", "created_at", "created_by", "updated_at", "updated_by", "row_version", "is_active"]),
    ("label_jobs", &["id", "created_at", "user_id", "template_id", "source_type", "source_id", "start_position", "total_labels", "printed_at", "printer_profile_id", "status", "requested_start_position"]),
    ("label_job_lines", &["id", "job_id", "line_no", "item_id", "qty", "printed_values_json"]),
    ("label_sheet_state", &["template_id", "next_position"]),
    ("unfunded_settlements", &["id", "consumption_id", "inbound_movement_id", "layer_id", "qty", "provisional_unit_cost", "actual_unit_cost", "created_at"]),
    ("stock_counts", &["id", "number", "mode", "status", "business_date", "scope_json", "zero_uncounted", "note", "snapshot_at", "created_at", "created_by", "posted_at", "posted_by", "cancelled_at", "cancelled_by", "row_version"]),
    ("stock_count_lines", &["id", "count_id", "line_no", "item_id", "system_qty", "counted_qty", "unit_cost", "counted_by", "counted_at", "note", "approval_id"]),
    ("stock_adjustments", &["id", "number", "reason", "status", "business_date", "note", "created_at", "created_by", "updated_at", "updated_by", "posted_at", "posted_by", "row_version"]),
    ("stock_adjustment_lines", &["id", "adjustment_id", "line_no", "item_id", "qty", "unit_cost", "note", "stock_movement_id"]),
    ("cash_ups", &["id", "business_date", "user_id", "expected_cash", "counted_cash", "difference", "denominations_json", "note", "approval_id", "approved_by", "journal_entry_id", "client_request_id", "posted_at", "posted_by"]),
    ("quotations", &["id", "number", "kind", "revision", "status", "business_date", "valid_until", "customer_id", "customer_name", "customer_address", "customer_phone", "salesperson_user_id", "mechanic_id", "gross", "discount", "net_total", "notes", "superseded_by", "cancel_reason", "cancelled_at", "cancelled_by", "issued_at", "issued_by", "printed_count", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("quotation_lines", &["id", "quotation_id", "line_no", "item_id", "item_code", "description", "unit", "qty", "unit_price", "discount_bp", "discount_amount", "net_unit_price", "amount", "price_reason", "converted_qty"]),
    ("quotation_invoice_links", &["id", "quotation_id", "quotation_line_id", "invoice_id", "qty", "created_at", "created_by"]),
    ("insurance_bills", &["id", "number", "revision", "status", "business_date", "customer_id", "claimant_name", "claimant_address", "claimant_phone", "insurer_name", "policy_no", "claim_no", "vehicle_no", "vehicle_model", "salesperson_user_id", "gross", "discount", "net_total", "notes", "superseded_by", "cancel_reason", "cancelled_at", "cancelled_by", "issued_at", "issued_by", "printed_count", "created_at", "created_by", "updated_at", "updated_by", "row_version"]),
    ("insurance_bill_lines", &["id", "bill_id", "line_no", "item_id", "item_code", "description", "unit", "qty", "unit_price", "discount_bp", "discount_amount", "net_unit_price", "amount", "price_reason"]),
    ("insurance_bill_invoice_links", &["id", "bill_id", "invoice_id", "created_at", "created_by"]),
];

#[test]
fn schema_matches_spec_columns() {
    let db = db();
    db.read(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table'
                   AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'items_fts_%'",
            )
            .unwrap();
        let actual_tables: BTreeSet<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        let spec_tables: BTreeSet<String> =
            SPEC_COLUMNS.iter().map(|(t, _)| (*t).to_string()).collect();
        assert_eq!(
            actual_tables, spec_tables,
            "table set differs from the spec list"
        );

        for (table, spec_cols) in SPEC_COLUMNS {
            let mut stmt = conn
                .prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
                .unwrap();
            let cols: Vec<String> = stmt
                .query_map([table], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            assert_eq!(
                cols, *spec_cols,
                "columns of `{table}` differ from the spec list"
            );
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn seeded_counts_match() {
    let db = db();
    db.read(|conn| {
        assert_eq!(count(conn, "SELECT count(*) FROM users"), 1); // SYSTEM
        assert_eq!(count(conn, "SELECT count(*) FROM roles"), 5);
        assert_eq!(count(conn, "SELECT count(*) FROM units"), 7);
        assert_eq!(count(conn, "SELECT count(*) FROM number_series"), 23);
        assert_eq!(count(conn, "SELECT count(*) FROM banks"), 20);
        assert_eq!(count(conn, "SELECT count(*) FROM customer_groups"), 4);
        assert_eq!(count(conn, "SELECT count(*) FROM label_templates"), 3);
        assert_eq!(
            count(conn, "SELECT count(*) FROM role_permissions"),
            116 + 8 + 4 + 4 + 4 + 2 + 1 + 3 + 3 + 2 + 1 // F22 (0043): masters.import for Owner; F10 (0036): receivables.write_off for Owner and Manager; F16 (0033): gl.bank.reconcile for Owner, Manager and Accountant; F20 (0032): integrity.run for Owner and Manager, maintenance.run for Owner; F15 (0026): commission.schemes for Owner; F13: stock.receive.post and stock.receive.reverse for Owner and Manager; F06 (0022): discount_above_max and draft.view_all for Owner and Manager; F10 (0023): receipt.reverse and receipt.discount for Owner and Manager; F11 (0024): cheques.deposit.early for Owner and Manager
        );

        // The reserved SYSTEM user has no secrets and is marked as a system user.
        let system: (i64, bool, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT id, is_system, password_hash, pin_hash FROM users WHERE code = 'SYSTEM'",
                [],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? == 1, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(system.0, 1);
        assert!(system.1);
        assert_eq!(system.2, None);
        assert_eq!(system.3, None);
        Ok(())
    })
    .unwrap();
}

/// users-and-roles §2, with the two "◐" entries split into their own permission
/// and implied by the full one (customers.edit ⇒ customers.create,
/// reports.sales ⇒ reports.sales.own_day). O/M/C/S/A = Owner, Manager, Cashier,
/// Storekeeper, Accountant. Wildcards are stored literally.
const PERMISSION_MATRIX: &[(&str, &str)] = &[
    ("sales.invoice.create", "OMC"),
    ("sales.invoice.price_below_cost", "OM"),
    ("sales.invoice.void", "OM"),
    ("sales.cash_up.approve", "OM"),
    ("sales.return.create", "OMC"),
    ("sales.return.without_invoice", "OM"),
    ("sales.quotation.*", "OMC"),
    ("sales.insurance_bill.*", "OMC"),
    ("sales.reprint", "OMCA"),
    ("sales.invoice.discount_above_max", "OM"),
    ("sales.draft.view_all", "OM"),
    ("items.view_cost", "OMSA"),
    ("items.edit", "OMS"),
    ("items.edit_price", "OM"),
    ("items.last_cost.approve", "O"),
    ("stock.receive", "OMS"),
    ("stock.count", "OMS"),
    ("stock.adjust.approve", "OM"),
    ("stock.view", "OMSA"),
    ("stock.adjust", "OMS"),
    ("stock.opening.approve", "O"),
    ("stock.receive.post", "OM"),
    ("stock.receive.reverse", "OM"),
    ("labels.print", "OMCS"),
    ("customers.edit", "OMA"),
    ("customers.create", "OMCA"),
    ("receivables.receipt", "OMCA"),
    ("receivables.adjust", "OMA"),
    ("receivables.receipt.reverse", "OM"),
    ("receivables.receipt.discount", "OM"),
    ("receivables.write_off", "OM"),
    ("cheques.manage", "OMA"),
    ("cheques.deposit.early", "OM"),
    ("suppliers.edit", "OMSA"),
    ("payables.payment", "OMA"),
    ("payables.adjust", "OMA"),
    ("mechanics.manage", "OMA"),
    ("commission.pay", "OMA"),
    ("commission.schemes", "O"),
    ("gl.voucher", "OA"),
    ("gl.journal", "OA"),
    ("gl.period.close", "OA"),
    ("gl.year.close", "O"),
    ("documents.backdate", "OMA"),
    ("reports.sales", "OMA"),
    ("reports.sales.own_day", "OMCA"),
    ("reports.profit", "OMA"),
    ("reports.export", "OMA"),
    ("settings.*", "O"),
    ("users.*", "O"),
    ("roles.*", "O"),
    ("backup.run", "OMCSA"),
    ("backup.restore", "O"),
    ("integrity.run", "OM"),
    ("maintenance.run", "O"),
    ("audit.view", "O"),
    ("masters.import", "O"), // F22 (0043)
    ("gl.view", "OA"),
    ("gl.accounts.manage", "O"),
    ("gl.period.reopen", "O"),
    ("gl.bank.reconcile", "OMA"),
];

#[test]
fn roles_seed_matches_permission_matrix() {
    let role_code = |c: char| match c {
        'O' => "OWNER",
        'M' => "MANAGER",
        'C' => "CASHIER",
        'S' => "STOREKEEPER",
        'A' => "ACCOUNTANT",
        _ => unreachable!(),
    };
    let mut expected: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for code in ["OWNER", "MANAGER", "CASHIER", "STOREKEEPER", "ACCOUNTANT"] {
        expected.insert(code, BTreeSet::new());
    }
    for (perm, roles) in PERMISSION_MATRIX {
        for c in roles.chars() {
            expected
                .get_mut(role_code(c))
                .unwrap()
                .insert((*perm).to_string());
        }
    }

    let db = db();
    db.read(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT r.code, rp.permission FROM role_permissions rp
                 JOIN roles r ON r.id = rp.role_id WHERE r.is_system = 1",
            )
            .unwrap();
        let mut actual: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .unwrap();
        for row in rows {
            let (code, perm) = row.unwrap();
            actual.entry(code).or_default().insert(perm);
        }
        for (code, perms) in &expected {
            assert_eq!(
                actual.get(*code),
                Some(perms),
                "permissions of role {code} differ from the matrix"
            );
        }
        assert_eq!(actual.len(), expected.len());

        // Implications hold for every role, not just the seeded ones.
        assert_eq!(
            count(
                conn,
                "SELECT count(*) FROM role_permissions a WHERE a.permission = 'customers.edit'
                   AND NOT EXISTS (SELECT 1 FROM role_permissions b
                                   WHERE b.role_id = a.role_id AND b.permission = 'customers.create')"
            ),
            0
        );
        assert_eq!(
            count(
                conn,
                "SELECT count(*) FROM role_permissions a WHERE a.permission = 'reports.sales'
                   AND NOT EXISTS (SELECT 1 FROM role_permissions b
                                   WHERE b.role_id = a.role_id AND b.permission = 'reports.sales.own_day')"
            ),
            0
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn foreign_key_check_clean() {
    let db = db();
    db.read(|conn| {
        let problems: i64 = count(conn, "SELECT count(*) FROM pragma_foreign_key_check");
        assert_eq!(
            problems, 0,
            "foreign_key_check must be clean after migration"
        );
        Ok(())
    })
    .unwrap();
}

fn audit_row(action: &str) -> AuditRow<'_> {
    AuditRow {
        at: "2026-12-14T10:00:00.000Z",
        user_id: 1,
        approver_id: None,
        action,
        entity_type: Some("item"),
        entity_id: Some(2),
        entity_code: None,
        summary: None,
        diff_json: None,
        client: None,
        app_version: None,
    }
}

#[test]
fn f21_ac_002_update_audit_log_aborts() {
    let db = db();
    db.write(|conn| {
        let id = audit::insert(conn, audit_row("test"))?;
        audit::insert(conn, audit_row("second"))?;
        assert_eq!(audit::verify_chain(conn)?, None);

        assert!(
            conn.execute(
                "UPDATE audit_log SET action = 'tampered' WHERE id = ?1",
                [id]
            )
            .is_err()
        );
        assert!(
            conn.execute("DELETE FROM audit_log WHERE id = ?1", [id])
                .is_err()
        );
        // REPLACE over an existing row is refused too.
        assert!(
            conn.execute(
                "INSERT OR REPLACE INTO audit_log (id, at, user_id, action, hash)
                 VALUES (?1, '2026-12-14T10:00:00.000Z', 1, 'x', zeroblob(32))",
                [id],
            )
            .is_err()
        );
        assert_eq!(audit::verify_chain(conn)?, None);
        Ok(())
    })
    .unwrap();
}

#[test]
fn f21_fr_003_audit_row_without_hash_refused() {
    let db = db();
    db.write(|conn| {
        assert!(conn
            .execute(
                "INSERT INTO audit_log (at, user_id, action) VALUES ('2026-12-14T10:00:00.000Z', 1, 'test')",
                [],
            )
            .is_err());
        assert!(conn
            .execute(
                "INSERT INTO audit_log (at, user_id, action, hash) VALUES ('2026-12-14T10:00:00.000Z', 1, 'test', x'00')",
                [],
            )
            .is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn f05_fr_005_update_stock_movement_aborts() {
    let db = db();
    db.write(|conn| {
        conn.execute(STOCK_ITEM, []).unwrap();
        conn.execute(MOVEMENT, []).unwrap();
        let id = conn.last_insert_rowid();
        assert!(conn
            .execute("UPDATE stock_movements SET qty = 6000 WHERE id = ?1", [id])
            .is_err());
        assert!(conn
            .execute("DELETE FROM stock_movements WHERE id = ?1", [id])
            .is_err());
        assert!(conn
            .execute(
                "INSERT OR REPLACE INTO stock_movements
                     (id, item_id, business_date, type, qty, unit_cost, total_cost, source_type, user_id, created_at)
                 VALUES (?1, 2, '2026-12-14', 'GRN', 1000, 1, 1, 'GRN', 1, '2026-12-14T10:00:00.000Z')",
                [id],
            )
            .is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn f05_movement_reversed_at_most_once() {
    let db = db();
    db.write(|conn| {
        conn.execute(STOCK_ITEM, []).unwrap();
        conn.execute(MOVEMENT, []).unwrap();
        let id = conn.last_insert_rowid();
        let reversal = "INSERT INTO stock_movements
            (item_id, business_date, type, qty, unit_cost, total_cost, source_type, user_id, reversal_of_id, created_at)
            VALUES (2, '2026-12-14', 'REVERSAL', -5000, 100, -500, 'GRN', 1, ?1, '2026-12-14T10:01:00.000Z')";
        conn.execute(reversal, [id]).unwrap();
        assert!(conn.execute(reversal, [id]).is_err());
        assert!(conn
            .execute(&reversal.replace("INSERT", "INSERT OR REPLACE"), [id])
            .is_err());
        assert_eq!(count(conn, "SELECT count(*) FROM stock_movements"), 2);
        Ok(())
    })
    .unwrap();
}

#[test]
fn f05_cost_layer_only_qty_remaining_changes() {
    let db = db();
    db.write(|conn| {
        conn.execute(STOCK_ITEM, []).unwrap();
        conn.execute(MOVEMENT, []).unwrap();
        let mv = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO cost_layers (item_id, business_date, source_movement_id, unit_cost, qty_in, qty_remaining)
             VALUES (2, '2026-12-14', ?1, 100, 5000, 5000)",
            [mv],
        )
        .unwrap();
        let layer = conn.last_insert_rowid();
        assert!(conn
            .execute("UPDATE cost_layers SET qty_remaining = 3000 WHERE id = ?1", [layer])
            .is_ok());
        assert!(conn
            .execute("UPDATE cost_layers SET unit_cost = 1 WHERE id = ?1", [layer])
            .is_err());
        assert!(conn
            .execute("UPDATE cost_layers SET qty_in = 9000 WHERE id = ?1", [layer])
            .is_err());
        assert!(conn.execute("DELETE FROM cost_layers WHERE id = ?1", [layer]).is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn f05_consumption_settled_once() {
    let db = db();
    db.write(|conn| {
        conn.execute(STOCK_ITEM, []).unwrap();
        conn.execute(MOVEMENT, []).unwrap();
        let mv = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO cost_layers (item_id, business_date, source_movement_id, unit_cost, qty_in, qty_remaining)
             VALUES (2, '2026-12-14', ?1, 100, 5000, 5000)",
            [mv],
        )
        .unwrap();
        let layer = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO cost_layer_consumptions (movement_id, layer_id, qty, unit_cost, unit_cost_e4, is_unfunded)
             VALUES (?1, NULL, 1000, 100, 1000000, 1)",
            [mv],
        )
        .unwrap();
        let c = conn.last_insert_rowid();

        // Settling needs both columns together.
        assert!(conn
            .execute(
                "UPDATE cost_layer_consumptions SET settled_by_layer_id = ?1 WHERE id = ?2",
                [layer, c],
            )
            .is_err());
        assert!(conn
            .execute(
                "UPDATE cost_layer_consumptions SET settled_by_layer_id = ?1, settled_at = '2026-12-15T09:00:00.000Z' WHERE id = ?2",
                [layer, c],
            )
            .is_ok());
        // Once settled, never again.
        assert!(conn
            .execute(
                "UPDATE cost_layer_consumptions SET settled_at = '2026-12-16T09:00:00.000Z' WHERE id = ?1",
                [c],
            )
            .is_err());
        assert!(conn
            .execute("UPDATE cost_layer_consumptions SET id = 99 WHERE id = ?1", [c])
            .is_err());
        assert!(conn
            .execute("UPDATE cost_layer_consumptions SET qty = 1 WHERE id = ?1", [c])
            .is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn f04_price_history_append_only() {
    let db = db();
    db.write(|conn| {
        conn.execute(
            "INSERT INTO item_price_history (item_id, changed_at, changed_by, field, source)
             VALUES (1, '2026-12-14T10:00:00.000Z', 1, 'SELLING_PRICE', 'MANUAL')",
            [],
        )
        .unwrap();
        assert!(
            conn.execute(
                "UPDATE item_price_history SET source = 'BULK' WHERE source = 'MANUAL'",
                [],
            )
            .is_err()
        );
        assert!(
            conn.execute("DELETE FROM item_price_history WHERE source = 'MANUAL'", [])
                .is_err()
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn f03_fr_005_name_key_is_unique() {
    let db = db();
    db.write(|conn| {
        let ins = "INSERT INTO categories (name, name_key, created_at, created_by)
                   VALUES (?1, ?2, '2026-12-14T10:00:00.000Z', 1)";
        conn.execute(ins, ["Clutch", "clutch"]).unwrap();
        assert!(conn.execute(ins, ["CLUTCH", "clutch"]).is_err());

        let ins = "INSERT INTO makes (name, name_key, created_at, created_by)
                   VALUES (?1, ?2, '2026-12-14T10:00:00.000Z', 1)";
        conn.execute(ins, ["Honda", "honda"]).unwrap();
        assert!(conn.execute(ins, ["HONDA", "honda"]).is_err());

        let ins = "INSERT INTO vehicle_brands (name, name_key, created_at, created_by)
                   VALUES (?1, ?2, '2026-12-14T10:00:00.000Z', 1)";
        conn.execute(ins, ["Bajaj", "bajaj"]).unwrap();
        assert!(conn.execute(ins, ["BAJAJ", "bajaj"]).is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn f04_fr_011_sundry_item_is_searchable() {
    let db = db();
    db.read(|conn| {
        let id: i64 = conn
            .query_row(
                "SELECT rowid FROM items_fts WHERE items_fts MATCH '\"sund\"*'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(id, 1);
        Ok(())
    })
    .unwrap();
}

#[test]
fn hot_paths_use_indexes() {
    let db = db();
    db.read(|conn| {
        for (sql, index) in [
            (
                "SELECT * FROM stock_movements WHERE item_id = 2 ORDER BY business_date, id",
                "idx_stock_movements_item_date",
            ),
            (
                "SELECT * FROM sales_invoice_lines WHERE invoice_id = 1",
                "idx_sales_invoice_lines_invoice_line",
            ),
            (
                "SELECT * FROM grn_lines WHERE grn_id = 1",
                "idx_grn_lines_grn_line",
            ),
            (
                "SELECT * FROM audit_log WHERE entity_type = 'item' AND entity_id = 2",
                "idx_audit_log_entity",
            ),
        ] {
            let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let plan: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(3))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            assert!(
                plan.iter().any(|p| p.contains(index)),
                "`{sql}` does not use {index}: {plan:?}"
            );
        }
        Ok(())
    })
    .unwrap();
}
