//! Posted documents are immutable (rule 3, F06, F13-FR-012; migration 0013).
//!
//! Each test posts a document through the DRAFT → POSTED flow, then tries every
//! forbidden mutation and expects the database to refuse it.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use sl_infra_sqlite::Db;

const TS: &str = "2026-12-14T10:00:00.000Z";

fn refused(conn: &Connection, sql: &str) {
    assert!(conn.execute(sql, []).is_err(), "should be refused: {sql}");
}

fn allowed(conn: &Connection, sql: &str) {
    if let Err(e) = conn.execute(sql, []) {
        panic!("should be allowed: {sql}: {e}");
    }
}

fn snapshot(conn: &Connection, table: &str, id: i64) -> String {
    let mut stmt = conn
        .prepare(&format!("SELECT * FROM {table} WHERE id = {id}"))
        .unwrap();
    let n = stmt.column_count();
    stmt.query_row([], |r| {
        Ok((0..n)
            .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
            .collect::<Vec<_>>()
            .join("|"))
    })
    .unwrap()
}

fn setup() -> Db {
    let db = Db::open_in_memory().unwrap();
    db.write(|c| {
        c.execute_batch(&format!(
            "INSERT INTO items (id, code, description, unit, created_at, created_by)
                 VALUES (2, 'MBRK CT100 01', 'Brake shoe CT100', 'PCS', '{TS}', 1);
             INSERT INTO suppliers (id, code, name, created_at, created_by)
                 VALUES (1, 'SUP001', 'Parts Supplier', '{TS}', 1);"
        ))?;
        Ok(())
    })
    .unwrap();
    db
}

const INV_LINE: &str = "INSERT INTO sales_invoice_lines
    (invoice_id, line_no, item_id, item_code, description, qty, unit, unit_price, net_unit_price, amount)
    VALUES (1, 1, 2, 'MBRK CT100 01', 'Brake shoe CT100', 1000, 'PCS', 5000, 5000, 5000)";
const INV_LINE_2: &str = "INSERT INTO sales_invoice_lines
    (invoice_id, line_no, item_id, item_code, description, qty, unit, unit_price, net_unit_price, amount)
    VALUES (1, 2, 2, 'MBRK CT100 01', 'Brake shoe CT100', 1000, 'PCS', 5000, 5000, 5000)";
const INV_TENDER: &str =
    "INSERT INTO sales_tenders (invoice_id, kind, amount) VALUES (1, 'CASH', 5000)";

/// Insert a DRAFT invoice (id 1) with one line and tender, then post it.
fn post_invoice(c: &Connection) {
    allowed(
        c,
        &format!(
            "INSERT INTO sales_invoices
                 (id, business_date, status, salesperson_user_id, net_total, created_at, created_by)
             VALUES (1, '2026-12-14', 'DRAFT', 1, 5000, '{TS}', 1)"
        ),
    );
    allowed(c, INV_LINE);
    allowed(c, INV_TENDER);
    // Drafts are editable: lines and tenders may change or go away.
    allowed(c, INV_LINE_2);
    allowed(
        c,
        "UPDATE sales_invoice_lines SET qty = 2000 WHERE invoice_id = 1 AND line_no = 2",
    );
    allowed(
        c,
        "DELETE FROM sales_invoice_lines WHERE invoice_id = 1 AND line_no = 2",
    );
    allowed(
        c,
        "UPDATE sales_tenders SET amount = 5000 WHERE invoice_id = 1",
    );
    // Posting needs number, posted_at and posted_by.
    refused(
        c,
        "UPDATE sales_invoices SET status = 'POSTED' WHERE id = 1",
    );
    allowed(
        c,
        &format!(
            "UPDATE sales_invoices SET status = 'POSTED', number = 'INV-000001',
                 posted_at = '{TS}', posted_by = 1 WHERE id = 1"
        ),
    );
}

