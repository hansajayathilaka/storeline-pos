//! SQLite implementation of the F18 report and dashboard queries
//! ([`sl_app::ports::ReportRepo`]). Read-only except the saved report views
//! (`report_presets`, migration 0029). Every figure is a set-based aggregate; the
//! business rules that turn them into a report or a tile live in `sl-app`.

use super::{SqlResultExt, SqlTx};
use rusqlite::{Row, params};
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{
    AdjustmentReportRow, BackupStamp, DayBookLineRow, DayReceiptsTotals, DayReturnsTotals,
    DaySalesTotals, GrnLineReportRow, GrnPriceChangeRow, ImportRunRow, InsuranceBillReportRow,
    InsuranceReportFilter, InvoiceRegisterFilter, InvoiceRegisterRow, LedgerRow,
    ManualPriceChangeRow, MechanicSalesRow, NewReportPreset, PaymentReportRow, PriceOverrideRow,
    QuotationReportFilter, QuotationReportRow, ReceiptReportRow, ReconciliationRow,
    ReorderLevelRow, ReportPresetRow, ReportPurchaseReturnRow, ReportRepo, ReportSalesReturnRow,
    SalesMovementFilter, SalesMovementRow,
};

fn register_row(r: &Row<'_>) -> rusqlite::Result<InvoiceRegisterRow> {
    Ok(InvoiceRegisterRow {
        id: r.get(0)?,
        number: r.get(1)?,
        status: r.get(2)?,
        business_date: r.get(3)?,
        customer_name: r.get(4)?,
        salesperson_name: r.get(5)?,
        mechanic_name: r.get(6)?,
        net_total: r.get(7)?,
        paid_total: r.get(8)?,
        on_account: r.get(9)?,
    })
}

/// The sales movement select list (aliases: `m.*` is the union; the item, category,
/// make and salesperson names come from the joins after it).
const MOVEMENT_SQL: &str = "WITH m AS (
    SELECT 0 AS is_return, i.id AS doc_id, i.number AS doc_no, i.business_date AS bdate,
        i.id AS invoice_id, i.number AS invoice_no, i.business_date AS invoice_date,
        l.item_id AS item_id, l.qty AS qty, l.amount AS amount,
        COALESCE(l.cost_amount, 0) AS cost,
        i.customer_id AS customer_id, i.customer_name AS customer_name,
        i.salesperson_user_id AS sp
    FROM sales_invoice_lines l
    JOIN sales_invoices i ON i.id = l.invoice_id
    WHERE i.status = 'POSTED'
      AND (?1 IS NULL OR i.business_date >= ?1) AND (?2 IS NULL OR i.business_date <= ?2)
    UNION ALL
    SELECT 1, r.id, r.number, r.business_date,
        oi.id, oi.number, oi.business_date,
        rl.item_id, -rl.qty, -rl.amount, -rl.cost_amount,
        COALESCE(r.customer_id, oi.customer_id), COALESCE(r.customer_name, oi.customer_name),
        oi.salesperson_user_id
    FROM sales_return_lines rl
    JOIN sales_returns r ON r.id = rl.return_id
    LEFT JOIN sales_invoices oi ON oi.id = r.original_invoice_id
    WHERE r.status = 'POSTED'
      AND (?1 IS NULL OR r.business_date >= ?1) AND (?2 IS NULL OR r.business_date <= ?2)
)
SELECT m.is_return, m.doc_id, m.doc_no, m.bdate, m.invoice_id, m.invoice_no, m.invoice_date,
    m.item_id, it.code, it.description, c.name, mk.name, m.qty, m.amount, m.cost,
    m.customer_id, m.customer_name, m.sp, COALESCE(u.full_name, u.code)
FROM m
JOIN items it ON it.id = m.item_id
LEFT JOIN categories c ON c.id = it.category_id
LEFT JOIN makes mk ON mk.id = it.make_id
LEFT JOIN users u ON u.id = m.sp
WHERE (?3 IS NULL OR it.category_id = ?3)
  AND (?4 IS NULL OR it.make_id = ?4)
  AND (?5 IS NULL OR EXISTS (SELECT 1 FROM item_fitments f
        WHERE f.item_id = it.id AND f.vehicle_model_id = ?5))
  AND (?6 IS NULL OR it.preferred_supplier_id = ?6)
  AND (?7 IS NULL OR m.customer_id = ?7)
  AND (?8 IS NULL OR m.sp = ?8)
