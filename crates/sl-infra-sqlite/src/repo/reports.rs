//! SQLite implementation of the F18 report and dashboard queries
//! ([`sl_app::ports::ReportRepo`]). Read-only except the saved report views
//! (`report_presets`, migration 0029). Every figure is a set-based aggregate; the
//! business rules that turn them into a report or a tile live in `sl-app`.

use super::{SqlResultExt, SqlTx};
use rusqlite::{Row, params};
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{
    BackupStamp, DayReceiptsTotals, DayReturnsTotals, DaySalesTotals, InvoiceRegisterFilter,
    InvoiceRegisterRow, NewReportPreset, ReorderLevelRow, ReportPresetRow, ReportRepo,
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
}