#[test]
fn f06_posted_invoice_header_is_immutable() {
    let db = setup();
    db.write(|c| {
        post_invoice(c);
        let before = snapshot(c, "sales_invoices", 1);

        refused(c, "UPDATE sales_invoices SET number = NULL WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET number = 'INV-000002' WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET net_total = 9999 WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET business_date = '2026-12-13' WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET posted_at = NULL WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET created_by = 1, salesperson_user_id = NULL WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET id = 99 WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET status = 'DRAFT' WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET printed_count = -5 WHERE id = 1");
        // Void fields only on the POSTED -> VOID transition, and all of them.
        refused(c, "UPDATE sales_invoices SET void_reason = 'x' WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET voided_by = 1 WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET status = 'VOID' WHERE id = 1");
        refused(
            c,
            &format!("UPDATE sales_invoices SET status = 'VOID', void_reason = '  ', voided_by = 1, voided_at = '{TS}' WHERE id = 1"),
        );
        // No delete, and no INSERT OR REPLACE over it by id, number or request id.
        refused(c, "DELETE FROM sales_invoices WHERE id = 1");
        refused(
            c,
            &format!(
                "INSERT OR REPLACE INTO sales_invoices
                     (id, business_date, status, salesperson_user_id, created_at, created_by)
                 VALUES (1, '2026-12-14', 'DRAFT', 1, '{TS}', 1)"
            ),
        );
        refused(
            c,
            &format!(
                "INSERT OR REPLACE INTO sales_invoices
                     (id, number, business_date, status, salesperson_user_id, created_at, created_by)
                 VALUES (50, 'INV-000001', '2026-12-14', 'DRAFT', 1, '{TS}', 1)"
            ),
        );
        assert_eq!(snapshot(c, "sales_invoices", 1), before);

        // Reprint: printed_count may only go up.
        allowed(c, "UPDATE sales_invoices SET printed_count = 2 WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET printed_count = 1 WHERE id = 1");
        Ok(())
    })
    .unwrap();
}