ORDER BY m.bdate, m.doc_id, it.code";

fn movement_row(r: &Row<'_>) -> rusqlite::Result<SalesMovementRow> {
    Ok(SalesMovementRow {
        is_return: r.get::<_, i64>(0)? == 1,
        doc_id: r.get(1)?,
        doc_no: r.get(2)?,
        business_date: r.get(3)?,
        invoice_id: r.get(4)?,
        invoice_no: r.get(5)?,
        invoice_date: r.get(6)?,
        item_id: r.get(7)?,
        item_code: r.get(8)?,
        item_description: r.get(9)?,
        category_name: r.get(10)?,
        make_name: r.get(11)?,
        qty: r.get(12)?,
        amount: r.get(13)?,
        cost: r.get(14)?,
        customer_id: r.get(15)?,
        customer_name: r.get(16)?,
        salesperson_user_id: r.get(17)?,
        salesperson_name: r.get(18)?,
    })
}

fn grn_line_row(r: &Row<'_>) -> rusqlite::Result<GrnLineReportRow> {
    Ok(GrnLineReportRow {
        line_id: r.get(0)?,
        grn_id: r.get(1)?,
        grn_no: r.get(2)?,
        business_date: r.get(3)?,
        supplier_id: r.get(4)?,
        supplier_name: r.get(5)?,
        supplier_invoice_no: r.get(6)?,
        item_id: r.get(7)?,
        item_code: r.get(8)?,
        item_description: r.get(9)?,
        category_name: r.get(10)?,
        make_name: r.get(11)?,
        qty: r.get(12)?,
        supplier_price: r.get(13)?,
        discount_bp: r.get(14)?,
        margin_bp: r.get(15)?,
        selling_price: r.get(16)?,
        previous_selling_price: r.get(17)?,
        update_price: r.get::<_, i64>(18)? == 1,
        unit_cost: r.get(19)?,
        value: r.get(20)?,
    })
}

fn preset_row(r: &Row<'_>) -> rusqlite::Result<ReportPresetRow> {
    Ok(ReportPresetRow {
        id: r.get(0)?,
        user_id: r.get(1)?,
        report_id: r.get(2)?,
        name: r.get(3)?,
        filters_json: r.get(4)?,
    })
}

