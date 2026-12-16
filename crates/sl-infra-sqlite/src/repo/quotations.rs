//! SQLite implementation of the F08 quotation and F09 insurance claim bill ports
//! ([`sl_app::ports::QuotationRepo`], [`sl_app::ports::InsuranceRepo`]). Guards for
//! issued documents, their lines and the conversion links live in migration 0030.

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    InsuranceBillRow, InsuranceRepo, InsuranceSearch, PricedLine, QuotationRepo, QuotationRow,
    QuotationSearch, StoredLine,
};

const QUOTE_COLS: &str = "id, number, kind, revision, status, business_date, valid_until,
    customer_id, customer_name, customer_address, customer_phone, salesperson_user_id,
    mechanic_id, gross, discount, net_total, notes, superseded_by, cancel_reason, cancelled_at,
    cancelled_by, issued_at, issued_by, printed_count, created_at, created_by, updated_at,
    updated_by, row_version";

fn quote_of(r: &Row<'_>) -> rusqlite::Result<QuotationRow> {
    Ok(QuotationRow {
        id: r.get(0)?,
        number: r.get(1)?,
        kind: r.get(2)?,
        revision: r.get(3)?,
        status: r.get(4)?,
        business_date: r.get(5)?,
        valid_until: r.get(6)?,
        customer_id: r.get(7)?,
        customer_name: r.get(8)?,
        customer_address: r.get(9)?,
        customer_phone: r.get(10)?,
        salesperson_user_id: r.get(11)?,
        mechanic_id: r.get(12)?,
        gross: r.get(13)?,
        discount: r.get(14)?,
        net_total: r.get(15)?,
        notes: r.get(16)?,
        superseded_by: r.get(17)?,
        cancel_reason: r.get(18)?,
        cancelled_at: r.get(19)?,
        cancelled_by: r.get(20)?,
        issued_at: r.get(21)?,
        issued_by: r.get(22)?,
        printed_count: r.get(23)?,
        created_at: r.get(24)?,
        created_by: r.get(25)?,
        updated_at: r.get(26)?,
        updated_by: r.get(27)?,
        row_version: r.get(28)?,
    })
}

const LINE_COLS: &str = "id, quotation_id, line_no, item_id, item_code, description, unit, qty,
    unit_price, discount_bp, discount_amount, net_unit_price, amount, price_reason, converted_qty";

/// Reads a stored line (both line tables share this column order).
fn line_of(r: &Row<'_>) -> rusqlite::Result<StoredLine> {
    Ok(StoredLine {
        id: r.get(0)?,
        parent_id: r.get(1)?,
        converted_qty: r.get(14)?,
        line: PricedLine {
            line_no: r.get(2)?,
            item_id: r.get(3)?,
            item_code: r.get(4)?,
            description: r.get(5)?,
            unit: r.get(6)?,
            qty: r.get(7)?,
            unit_price: r.get(8)?,
            discount_bp: r.get(9)?,
            discount_amount: r.get(10)?,
            net_unit_price: r.get(11)?,
            amount: r.get(12)?,
            price_reason: r.get(13)?,
        },
    })
}

const BILL_COLS: &str = "id, number, revision, status, business_date, customer_id, claimant_name,
    claimant_address, claimant_phone, insurer_name, policy_no, claim_no, vehicle_no, vehicle_model,
    salesperson_user_id, gross, discount, net_total, notes, superseded_by, cancel_reason,
    cancelled_at, cancelled_by, issued_at, issued_by, printed_count, created_at, created_by,
    updated_at, updated_by, row_version";

fn bill_of(r: &Row<'_>) -> rusqlite::Result<InsuranceBillRow> {
    Ok(InsuranceBillRow {
        id: r.get(0)?,
        number: r.get(1)?,
        revision: r.get(2)?,
        status: r.get(3)?,
        business_date: r.get(4)?,
        customer_id: r.get(5)?,
        claimant_name: r.get(6)?,
        claimant_address: r.get(7)?,
        claimant_phone: r.get(8)?,
        insurer_name: r.get(9)?,
        policy_no: r.get(10)?,
        claim_no: r.get(11)?,
        vehicle_no: r.get(12)?,
        vehicle_model: r.get(13)?,
        salesperson_user_id: r.get(14)?,
        gross: r.get(15)?,
        discount: r.get(16)?,
        net_total: r.get(17)?,
        notes: r.get(18)?,
        superseded_by: r.get(19)?,
        cancel_reason: r.get(20)?,
        cancelled_at: r.get(21)?,
        cancelled_by: r.get(22)?,
        issued_at: r.get(23)?,
        issued_by: r.get(24)?,
        printed_count: r.get(25)?,
        created_at: r.get(26)?,
        created_by: r.get(27)?,
        updated_at: r.get(28)?,
        updated_by: r.get(29)?,
        row_version: r.get(30)?,
    })
}