#[test]
fn f06_posted_invoice_lines_and_tenders_are_frozen() {
    let db = setup();
    db.write(|c| {
        post_invoice(c);
        refused(c, INV_LINE_2);
        refused(c, INV_TENDER);
        refused(c, "UPDATE sales_invoice_lines SET amount = 1 WHERE invoice_id = 1");
        refused(c, "DELETE FROM sales_invoice_lines WHERE invoice_id = 1");
        refused(c, "UPDATE sales_tenders SET amount = 1 WHERE invoice_id = 1");
        refused(c, "DELETE FROM sales_tenders WHERE invoice_id = 1");
        // Moving a draft's line onto the posted invoice is refused as well.
        allowed(
            c,
            &format!(
                "INSERT INTO sales_invoices (id, business_date, status, salesperson_user_id, created_at, created_by)
                 VALUES (2, '2026-12-14', 'DRAFT', 1, '{TS}', 1)"
            ),
        );
        allowed(c, &INV_LINE.replace("VALUES (1, 1,", "VALUES (2, 1,"));
        refused(c, "UPDATE sales_invoice_lines SET invoice_id = 1, line_no = 9 WHERE invoice_id = 2");
        // REPLACE of a posted line's id from a draft is refused.
        let posted_line: i64 = c
            .query_row("SELECT id FROM sales_invoice_lines WHERE invoice_id = 1", [], |r| r.get(0))
            .unwrap();
        refused(
            c,
            &format!(
                "INSERT OR REPLACE INTO sales_invoice_lines
                     (id, invoice_id, line_no, item_id, item_code, description, qty, unit, unit_price, net_unit_price, amount)
                 VALUES ({posted_line}, 2, 5, 2, 'X', 'X', 1000, 'PCS', 1, 1, 1)"
            ),
        );
        let lines: i64 = c
            .query_row("SELECT count(*) FROM sales_invoice_lines WHERE invoice_id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(lines, 1);
        Ok(())
    })
    .unwrap();
}

#[test]
fn f06_void_invoice_never_changes() {
    let db = setup();
    db.write(|c| {
        post_invoice(c);
        allowed(
            c,
            &format!("UPDATE sales_invoices SET status = 'VOID', void_reason = 'wrong customer', voided_by = 1, voided_at = '{TS}' WHERE id = 1"),
        );
        refused(c, "UPDATE sales_invoices SET printed_count = 5 WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET status = 'POSTED' WHERE id = 1");
        refused(c, "UPDATE sales_invoices SET void_reason = 'other' WHERE id = 1");
        refused(c, "DELETE FROM sales_invoices WHERE id = 1");
        refused(c, INV_LINE_2);
        Ok(())
    })
    .unwrap();
}

#[test]
fn f06_invoice_must_be_inserted_as_draft() {
    let db = setup();
    db.write(|c| {
        refused(
            c,
            &format!(
                "INSERT INTO sales_invoices (number, business_date, status, salesperson_user_id, posted_at, posted_by, created_at, created_by)
                 VALUES ('INV-000001', '2026-12-14', 'POSTED', 1, '{TS}', 1, '{TS}', 1)"
            ),
        );
        refused(
            c,
            &format!(
                "INSERT INTO sales_invoices (business_date, status, salesperson_user_id, created_at, created_by)
                 VALUES ('2026-12-14', 'VOID', 1, '{TS}', 1)"
            ),
        );
        refused(
            c,
            &format!(
                "INSERT INTO sales_invoices (business_date, status, salesperson_user_id, void_reason, created_at, created_by)
                 VALUES ('2026-12-14', 'DRAFT', 1, 'x', '{TS}', 1)"
            ),
        );
        // A DRAFT can be deleted (after its lines).
        allowed(
            c,
            &format!(
                "INSERT INTO sales_invoices (id, business_date, status, salesperson_user_id, created_at, created_by)
                 VALUES (1, '2026-12-14', 'DRAFT', 1, '{TS}', 1)"
            ),
        );
        allowed(c, INV_LINE);
        allowed(c, "DELETE FROM sales_invoice_lines WHERE invoice_id = 1");
        allowed(c, "DELETE FROM sales_invoices WHERE id = 1");
        Ok(())
    })
    .unwrap();
}

const GRN_LINE: &str = "INSERT INTO grn_lines
    (grn_id, line_no, item_id, qty, supplier_price, unit_cost, landed_unit_cost, selling_price, value)
    VALUES (1, 1, 2, 5000, 400, 400, 410, 605, 2000)";
const GRN_LINE_2: &str = "INSERT INTO grn_lines
    (grn_id, line_no, item_id, qty, supplier_price, unit_cost, landed_unit_cost, selling_price, value)
    VALUES (1, 2, 2, 1000, 400, 400, 410, 605, 400)";
const GRN_EXTRA: &str = "INSERT INTO grn_extra_costs (grn_id, description, amount, payable_to)
    VALUES (1, 'Transport', 50, 'CASH')";

fn post_grn(c: &Connection) {
    allowed(
        c,
        &format!(
            "INSERT INTO grns (id, business_date, supplier_id, supplier_name, supplier_invoice_no,
                               payment_type, grand_total, status, created_at, created_by)
             VALUES (1, '2026-12-14', 1, 'Parts Supplier', 'S-123', 'CREDIT', 2050, 'DRAFT', '{TS}', 1)"
        ),
    );
    allowed(c, GRN_LINE);
    allowed(c, GRN_EXTRA);
    allowed(c, GRN_LINE_2);
    allowed(
        c,
        "UPDATE grn_lines SET qty = 2000 WHERE grn_id = 1 AND line_no = 2",
    );
    allowed(c, "DELETE FROM grn_lines WHERE grn_id = 1 AND line_no = 2");
    allowed(c, "UPDATE grn_extra_costs SET amount = 50 WHERE grn_id = 1");
    refused(c, "UPDATE grns SET status = 'POSTED' WHERE id = 1");
    allowed(
        c,
        &format!(
            "UPDATE grns SET status = 'POSTED', number = 'GRN-000001', posted_at = '{TS}', posted_by = 1 WHERE id = 1"
        ),
    );
}