impl ReportRepo for SqlTx<'_> {
    fn day_sales(&self, date: &str, user: Option<i64>) -> AppResult<DaySalesTotals> {
        self.conn
            .query_row(
                "SELECT COUNT(*),
                    COALESCE(SUM(i.net_total), 0),
                    COALESCE(SUM((SELECT COALESCE(SUM(t.amount), 0) FROM sales_tenders t
                        WHERE t.invoice_id = i.id AND t.kind = 'CASH')), 0),
                    COALESCE(SUM(i.change_given), 0),
                    COALESCE(SUM(i.on_account), 0),
                    COALESCE(SUM((SELECT COALESCE(SUM(t.amount), 0) FROM sales_tenders t
                        WHERE t.invoice_id = i.id AND t.kind = 'CHEQUE')), 0),
                    COALESCE(SUM((SELECT COALESCE(SUM(t.amount), 0) FROM sales_tenders t
                        WHERE t.invoice_id = i.id AND t.kind = 'CARD')), 0),
                    COALESCE(SUM(i.cost_total), 0)
                 FROM sales_invoices i
                 WHERE i.status = 'POSTED' AND i.business_date = ?1
                   AND (?2 IS NULL OR i.salesperson_user_id = ?2)",
                params![date, user],
                |r| {
                    Ok(DaySalesTotals {
                        invoice_count: r.get(0)?,
                        net_total: r.get(1)?,
                        cash_tendered: r.get(2)?,
                        change_given: r.get(3)?,
                        on_account: r.get(4)?,
                        cheques: r.get(5)?,
                        card: r.get(6)?,
                        cost_total: r.get(7)?,
                    })
                },
            )
            .app()
    }

    fn day_returns(&self, date: &str, user: Option<i64>) -> AppResult<DayReturnsTotals> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(net_total), 0), COALESCE(SUM(cost_total), 0),
                    COALESCE(SUM(CASE WHEN refund_method = 'CASH' THEN refund_amount ELSE 0 END), 0)
                 FROM sales_returns
                 WHERE status = 'POSTED' AND business_date = ?1
                   AND (?2 IS NULL OR posted_by = ?2)",
                params![date, user],
                |r| {
                    Ok(DayReturnsTotals {
                        net_total: r.get(0)?,
                        cost_total: r.get(1)?,
                        cash_refunds: r.get(2)?,
                    })
                },
            )
            .app()
    }

    fn day_receipts(&self, date: &str, user: Option<i64>) -> AppResult<DayReceiptsTotals> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(r.tender_total), 0),
                    COALESCE(SUM((SELECT COALESCE(SUM(t.amount), 0) FROM receipt_tenders t
                        WHERE t.receipt_id = r.id AND t.kind = 'CASH')), 0)
                 FROM receipts r
                 WHERE r.status = 'POSTED' AND r.business_date = ?1
                   AND (?2 IS NULL OR r.posted_by = ?2)",
                params![date, user],
                |r| {
                    Ok(DayReceiptsTotals {
                        total: r.get(0)?,
                        cash: r.get(1)?,
                    })
                },
            )
            .app()
    }

    fn invoice_register(&self, f: &InvoiceRegisterFilter) -> AppResult<Vec<InvoiceRegisterRow>> {
        let query = f
            .query
            .as_ref()
            .map(|q| format!("%{}%", q.trim()))
            .filter(|q| q.len() > 2);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT i.id, i.number, i.status, i.business_date, i.customer_name,
                    COALESCE(u.full_name, u.code), m.name,
                    i.net_total, i.paid_total, i.on_account
                 FROM sales_invoices i
                 JOIN users u ON u.id = i.salesperson_user_id
                 LEFT JOIN mechanics m ON m.id = i.mechanic_id
                 WHERE i.status IN ('POSTED', 'VOID')
                   AND (?1 IS NULL OR i.business_date >= ?1)
                   AND (?2 IS NULL OR i.business_date <= ?2)
                   AND (?3 IS NULL OR i.customer_id = ?3)
                   AND (?4 IS NULL OR i.salesperson_user_id = ?4)
                   AND (?5 IS NULL OR i.mechanic_id = ?5)
                   AND (?6 IS NULL OR i.status = ?6)
                   AND (?7 IS NULL OR i.number LIKE ?7 OR i.customer_name LIKE ?7)
                 ORDER BY i.business_date DESC, i.id DESC",
            )
            .app()?;
        let rows = stmt
            .query_map(
                params![
                    f.from,
                    f.to,
                    f.customer_id,
                    f.salesperson_user_id,
                    f.mechanic_id,
                    f.status,
                    query
                ],
                register_row,
            )
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn reorder_levels(&self) -> AppResult<Vec<ReorderLevelRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT i.id, COALESCE(b.qty, 0), i.reorder_level
                 FROM items i
                 LEFT JOIN stock_balances b ON b.item_id = i.id
                 WHERE i.is_active = 1 AND i.is_stock = 1
                 ORDER BY i.id",
            )
            .app()?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ReorderLevelRow {
                    item_id: r.get(0)?,
                    on_hand: r.get(1)?,
                    reorder_level: r.get(2)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn cheques_due(&self, on_or_before: &str, overdue_before: &str) -> AppResult<(i64, i64)> {
        self.conn
            .query_row(
                "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN cheque_date < ?2 THEN 1 ELSE 0 END), 0)
                 FROM cheques
                 WHERE direction = 'IN' AND status IN ('RECEIVED', 'PDC')
                   AND cheque_date <= ?1",
                params![on_or_before, overdue_before],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .app()
    }

    fn last_backup(&self) -> AppResult<Option<BackupStamp>> {
        let row = self.conn.query_row(
            "SELECT finished_at, verified FROM backup_runs
                 WHERE finished_at IS NOT NULL
                 ORDER BY finished_at DESC, id DESC LIMIT 1",
            [],
            |r| {
                Ok(BackupStamp {
                    finished_at: r.get(0)?,
                    verified: r.get::<_, i64>(1)? == 1,
                })
            },
        );
        match row {
            Ok(stamp) => Ok(Some(stamp)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(super::db_err(e)),
        }
    }

    fn integrity_violations(&self) -> AppResult<Vec<String>> {
        crate::integrity::violations(self.conn).map_err(AppError::from)
    }

    fn draft_counts(&self, user: Option<i64>) -> AppResult<(i64, i64)> {
        self.conn
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM sales_invoices
                       WHERE status = 'DRAFT' AND (?1 IS NULL OR salesperson_user_id = ?1)),
                    (SELECT COUNT(*) FROM grn_drafts WHERE (?1 IS NULL OR user_id = ?1))",
                params![user],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .app()
    }

    fn insert_preset(&self, p: &NewReportPreset<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO report_presets (user_id, report_id, name, filters_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![p.user_id, p.report_id, p.name, p.filters_json, p.at],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn presets_of(&self, user_id: i64) -> AppResult<Vec<ReportPresetRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, user_id, report_id, name, filters_json
                 FROM report_presets WHERE user_id = ?1 ORDER BY id",
            )
            .app()?;
        let rows = stmt
            .query_map(params![user_id], preset_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn sales_movements(&self, f: &SalesMovementFilter) -> AppResult<Vec<SalesMovementRow>> {
        let mut stmt = self.conn.prepare(MOVEMENT_SQL).app()?;
        let rows = stmt
            .query_map(
                params![
                    f.from,
                    f.to,
                    f.category_id,
                    f.make_id,
                    f.vehicle_model_id,
                    f.preferred_supplier_id,
                    f.customer_id,
                    f.salesperson_user_id
                ],
                movement_row,
            )
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn sales_returns(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        reason: Option<&str>,
    ) -> AppResult<Vec<ReportSalesReturnRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT r.id, r.number, r.business_date, oi.number, r.customer_name,
                    r.net_total, r.reason_code
                 FROM sales_returns r
                 LEFT JOIN sales_invoices oi ON oi.id = r.original_invoice_id
                 WHERE r.status = 'POSTED'
                   AND (?1 IS NULL OR r.business_date >= ?1)
                   AND (?2 IS NULL OR r.business_date <= ?2)
                   AND (?3 IS NULL OR r.reason_code = ?3)
                 ORDER BY r.business_date, r.id",
            )
            .app()?;
        let rows = stmt
            .query_map(params![from, to, reason], |r| {
                Ok(ReportSalesReturnRow {
                    id: r.get(0)?,
                    number: r.get(1)?,
                    business_date: r.get(2)?,
                    original_invoice_no: r.get(3)?,
                    customer_name: r.get(4)?,
                    net_total: r.get(5)?,
                    reason_code: r.get(6)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn quotation_lines(&self, f: &QuotationReportFilter) -> AppResult<Vec<QuotationReportRow>> {
        let query = f
            .query
            .as_ref()
            .map(|q| format!("%{}%", q.trim()))
            .filter(|q| q.len() > 2);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT q.id, q.number, q.business_date, q.customer_name, q.status,
                    ql.item_code, ql.description, ql.qty, ql.net_unit_price, ql.amount
                 FROM quotation_lines ql
                 JOIN quotations q ON q.id = ql.quotation_id
                 WHERE q.superseded_by IS NULL
                   AND (?1 IS NULL OR q.business_date >= ?1)
                   AND (?2 IS NULL OR q.business_date <= ?2)
                   AND (?3 IS NULL OR q.status = ?3)
                   AND (?4 IS NULL OR q.number LIKE ?4 OR q.customer_name LIKE ?4)
                 ORDER BY q.business_date DESC, q.id DESC, ql.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![f.from, f.to, f.status, query], |r| {
                Ok(QuotationReportRow {
                    quotation_id: r.get(0)?,
                    number: r.get(1)?,
                    business_date: r.get(2)?,
                    customer_name: r.get(3)?,
                    status: r.get(4)?,
                    item_code: r.get(5)?,
                    description: r.get(6)?,
                    qty: r.get(7)?,
                    net_unit_price: r.get(8)?,
                    amount: r.get(9)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn insurance_bills(&self, f: &InsuranceReportFilter) -> AppResult<Vec<InsuranceBillReportRow>> {
        let insurer = f
            .insurer
            .as_ref()
            .map(|q| format!("%{}%", q.trim()))
            .filter(|q| q.len() > 2);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT b.id, b.number, b.business_date, b.status, b.insurer_name, b.claim_no,
                    b.vehicle_no, b.net_total
                 FROM insurance_bills b
                 WHERE b.superseded_by IS NULL
                   AND (?1 IS NULL OR b.business_date >= ?1)
                   AND (?2 IS NULL OR b.business_date <= ?2)
                   AND (?3 IS NULL OR b.salesperson_user_id = ?3)
                   AND (?4 IS NULL OR b.status = ?4)
                   AND (?5 IS NULL OR b.insurer_name LIKE ?5)
                 ORDER BY b.business_date DESC, b.id DESC",
            )
            .app()?;
        let rows = stmt
            .query_map(
                params![f.from, f.to, f.salesperson_user_id, f.status, insurer],
                |r| {
                    Ok(InsuranceBillReportRow {
                        bill_id: r.get(0)?,
                        number: r.get(1)?,
                        business_date: r.get(2)?,
                        status: r.get(3)?,
                        insurer_name: r.get(4)?,
                        claim_no: r.get(5)?,
                        vehicle_no: r.get(6)?,
                        net_total: r.get(7)?,
                    })
                },
            )
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn price_overrides(
        &self,
        action: &str,
        from: Option<&str>,
        to: Option<&str>,
        requested_by: Option<i64>,
    ) -> AppResult<Vec<PriceOverrideRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT i.id, i.number, i.business_date, it.code, it.description, l.qty,
                    l.net_unit_price, COALESCE(l.cost_amount, 0), ap.full_name, a.reason,
                    a.requested_by
                 FROM sales_invoice_lines l
                 JOIN sales_invoices i ON i.id = l.invoice_id
                 JOIN approvals a ON a.id = l.approval_id
                 JOIN items it ON it.id = l.item_id
                 LEFT JOIN users ap ON ap.id = a.approver_id
                 WHERE i.status = 'POSTED' AND a.action = ?1
                   AND (?2 IS NULL OR i.business_date >= ?2)
                   AND (?3 IS NULL OR i.business_date <= ?3)
                   AND (?4 IS NULL OR a.requested_by = ?4)
                 ORDER BY i.business_date, i.id, l.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![action, from, to, requested_by], |r| {
                Ok(PriceOverrideRow {
                    invoice_id: r.get(0)?,
                    invoice_no: r.get(1)?,
                    business_date: r.get(2)?,
                    item_code: r.get(3)?,
                    item_description: r.get(4)?,
                    qty: r.get(5)?,
                    net_unit_price: r.get(6)?,
                    cost_amount: r.get(7)?,
                    approver_name: r.get(8)?,
                    reason: r.get(9)?,
                    requested_by: r.get(10)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn grn_lines(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        supplier_id: Option<i64>,
    ) -> AppResult<Vec<GrnLineReportRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT gl.id, g.id, g.number, g.business_date, g.supplier_id, g.supplier_name,
                    g.supplier_invoice_no, it.id, it.code, it.description, c.name, mk.name,
                    gl.qty, gl.supplier_price, gl.discount_bp, gl.margin_bp, gl.selling_price,
                    gl.previous_selling_price, gl.update_price, gl.unit_cost, gl.value
                 FROM grn_lines gl
                 JOIN grns g ON g.id = gl.grn_id
                 JOIN items it ON it.id = gl.item_id
                 LEFT JOIN categories c ON c.id = it.category_id
                 LEFT JOIN makes mk ON mk.id = it.make_id
                 WHERE g.status = 'POSTED'
                   AND (?1 IS NULL OR g.business_date >= ?1)
                   AND (?2 IS NULL OR g.business_date <= ?2)
                   AND (?3 IS NULL OR g.supplier_id = ?3)
                 ORDER BY g.business_date, g.id, gl.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![from, to, supplier_id], grn_line_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn purchase_return_lines(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        supplier_id: Option<i64>,
    ) -> AppResult<Vec<ReportPurchaseReturnRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT pr.id, pr.number, pr.business_date, pr.supplier_id, pr.supplier_name,
                    pr.reason, pr.total, it.id, it.code, it.description, c.name, mk.name,
                    pl.qty, pl.value
                 FROM purchase_return_lines pl
                 JOIN purchase_returns pr ON pr.id = pl.return_id
                 JOIN items it ON it.id = pl.item_id
                 LEFT JOIN categories c ON c.id = it.category_id
                 LEFT JOIN makes mk ON mk.id = it.make_id
                 WHERE pr.status = 'POSTED'
                   AND (?1 IS NULL OR pr.business_date >= ?1)
                   AND (?2 IS NULL OR pr.business_date <= ?2)
                   AND (?3 IS NULL OR pr.supplier_id = ?3)
                 ORDER BY pr.business_date, pr.id, pl.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![from, to, supplier_id], |r| {
                Ok(ReportPurchaseReturnRow {
                    return_id: r.get(0)?,
                    return_no: r.get(1)?,
                    business_date: r.get(2)?,
                    supplier_id: r.get(3)?,
                    supplier_name: r.get(4)?,
                    reason: r.get(5)?,
                    total: r.get(6)?,
                    item_id: r.get(7)?,
                    item_code: r.get(8)?,
                    item_description: r.get(9)?,
                    category_name: r.get(10)?,
                    make_name: r.get(11)?,
                    qty: r.get(12)?,
                    value: r.get(13)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn grn_price_changes(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<GrnPriceChangeRow>> {
        // The previous purchase of the same item is the window's previous line, in
        // posting order. A line is a change when its cost differs from that purchase, or
        // when it updated the selling price.
        let mut stmt = self
            .conn
            .prepare(
                "WITH g AS (
                    SELECT g.id AS grn_id, g.number AS grn_no, g.business_date, gl.item_id,
                        gl.line_no, gl.unit_cost, gl.selling_price, gl.previous_selling_price,
                        gl.update_price,
                        LAG(gl.unit_cost) OVER (PARTITION BY gl.item_id ORDER BY g.id, gl.line_no)
                            AS prev_cost
                    FROM grn_lines gl
                    JOIN grns g ON g.id = gl.grn_id
                    WHERE g.status = 'POSTED'
                )
                SELECT g.grn_id, g.grn_no, g.business_date, it.code, it.description,
                    g.prev_cost, g.unit_cost, g.previous_selling_price, g.selling_price,
                    g.update_price
                FROM g
                JOIN items it ON it.id = g.item_id
                WHERE (?1 IS NULL OR g.business_date >= ?1)
                  AND (?2 IS NULL OR g.business_date <= ?2)
                  AND ((g.prev_cost IS NOT NULL AND g.prev_cost <> g.unit_cost)
                       OR (g.update_price = 1 AND g.previous_selling_price IS NOT NULL
                           AND g.previous_selling_price <> g.selling_price))
                ORDER BY g.business_date, g.grn_id, g.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![from, to], |r| {
                Ok(GrnPriceChangeRow {
                    grn_id: r.get(0)?,
                    grn_no: r.get(1)?,
                    business_date: r.get(2)?,
                    item_code: r.get(3)?,
                    item_description: r.get(4)?,
                    previous_unit_cost: r.get(5)?,
                    unit_cost: r.get(6)?,
                    previous_selling_price: r.get(7)?,
                    selling_price: r.get(8)?,
                    selling_updated: r.get::<_, i64>(9)? == 1,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn manual_price_changes(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<ManualPriceChangeRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT h.changed_at, it.code, it.description,
                    MAX(CASE WHEN h.field = 'SELLING_PRICE' THEN h.old_value END),
                    MAX(CASE WHEN h.field = 'SELLING_PRICE' THEN h.new_value END),
                    MAX(CASE WHEN h.field = 'LAST_COST' THEN h.old_value END),
                    MAX(CASE WHEN h.field = 'LAST_COST' THEN h.new_value END)
                 FROM item_price_history h
                 JOIN items it ON it.id = h.item_id
                 WHERE h.source = 'MANUAL' AND h.field IN ('SELLING_PRICE', 'LAST_COST')
                   AND (?1 IS NULL OR substr(h.changed_at, 1, 10) >= ?1)
                   AND (?2 IS NULL OR substr(h.changed_at, 1, 10) <= ?2)
                 GROUP BY h.item_id, h.changed_at
                 ORDER BY h.changed_at, it.code",
            )
            .app()?;
        let rows = stmt
            .query_map(params![from, to], |r| {
                Ok(ManualPriceChangeRow {
                    changed_at: r.get(0)?,
                    item_code: r.get(1)?,
                    item_description: r.get(2)?,
                    old_selling_price: r.get(3)?,
                    new_selling_price: r.get(4)?,
                    old_cost: r.get(5)?,
                    new_cost: r.get(6)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    // ── F18 batch B: stock, customer, supplier and mechanic reports ──

    fn last_sale_dates(&self, as_of: &str) -> AppResult<Vec<(i64, String)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT item_id, MAX(business_date) FROM stock_movements
                 WHERE type = 'SALE' AND business_date <= ?1
                 GROUP BY item_id",
            )
            .app()?;
        stmt.query_map(params![as_of], |r| Ok((r.get(0)?, r.get(1)?)))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn adjustment_lines(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        reason: Option<&str>,
    ) -> AppResult<Vec<AdjustmentReportRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT a.id, a.number, a.business_date, a.reason, it.id, it.code,
                    it.description, m.qty, m.total_cost + m.settlement_cost, l.note
                 FROM stock_adjustment_lines l
                 JOIN stock_adjustments a ON a.id = l.adjustment_id
                 JOIN items it ON it.id = l.item_id
                 JOIN stock_movements m ON m.id = l.stock_movement_id
                 WHERE a.status = 'POSTED'
                   AND (?1 IS NULL OR a.business_date >= ?1)
                   AND (?2 IS NULL OR a.business_date <= ?2)
                   AND (?3 IS NULL OR a.reason = ?3)
                 ORDER BY a.business_date, a.id, l.line_no",
            )
            .app()?;
        stmt.query_map(params![from, to, reason], |r| {
            Ok(AdjustmentReportRow {
                adjustment_id: r.get(0)?,
                number: r.get(1)?,
                business_date: r.get(2)?,
                reason: r.get(3)?,
                item_id: r.get(4)?,
                item_code: r.get(5)?,
                item_description: r.get(6)?,
                qty: r.get(7)?,
                value: r.get(8)?,
                note: r.get(9)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn latest_posted_count(&self) -> AppResult<Option<i64>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id FROM stock_counts WHERE status = 'POSTED'
                 ORDER BY business_date DESC, id DESC LIMIT 1",
            )
            .app()?;
        stmt.query_map([], |r| r.get(0))
            .app()?
            .next()
            .transpose()
            .app()
    }

    fn posted_counts(&self) -> AppResult<Vec<(i64, Option<String>, String)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, number, business_date FROM stock_counts WHERE status = 'POSTED'
                 ORDER BY business_date DESC, id DESC",
            )
            .app()?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn receipts_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        customer_id: Option<i64>,
    ) -> AppResult<Vec<ReceiptReportRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT r.id, r.number, r.status, r.business_date, r.customer_id, c.name,
                    r.tender_total, r.allocated_total, r.advance_amount, r.settlement_discount
                 FROM receipts r
                 JOIN customers c ON c.id = r.customer_id
                 WHERE (?1 IS NULL OR r.business_date >= ?1)
                   AND (?2 IS NULL OR r.business_date <= ?2)
                   AND (?3 IS NULL OR r.customer_id = ?3)
                 ORDER BY r.business_date DESC, r.id DESC",
            )
            .app()?;
        stmt.query_map(params![from, to, customer_id], |r| {
            Ok(ReceiptReportRow {
                id: r.get(0)?,
                number: r.get(1)?,
                status: r.get(2)?,
                business_date: r.get(3)?,
                customer_id: r.get(4)?,
                customer_name: r.get(5)?,
                tender_total: r.get(6)?,
                allocated_total: r.get(7)?,
                advance_amount: r.get(8)?,
                settlement_discount: r.get(9)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn payments_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        supplier_id: Option<i64>,
    ) -> AppResult<Vec<PaymentReportRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT p.id, p.number, p.status, p.business_date, p.supplier_id, s.name,
                    p.method, p.amount, p.allocated_total, p.advance_amount
                 FROM supplier_payments p
                 JOIN suppliers s ON s.id = p.supplier_id
                 WHERE (?1 IS NULL OR p.business_date >= ?1)
                   AND (?2 IS NULL OR p.business_date <= ?2)
                   AND (?3 IS NULL OR p.supplier_id = ?3)
                 ORDER BY p.business_date DESC, p.id DESC",
            )
            .app()?;
        stmt.query_map(params![from, to, supplier_id], |r| {
            Ok(PaymentReportRow {
                id: r.get(0)?,
                number: r.get(1)?,
                status: r.get(2)?,
                business_date: r.get(3)?,
                supplier_id: r.get(4)?,
                supplier_name: r.get(5)?,
                method: r.get(6)?,
                amount: r.get(7)?,
                allocated_total: r.get(8)?,
                advance_amount: r.get(9)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn sales_by_mechanic(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<MechanicSalesRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "WITH m AS (
                    SELECT i.mechanic_id AS mech, i.id AS inv,
                        l.amount AS amount, COALESCE(l.cost_amount, 0) AS cost
                    FROM sales_invoice_lines l
                    JOIN sales_invoices i ON i.id = l.invoice_id
                    WHERE i.status = 'POSTED'
                      AND (?1 IS NULL OR i.business_date >= ?1)
                      AND (?2 IS NULL OR i.business_date <= ?2)
                    UNION ALL
                    SELECT oi.mechanic_id, oi.id, -rl.amount, -rl.cost_amount
                    FROM sales_return_lines rl
                    JOIN sales_returns r ON r.id = rl.return_id
                    JOIN sales_invoices oi ON oi.id = r.original_invoice_id
                    WHERE r.status = 'POSTED'
                      AND (?1 IS NULL OR r.business_date >= ?1)
                      AND (?2 IS NULL OR r.business_date <= ?2)
                )
                SELECT m.mech, mk.name, COUNT(DISTINCT m.inv), SUM(m.amount), SUM(m.cost)
                FROM m
                LEFT JOIN mechanics mk ON mk.id = m.mech
                GROUP BY m.mech
                ORDER BY mk.name, m.mech",
            )
            .app()?;
        stmt.query_map(params![from, to], |r| {
            Ok(MechanicSalesRow {
                mechanic_id: r.get(0)?,
                mechanic_name: r.get(1)?,
                invoices: r.get(2)?,
                amount: r.get(3)?,
                cost: r.get(4)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn journal_lines_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<DayBookLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.id, e.number, e.business_date, e.status, e.source_type, e.narration,
                        l.line_no, a.id, a.code, a.name, l.description, l.debit, l.credit,
                        e.source_id
                 FROM journal_lines l
                 JOIN journal_entries e ON e.id = l.entry_id
                 JOIN gl_accounts a ON a.id = l.account_id
                 WHERE (?1 IS NULL OR e.business_date >= ?1)
                   AND (?2 IS NULL OR e.business_date <= ?2)
                 ORDER BY e.business_date, e.id, l.line_no",
            )
            .app()?;
        stmt.query_map(params![from, to], |r| {
            Ok(DayBookLineRow {
                entry_id: r.get(0)?,
                entry_number: r.get(1)?,
                business_date: r.get(2)?,
                entry_status: r.get(3)?,
                source_type: r.get(4)?,
                source_id: r.get(13)?,
                narration: r.get(5)?,
                line_no: r.get(6)?,
                account_id: r.get(7)?,
                account_code: r.get(8)?,
                account_name: r.get(9)?,
                description: r.get(10)?,
                debit: r.get(11)?,
                credit: r.get(12)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn uncleared_bank_lines(&self, account_id: i64, to: &str) -> AppResult<Vec<LedgerRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.id, e.number, e.business_date, e.narration, e.source_type, e.source_id,
                        e.status, l.description, l.debit, l.credit
                 FROM journal_lines l
                 JOIN journal_entries e ON e.id = l.entry_id
                 WHERE l.account_id = ?1 AND l.cleared_date IS NULL
                   AND e.business_date <= ?2
                 ORDER BY e.business_date, e.id, l.line_no",
            )
            .app()?;
        stmt.query_map(params![account_id, to], |r| {
            Ok(LedgerRow {
                entry_id: r.get(0)?,
                entry_number: r.get(1)?,
                business_date: r.get(2)?,
                narration: r.get(3)?,
                source_type: r.get(4)?,
                source_id: r.get(5)?,
                entry_status: r.get(6)?,
                description: r.get(7)?,
                debit: r.get(8)?,
                credit: r.get(9)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn reconciliations_of(&self, bank_account_id: i64) -> AppResult<Vec<ReconciliationRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, statement_date, statement_balance, book_balance, status
                 FROM bank_reconciliations
                 WHERE bank_account_id = ?1
                 ORDER BY statement_date DESC, id DESC",
            )
            .app()?;
        stmt.query_map(params![bank_account_id], |r| {
            Ok(ReconciliationRow {
                id: r.get(0)?,
                statement_date: r.get(1)?,
                statement_balance: r.get(2)?,
                book_balance: r.get(3)?,
                status: r.get(4)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn import_runs(&self) -> AppResult<Vec<ImportRunRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT r.id, r.started_at, r.finished_at, r.mode, r.status, r.source_path,
                        r.counts_json, u.full_name,
                        (SELECT COUNT(*) FROM import_issues i WHERE i.run_id = r.id)
                 FROM import_runs r
                 LEFT JOIN users u ON u.id = r.user_id
                 ORDER BY r.started_at DESC, r.id DESC",
            )
            .app()?;
        stmt.query_map([], |r| {
            Ok(ImportRunRow {
                id: r.get(0)?,
                started_at: r.get(1)?,
                finished_at: r.get(2)?,
                mode: r.get(3)?,
                status: r.get(4)?,
                source_path: r.get(5)?,
                counts_json: r.get(6)?,
                user_name: r.get(7)?,
                issue_count: r.get(8)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }
}