/// Inserts the priced lines of a parent table (`quotation_lines` or
/// `insurance_bill_lines`); the parent column is `quotation_id` or `bill_id`.
fn insert_lines(
    conn: &rusqlite::Connection,
    table: &str,
    parent_col: &str,
    parent: i64,
    lines: &[PricedLine],
) -> AppResult<()> {
    let sql = format!(
        "INSERT INTO {table} ({parent_col}, line_no, item_id, item_code, description, unit, qty,
            unit_price, discount_bp, discount_amount, net_unit_price, amount, price_reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"
    );
    for l in lines {
        conn.execute(
            &sql,
            params![
                parent,
                l.line_no,
                l.item_id,
                l.item_code,
                l.description,
                l.unit,
                l.qty,
                l.unit_price,
                l.discount_bp,
                l.discount_amount,
                l.net_unit_price,
                l.amount,
                l.price_reason
            ],
        )
        .app()?;
    }
    Ok(())
}

impl QuotationRepo for SqlTx<'_> {
    fn insert_quotation(&self, q: &QuotationRow) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO quotations
                 (number, kind, revision, status, business_date, valid_until, customer_id,
                  customer_name, customer_address, customer_phone, salesperson_user_id,
                  mechanic_id, gross, discount, net_total, notes, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18)",
                params![
                    q.number,
                    q.kind,
                    q.revision,
                    q.status,
                    q.business_date,
                    q.valid_until,
                    q.customer_id,
                    q.customer_name,
                    q.customer_address,
                    q.customer_phone,
                    q.salesperson_user_id,
                    q.mechanic_id,
                    q.gross,
                    q.discount,
                    q.net_total,
                    q.notes,
                    q.created_at,
                    q.created_by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn quotation(&self, id: i64) -> AppResult<Option<QuotationRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {QUOTE_COLS} FROM quotations WHERE id = ?1"),
            params![id],
            quote_of,
        ))
    }

    fn quotation_by_number(&self, number: &str) -> AppResult<Option<QuotationRow>> {
        opt(self.conn.query_row(
            &format!(
                "SELECT {QUOTE_COLS} FROM quotations WHERE number = ?1
                 ORDER BY revision DESC LIMIT 1"
            ),
            params![number],
            quote_of,
        ))
    }

    fn save_quotation(&self, q: &QuotationRow) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE quotations SET number = ?2, kind = ?3, revision = ?4, status = ?5,
                    business_date = ?6, valid_until = ?7, customer_id = ?8, customer_name = ?9,
                    customer_address = ?10, customer_phone = ?11, salesperson_user_id = ?12,
                    mechanic_id = ?13, gross = ?14, discount = ?15, net_total = ?16, notes = ?17,
                    superseded_by = ?18, cancel_reason = ?19, cancelled_at = ?20,
                    cancelled_by = ?21, issued_at = ?22, issued_by = ?23, printed_count = ?24,
                    updated_at = ?25, updated_by = ?26, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    q.id,
                    q.number,
                    q.kind,
                    q.revision,
                    q.status,
                    q.business_date,
                    q.valid_until,
                    q.customer_id,
                    q.customer_name,
                    q.customer_address,
                    q.customer_phone,
                    q.salesperson_user_id,
                    q.mechanic_id,
                    q.gross,
                    q.discount,
                    q.net_total,
                    q.notes,
                    q.superseded_by,
                    q.cancel_reason,
                    q.cancelled_at,
                    q.cancelled_by,
                    q.issued_at,
                    q.issued_by,
                    q.printed_count,
                    q.updated_at,
                    q.updated_by
                ],
            )
            .app()?;
        Ok(())
    }

    fn delete_draft(&self, id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM quotation_lines WHERE quotation_id = ?1",
                params![id],
            )
            .app()?;
        self.conn
            .execute("DELETE FROM quotations WHERE id = ?1", params![id])
            .app()?;
        Ok(())
    }

    fn quotation_at_revision(
        &self,
        number: &str,
        revision: i64,
    ) -> AppResult<Option<QuotationRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {QUOTE_COLS} FROM quotations WHERE number = ?1 AND revision = ?2"),
            params![number, revision],
            quote_of,
        ))
    }

    fn max_revision(&self, number: &str) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(MAX(revision), 0) FROM quotations WHERE number = ?1",
                params![number],
                |r| r.get(0),
            )
            .app()
    }

    fn search(&self, q: &QuotationSearch) -> AppResult<Vec<QuotationRow>> {
        let sql = format!(
            "SELECT {QUOTE_COLS} FROM quotations q
             WHERE NOT EXISTS (SELECT 1 FROM quotations n
                               WHERE n.number = q.number AND n.revision > q.revision)
               AND (?1 IS NULL OR q.number LIKE '%' || ?1 || '%'
                    OR q.customer_name LIKE '%' || ?1 || '%')
               AND (?2 IS NULL
                    OR (?2 = 'DRAFT' AND q.status = 'DRAFT')
                    OR (?2 = 'ISSUED' AND q.status = 'ISSUED' AND q.valid_until >= ?3)
                    OR (?2 = 'EXPIRED' AND q.status = 'ISSUED' AND q.valid_until < ?3)
                    OR (?2 IN ('CONVERTED', 'CANCELLED') AND q.status = ?2))
               AND (?4 IS NULL OR q.business_date >= ?4)
               AND (?5 IS NULL OR q.business_date <= ?5)
               AND (?6 IS NULL OR q.customer_id = ?6)
               AND (?7 IS NULL OR q.net_total >= ?7)
               AND (?8 IS NULL OR q.net_total <= ?8)
             ORDER BY q.id DESC
             LIMIT ?9"
        );
        let mut stmt = self.conn.prepare(&sql).app()?;
        let rows = stmt
            .query_map(
                params![
                    q.query,
                    q.status,
                    q.today,
                    q.from,
                    q.to,
                    q.customer_id,
                    q.min_amount,
                    q.max_amount,
                    q.limit
                ],
                quote_of,
            )
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn replace_lines(&self, quotation_id: i64, lines: &[PricedLine]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM quotation_lines WHERE quotation_id = ?1",
                params![quotation_id],
            )
            .app()?;
        insert_lines(
            self.conn,
            "quotation_lines",
            "quotation_id",
            quotation_id,
            lines,
        )
    }

    fn lines(&self, quotation_id: i64) -> AppResult<Vec<StoredLine>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {LINE_COLS} FROM quotation_lines WHERE quotation_id = ?1 ORDER BY line_no"
            ))
            .app()?;
        let rows = stmt.query_map(params![quotation_id], line_of).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn set_converted_qty(&self, line_id: i64, converted_qty: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE quotation_lines SET converted_qty = ?2 WHERE id = ?1",
                params![line_id, converted_qty],
            )
            .app()?;
        Ok(())
    }

    fn invoice_ids(&self, quotation_id: i64) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT DISTINCT invoice_id FROM quotation_invoice_links
                 WHERE quotation_id = ?1 ORDER BY invoice_id",
            )
            .app()?;
        let rows = stmt.query_map(params![quotation_id], |r| r.get(0)).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn insert_link(
        &self,
        quotation_id: i64,
        line_id: i64,
        invoice_id: i64,
        qty: i64,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO quotation_invoice_links
                 (quotation_id, quotation_line_id, invoice_id, qty, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![quotation_id, line_id, invoice_id, qty, at, by],
            )
            .app()?;
        Ok(())
    }

    fn release_invoice_links(&self, invoice_id: i64) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, quotation_id, quotation_line_id, qty FROM quotation_invoice_links
                 WHERE invoice_id = ?1",
            )
            .app()?;
        let links = stmt
            .query_map(params![invoice_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        let mut quotations = Vec::new();
        for (link_id, quotation_id, line_id, qty) in links {
            self.conn
                .execute(
                    "UPDATE quotation_lines SET converted_qty = converted_qty - ?2 WHERE id = ?1",
                    params![line_id, qty],
                )
                .app()?;
            self.conn
                .execute(
                    "DELETE FROM quotation_invoice_links WHERE id = ?1",
                    params![link_id],
                )
                .app()?;
            if !quotations.contains(&quotation_id) {
                quotations.push(quotation_id);
            }
        }
        Ok(quotations)
    }
}