/// A fiscal year, a period and two journal entries (1 posts a GRN, 2 reverses it).
fn journal_entries(c: &Connection) {
    allowed(
        c,
        &format!(
            "INSERT INTO fiscal_years (id, name, start_date, end_date, created_at, created_by)
             VALUES (1, 'FY2026', '2026-01-01', '2026-12-31', '{TS}', 1)"
        ),
    );
    allowed(
        c,
        &format!(
            "INSERT INTO gl_periods (id, fiscal_year_id, period_no, start_date, end_date, created_at, created_by)
             VALUES (1, 1, 12, '2026-12-01', '2026-12-31', '{TS}', 1)"
        ),
    );
    for (id, number) in [(1, "JE-000001"), (2, "JE-000002")] {
        allowed(
            c,
            &format!(
                "INSERT INTO journal_entries (id, number, business_date, period_id, source_type, narration, created_by, created_at)
                 VALUES ({id}, '{number}', '2026-12-14', 1, 'GRN', 'GRN test', 1, '{TS}')"
            ),
        );
    }
}

/// Migration 0021: a posted GRN's journal links are frozen; the reversal sets its own.
#[test]
fn f13_fr_010_posted_grn_keeps_its_journal_links() {
    let db = setup();
    db.write(|c| {
        journal_entries(c);
        allowed(
            c,
            &format!(
                "INSERT INTO grns (id, business_date, supplier_id, supplier_name, supplier_invoice_no,
                                   payment_type, status, created_at, created_by)
                 VALUES (1, '2026-12-14', 1, 'Parts Supplier', 'S-1', 'CREDIT', 'DRAFT', '{TS}', 1)"
            ),
        );
        // The posting itself sets the journal link on the DRAFT -> POSTED change.
        allowed(
            c,
            &format!(
                "UPDATE grns SET status = 'POSTED', number = 'GRN-000001', posted_at = '{TS}',
                                 posted_by = 1, journal_entry_id = 1 WHERE id = 1"
            ),
        );
        refused(c, "UPDATE grns SET journal_entry_id = 2 WHERE id = 1");
        refused(c, "UPDATE grns SET journal_entry_id = NULL WHERE id = 1");
        refused(
            c,
            &format!(
                "UPDATE grns SET reversal_journal_entry_id = 2, reversed_at = '{TS}', reversed_by = 1,
                                 reversal_reason = 'early' WHERE id = 1"
            ),
        );
        // A REVERSED change needs every reversal column, not only the status.
        refused(c, "UPDATE grns SET status = 'REVERSED' WHERE id = 1");
        refused(
            c,
            &format!(
                "UPDATE grns SET status = 'REVERSED', reversal_journal_entry_id = 2, reversed_at = '{TS}',
                                 reversed_by = 1 WHERE id = 1"
            ),
        );
        allowed(
            c,
            &format!(
                "UPDATE grns SET status = 'REVERSED', reversal_journal_entry_id = 2, reversed_at = '{TS}',
                                 reversed_by = 1, reversal_reason = 'Returned unopened' WHERE id = 1"
            ),
        );
        refused(c, "UPDATE grns SET journal_entry_id = 1 WHERE id = 1");
        Ok(())
    })
    .unwrap();
}