impl InsuranceRepo for SqlTx<'_> {
    fn insert_bill(&self, b: &InsuranceBillRow) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO insurance_bills
                 (number, revision, status, business_date, customer_id, claimant_name,
                  claimant_address, claimant_phone, insurer_name, policy_no, claim_no, vehicle_no,
                  vehicle_model, salesperson_user_id, gross, discount, net_total, notes,
                  created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18, ?19, ?20)",
                params![
                    b.number,
                    b.revision,
                    b.status,
                    b.business_date,
                    b.customer_id,
                    b.claimant_name,
                    b.claimant_address,
                    b.claimant_phone,
                    b.insurer_name,
                    b.policy_no,
                    b.claim_no,
                    b.vehicle_no,
                    b.vehicle_model,
                    b.salesperson_user_id,
                    b.gross,
                    b.discount,
                    b.net_total,
                    b.notes,
                    b.created_at,
                    b.created_by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn bill(&self, id: i64) -> AppResult<Option<InsuranceBillRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {BILL_COLS} FROM insurance_bills WHERE id = ?1"),
            params![id],
            bill_of,
        ))
    }

    fn save_bill(&self, b: &InsuranceBillRow) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE insurance_bills SET number = ?2, revision = ?3, status = ?4,
                    business_date = ?5, customer_id = ?6, claimant_name = ?7,
                    claimant_address = ?8, claimant_phone = ?9, insurer_name = ?10,
                    policy_no = ?11, claim_no = ?12, vehicle_no = ?13, vehicle_model = ?14,
                    salesperson_user_id = ?15, gross = ?16, discount = ?17, net_total = ?18,
                    notes = ?19, superseded_by = ?20, cancel_reason = ?21, cancelled_at = ?22,
                    cancelled_by = ?23, issued_at = ?24, issued_by = ?25, printed_count = ?26,
                    updated_at = ?27, updated_by = ?28, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    b.id,
                    b.number,
                    b.revision,
                    b.status,
                    b.business_date,
                    b.customer_id,
                    b.claimant_name,
                    b.claimant_address,
                    b.claimant_phone,
                    b.insurer_name,
                    b.policy_no,
                    b.claim_no,
                    b.vehicle_no,
                    b.vehicle_model,
                    b.salesperson_user_id,
                    b.gross,
                    b.discount,
                    b.net_total,
                    b.notes,
                    b.superseded_by,
                    b.cancel_reason,
                    b.cancelled_at,
                    b.cancelled_by,
                    b.issued_at,
                    b.issued_by,
                    b.printed_count,
                    b.updated_at,
                    b.updated_by
                ],
            )
            .app()?;
        Ok(())
    }

    fn bill_at_revision(&self, number: &str, revision: i64) -> AppResult<Option<InsuranceBillRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {BILL_COLS} FROM insurance_bills WHERE number = ?1 AND revision = ?2"),
            params![number, revision],
            bill_of,
        ))
    }

    fn max_revision(&self, number: &str) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(MAX(revision), 0) FROM insurance_bills WHERE number = ?1",
                params![number],
                |r| r.get(0),
            )
            .app()
    }

    fn search(&self, q: &InsuranceSearch) -> AppResult<Vec<InsuranceBillRow>> {
        let sql = format!(
            "SELECT {BILL_COLS} FROM insurance_bills b
             WHERE NOT EXISTS (SELECT 1 FROM insurance_bills n
                               WHERE n.number = b.number AND n.revision > b.revision)
               AND (?1 IS NULL OR b.number LIKE '%' || ?1 || '%'
                    OR b.claim_no LIKE '%' || ?1 || '%'
                    OR b.claimant_name LIKE '%' || ?1 || '%')
               AND (?2 IS NULL OR LOWER(b.insurer_name) = LOWER(?2))
               AND (?3 IS NULL OR b.customer_id = ?3)
               AND (?4 IS NULL OR b.salesperson_user_id = ?4)
               AND (?5 IS NULL OR b.status = ?5)
               AND (?6 IS NULL OR b.business_date >= ?6)
               AND (?7 IS NULL OR b.business_date <= ?7)
             ORDER BY b.id DESC
             LIMIT ?8"
        );
        let mut stmt = self.conn.prepare(&sql).app()?;
        let rows = stmt
            .query_map(
                params![
                    q.query,
                    q.insurer_name,
                    q.customer_id,
                    q.salesperson_user_id,
                    q.status,
                    q.from,
                    q.to,
                    q.limit
                ],
                bill_of,
            )
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn replace_lines(&self, bill_id: i64, lines: &[PricedLine]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM insurance_bill_lines WHERE bill_id = ?1",
                params![bill_id],
            )
            .app()?;
        insert_lines(self.conn, "insurance_bill_lines", "bill_id", bill_id, lines)
    }

    fn lines(&self, bill_id: i64) -> AppResult<Vec<StoredLine>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, bill_id, line_no, item_id, item_code, description, unit, qty,
                    unit_price, discount_bp, discount_amount, net_unit_price, amount, price_reason,
                    0
                 FROM insurance_bill_lines WHERE bill_id = ?1 ORDER BY line_no",
            )
            .app()?;
        let rows = stmt.query_map(params![bill_id], line_of).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn invoice_ids(&self, bill_id: i64) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT invoice_id FROM insurance_bill_invoice_links WHERE bill_id = ?1 ORDER BY id",
            )
            .app()?;
        let rows = stmt.query_map(params![bill_id], |r| r.get(0)).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn insert_link(&self, bill_id: i64, invoice_id: i64, at: &str, by: i64) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO insurance_bill_invoice_links (bill_id, invoice_id, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4)",
                params![bill_id, invoice_id, at, by],
            )
            .app()?;
        Ok(())
    }
}