#[test]
fn f13_fr_012_posted_grn_is_immutable() {
    let db = setup();
    db.write(|c| {
        post_grn(c);
        let before = snapshot(c, "grns", 1);

        refused(c, "UPDATE grns SET grand_total = 1 WHERE id = 1");
        refused(c, "UPDATE grns SET number = NULL WHERE id = 1");
        refused(c, "UPDATE grns SET supplier_invoice_no = 'S-999' WHERE id = 1");
        refused(c, "UPDATE grns SET supplier_invoice_date = '2026-12-01' WHERE id = 1");
        refused(c, "UPDATE grns SET notes = 'edited' WHERE id = 1");
        refused(c, "UPDATE grns SET id = 9 WHERE id = 1");
        refused(c, "UPDATE grns SET status = 'DRAFT' WHERE id = 1");
        refused(c, "UPDATE grns SET printed_count = -1 WHERE id = 1");
        refused(c, "DELETE FROM grns WHERE id = 1");
        refused(
            c,
            &format!(
                "INSERT OR REPLACE INTO grns (id, business_date, supplier_id, supplier_name, supplier_invoice_no,
                                              payment_type, status, created_at, created_by)
                 VALUES (1, '2026-12-14', 1, 'X', 'X', 'CASH', 'DRAFT', '{TS}', 1)"
            ),
        );
        refused(c, GRN_LINE_2);
        refused(c, GRN_EXTRA);
        refused(c, "UPDATE grn_lines SET qty = 1 WHERE grn_id = 1");
        refused(c, "DELETE FROM grn_lines WHERE grn_id = 1");
        refused(c, "UPDATE grn_extra_costs SET amount = 1 WHERE grn_id = 1");
        refused(c, "DELETE FROM grn_extra_costs WHERE grn_id = 1");
        assert_eq!(snapshot(c, "grns", 1), before);

        allowed(c, "UPDATE grns SET printed_count = 1 WHERE id = 1");
        refused(c, "UPDATE grns SET printed_count = 0 WHERE id = 1");

        // POSTED -> REVERSED sets the reversal's journal, time, user and reason (0021).
        journal_entries(c);
        refused(c, "UPDATE grns SET status = 'REVERSED' WHERE id = 1");
        allowed(
            c,
            &format!(
                "UPDATE grns SET status = 'REVERSED', reversal_journal_entry_id = 2, reversed_at = '{TS}',
                                 reversed_by = 1, reversal_reason = 'Returned unopened' WHERE id = 1"
            ),
        );
        refused(c, "UPDATE grns SET status = 'POSTED' WHERE id = 1");
        refused(c, "UPDATE grns SET printed_count = 2 WHERE id = 1");
        refused(c, "DELETE FROM grns WHERE id = 1");
        Ok(())
    })
    .unwrap();
}

#[test]
fn f13_grn_must_be_inserted_as_draft() {
    let db = setup();
    db.write(|c| {
        refused(
            c,
            &format!(
                "INSERT INTO grns (number, business_date, supplier_id, supplier_name, supplier_invoice_no,
                                   payment_type, status, posted_at, posted_by, created_at, created_by)
                 VALUES ('GRN-000001', '2026-12-14', 1, 'X', 'S-1', 'CASH', 'POSTED', '{TS}', 1, '{TS}', 1)"
            ),
        );
        Ok(())
    })
    .unwrap();
}

/// Migration 0020: one payable row per GRN or purchase return and supplier, so a
/// document's value cannot be counted twice in a supplier's balance.
#[test]
fn f13_br_ap_entries_hold_one_goods_payable_per_document_and_supplier() {
    let db = setup();
    db.write(|c| {
        let row = |supplier: i64, doc_type: &str, doc_id: i64, amount: i64| {
            // An owed item (amount > 0) carries its due date (F12-BR-002); a settling one does not.
            let due = if amount > 0 { "'2027-01-13'" } else { "NULL" };
            format!(
                "INSERT INTO ap_entries (supplier_id, business_date, due_date, doc_type, doc_id, doc_no,
                                         amount, created_at, created_by)
                 VALUES ({supplier}, '2026-12-14', {due}, '{doc_type}', {doc_id}, 'GRN-1', {amount}, '{TS}', 1)"
            )
        };
        allowed(
            c,
            &format!("INSERT INTO suppliers (id, code, name, created_at, created_by)
                      VALUES (2, 'SUP002', 'Second supplier', '{TS}', 1)"),
        );
        allowed(c, &row(1, "GRN", 1, 1000));
        refused(c, &row(1, "GRN", 1, 1000));
        // The same GRN may owe a different supplier, and extra costs are one row each.
        allowed(c, &row(2, "GRN", 1, 500));
        allowed(c, &row(1, "GRN_EXTRA_COST", 1, 200));
        allowed(c, &row(1, "GRN_EXTRA_COST", 1, 300));
        allowed(c, &row(1, "PURCHASE_RETURN", 7, -400));
        refused(c, &row(1, "PURCHASE_RETURN", 7, -400));
        Ok(())
    })
    .unwrap();
}
