//! `customers`, `suppliers`, `mechanics` (F10 / F12 / F15 §6). Balances and
//! ledger entries are not read here (M5).

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::types::Value;
use rusqlite::{Row, params, params_from_iter};
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{
    CustomerPatch, CustomerRepo, CustomerRow, MechanicPatch, MechanicRepo, MechanicRow,
    SupplierPatch, SupplierRepo, SupplierRow,
};
use sl_domain::party_rules::customer_code;

const CUSTOMER_COLS: &str = "c.id, c.code, c.name, c.address1, c.address2, c.address3, c.city,
     c.contact_person, c.mobile, c.phone, c.email, c.nic_br_no, g.code, c.credit_limit,
     c.credit_days, c.on_hold, c.notes, c.is_active, c.row_version, c.tax_status, c.tax_no";

fn customer_row(r: &Row<'_>) -> rusqlite::Result<CustomerRow> {
    Ok(CustomerRow {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        address1: r.get(3)?,
        address2: r.get(4)?,
        address3: r.get(5)?,
        city: r.get(6)?,
        contact_person: r.get(7)?,
        mobile: r.get(8)?,
        phone: r.get(9)?,
        email: r.get(10)?,
        nic_br_no: r.get(11)?,
        group: r.get(12)?,
        credit_limit: r.get(13)?,
        credit_days: r.get(14)?,
        on_hold: r.get(15)?,
        notes: r.get(16)?,
        is_active: r.get(17)?,
        row_version: r.get(18)?,
        tax_status: r.get(19)?,
        tax_no: r.get(20)?,
    })
}

fn group_id(conn: &rusqlite::Connection, code: &str) -> AppResult<i64> {
    conn.query_row(
        "SELECT id FROM customer_groups WHERE code = ?1",
        [code],
        |r| r.get(0),
    )
    .map_err(|e| {
        if let rusqlite::Error::QueryReturnedNoRows = e {
            AppError::invalid("group", "UNKNOWN_GROUP", "Customer group does not exist")
        } else {
            super::db_err(e)
        }
    })
}

impl CustomerRepo for SqlTx<'_> {
    fn set_tax_status(
        &self,
        id: i64,
        tax_status: &str,
        tax_no: Option<&str>,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE customers SET tax_status = ?2, tax_no = ?3, updated_at = ?4, updated_by = ?5,
                        row_version = row_version + 1
                 WHERE id = ?1",
                params![id, tax_status, tax_no, at, by],
            )
            .app()?;
        one_row(n, "Customer")
    }

    fn get(&self, id: i64) -> AppResult<Option<CustomerRow>> {
        opt(self.conn.query_row(
            &format!(
                "SELECT {CUSTOMER_COLS} FROM customers c
                 JOIN customer_groups g ON g.id = c.group_id WHERE c.id = ?1"
            ),
            [id],
            customer_row,
        ))
    }

    fn find_by_code(&self, code: &str) -> AppResult<Option<CustomerRow>> {
        let Some(id) =
            opt(self
                .conn
                .query_row("SELECT id FROM customers WHERE code = ?1", [code], |r| {
                    r.get(0)
                }))?
        else {
            return Ok(None);
        };
        CustomerRepo::get(self, id)
    }

    fn search(
        &self,
        query: &str,
        group: Option<&str>,
        include_inactive: bool,
        limit: usize,
    ) -> AppResult<Vec<CustomerRow>> {
        let mut sql = format!(
            "SELECT {CUSTOMER_COLS} FROM customers c
             JOIN customer_groups g ON g.id = c.group_id WHERE 1 = 1"
        );
        let mut params: Vec<Value> = Vec::new();
        let mut bind = |v: Value| -> String {
            params.push(v);
            format!("?{}", params.len())
        };
        if !query.is_empty() {
            let like = format!("{}%", query.to_uppercase());
            sql.push_str(&format!(
                " AND (c.code LIKE {} OR upper(c.name) LIKE upper({}) OR c.mobile LIKE {} OR c.phone LIKE {})",
                bind(like.clone().into()),
                bind(format!("%{query}%").into()),
                bind(like.clone().into()),
                bind(like.into())
            ));
        }
        if !include_inactive {
            sql.push_str(" AND c.is_active = 1");
        }
        if let Some(g) = group {
            sql.push_str(&format!(" AND g.code = {}", bind(g.to_string().into())));
        }
        sql.push_str(" ORDER BY c.code");
        sql.push_str(&format!(" LIMIT {}", bind((limit as i64).into())));

        let mut stmt = self.conn.prepare(&sql).app()?;
        stmt.query_map(params_from_iter(params.iter()), customer_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn insert(&self, c: &CustomerRow, at: &str, by: i64) -> AppResult<i64> {
        let group_id = group_id(self.conn, &c.group)?;
        self.conn
            .execute(
                "INSERT INTO customers (code, name, address1, address2, address3, city,
                                        contact_person, mobile, phone, email, nic_br_no,
                                        group_id, credit_limit, credit_days, on_hold, notes,
                                        created_at, created_by, tax_status, tax_no)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18, ?19, ?20)",
                params![
                    c.code,
                    c.name,
                    c.address1,
                    c.address2,
                    c.address3,
                    c.city,
                    c.contact_person,
                    c.mobile,
                    c.phone,
                    c.email,
                    c.nic_br_no,
                    group_id,
                    c.credit_limit,
                    c.credit_days,
                    c.on_hold,
                    c.notes,
                    at,
                    by,
                    c.tax_status,
                    c.tax_no
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update(&self, id: i64, patch: &CustomerPatch, at: &str, by: i64) -> AppResult<()> {
        let mut sets: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        let mut bind = |v: Value| -> String {
            values.push(v);
            format!("?{}", values.len())
        };
        macro_rules! field {
            ($col:literal, $opt:expr) => {
                if let Some(v) = $opt {
                    sets.push(format!("{} = {}", $col, bind(v.into())));
                }
            };
        }
        field!("name", patch.name.clone());
        field!("address1", patch.address1.clone());
        field!("address2", patch.address2.clone());
        field!("address3", patch.address3.clone());
        field!("city", patch.city.clone());
        field!("contact_person", patch.contact_person.clone());
        field!("mobile", patch.mobile.clone());
        field!("phone", patch.phone.clone());
        field!("email", patch.email.clone());
        field!("nic_br_no", patch.nic_br_no.clone());
        field!("credit_limit", patch.credit_limit);
        field!("credit_days", patch.credit_days);
        if let Some(v) = patch.on_hold {
            sets.push(format!("on_hold = {}", bind(v.into())));
        }
        field!("notes", patch.notes.clone());
        if let Some(v) = patch.is_active {
            sets.push(format!("is_active = {}", bind(v.into())));
        }
        if let Some(g) = patch.group.clone() {
            let gid = group_id(self.conn, &g)?;
            sets.push(format!("group_id = {}", bind(gid.into())));
        }
        if let Some((status, no)) = patch.tax.clone() {
            sets.push(format!("tax_status = {}", bind(status.into())));
            sets.push(format!("tax_no = {}", bind(no.into())));
        }
        if sets.is_empty() {
            return Ok(());
        }
        sets.push("updated_at = ?".to_string());
        sets.push("updated_by = ?".to_string());
        sets.push("row_version = row_version + 1".to_string());
        values.push(at.to_string().into());
        values.push(by.into());
        values.push(id.into());
        let sql = format!("UPDATE customers SET {} WHERE id = ?", sets.join(", "));
        let n = self
            .conn
            .execute(&sql, params_from_iter(values.iter()))
            .app()?;
        one_row(n, "Customer")
    }

    fn set_active(&self, id: i64, active: bool, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE customers SET is_active = ?2, updated_at = ?3, updated_by = ?4,
                        row_version = row_version + 1 WHERE id = ?1",
                params![id, active, at, by],
            )
            .app()?;
        one_row(n, "Customer")
    }

    fn mobile_owner(&self, mobile: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM customers WHERE mobile = ?1 LIMIT 1",
            [mobile],
            |r| r.get(0),
        ))
    }

    fn next_code(&self, first_letter: char) -> AppResult<String> {
        let max: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(CAST(substr(code, 2) AS INTEGER)), 0)
                 FROM customers
                 WHERE substr(code, 1, 1) = ?1 AND length(code) = 5
                   AND substr(code, 2) NOT GLOB '*[^0-9]*'",
                [first_letter.to_string()],
                |r| r.get(0),
            )
            .app()?;
        let seq = u32::try_from(max + 1).unwrap_or(u32::MAX);
        Ok(customer_code(first_letter, seq))
    }
}

const SUPPLIER_COLS: &str = "id, code, name, short_name, address1, address2, address3, city,
     contact_person, mobile, phone, email, terms_days, bank_name, bank_account_no, notes,
     is_active, row_version, tax_status, tax_no";

fn supplier_row(r: &Row<'_>) -> rusqlite::Result<SupplierRow> {
    Ok(SupplierRow {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        short_name: r.get(3)?,
        address1: r.get(4)?,
        address2: r.get(5)?,
        address3: r.get(6)?,
        city: r.get(7)?,
        contact_person: r.get(8)?,
        mobile: r.get(9)?,
        phone: r.get(10)?,
        email: r.get(11)?,
        terms_days: r.get(12)?,
        bank_name: r.get(13)?,
        bank_account_no: r.get(14)?,
        notes: r.get(15)?,
        is_active: r.get(16)?,
        row_version: r.get(17)?,
        tax_status: r.get(18)?,
        tax_no: r.get(19)?,
    })
}

impl SupplierRepo for SqlTx<'_> {
    fn set_tax_status(
        &self,
        id: i64,
        tax_status: &str,
        tax_no: Option<&str>,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE suppliers SET tax_status = ?2, tax_no = ?3, updated_at = ?4, updated_by = ?5,
                        row_version = row_version + 1
                 WHERE id = ?1",
                params![id, tax_status, tax_no, at, by],
            )
            .app()?;
        one_row(n, "Supplier")
    }

    fn get(&self, id: i64) -> AppResult<Option<SupplierRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {SUPPLIER_COLS} FROM suppliers WHERE id = ?1"),
            [id],
            supplier_row,
        ))
    }

    fn find_by_code(&self, code: &str) -> AppResult<Option<SupplierRow>> {
        let Some(id) =
            opt(self
                .conn
                .query_row("SELECT id FROM suppliers WHERE code = ?1", [code], |r| {
                    r.get(0)
                }))?
        else {
            return Ok(None);
        };
        SupplierRepo::get(self, id)
    }

    fn search(
        &self,
        query: &str,
        include_inactive: bool,
        limit: usize,
    ) -> AppResult<Vec<SupplierRow>> {
        let mut sql = format!("SELECT {SUPPLIER_COLS} FROM suppliers WHERE 1 = 1");
        let mut params: Vec<Value> = Vec::new();
        let mut bind = |v: Value| -> String {
            params.push(v);
            format!("?{}", params.len())
        };
        if !query.is_empty() {
            let like = format!("{}%", query.to_uppercase());
            sql.push_str(&format!(
                " AND (code LIKE {} OR upper(name) LIKE upper({}) OR phone LIKE {})",
                bind(like.clone().into()),
                bind(format!("%{query}%").into()),
                bind(like.into())
            ));
        }
        if !include_inactive {
            sql.push_str(" AND is_active = 1");
        }
        sql.push_str(" ORDER BY code");
        sql.push_str(&format!(" LIMIT {}", bind((limit as i64).into())));
        let mut stmt = self.conn.prepare(&sql).app()?;
        stmt.query_map(params_from_iter(params.iter()), supplier_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn insert(&self, s: &SupplierRow, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO suppliers (code, name, short_name, address1, address2, address3,
                                        city, contact_person, mobile, phone, email, terms_days,
                                        bank_name, bank_account_no, notes, created_at, created_by,
                                        tax_status, tax_no)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                         ?18, ?19)",
                params![
                    s.code,
                    s.name,
                    s.short_name,
                    s.address1,
                    s.address2,
                    s.address3,
                    s.city,
                    s.contact_person,
                    s.mobile,
                    s.phone,
                    s.email,
                    s.terms_days,
                    s.bank_name,
                    s.bank_account_no,
                    s.notes,
                    at,
                    by,
                    s.tax_status,
                    s.tax_no
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update(&self, id: i64, patch: &SupplierPatch, at: &str, by: i64) -> AppResult<()> {
        let mut sets: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        let mut bind = |v: Value| -> String {
            values.push(v);
            format!("?{}", values.len())
        };
        macro_rules! field {
            ($col:literal, $opt:expr) => {
                if let Some(v) = $opt {
                    sets.push(format!("{} = {}", $col, bind(v.into())));
                }
            };
        }
        field!("name", patch.name.clone());
        field!("short_name", patch.short_name.clone());
        field!("address1", patch.address1.clone());
        field!("address2", patch.address2.clone());
        field!("address3", patch.address3.clone());
        field!("city", patch.city.clone());
        field!("contact_person", patch.contact_person.clone());
        field!("mobile", patch.mobile.clone());
        field!("phone", patch.phone.clone());
        field!("email", patch.email.clone());
        field!("terms_days", patch.terms_days);
        field!("bank_name", patch.bank_name.clone());
        field!("bank_account_no", patch.bank_account_no.clone());
        field!("notes", patch.notes.clone());
        if let Some(v) = patch.is_active {
            sets.push(format!("is_active = {}", bind(v.into())));
        }
        if let Some((status, no)) = patch.tax.clone() {
            sets.push(format!("tax_status = {}", bind(status.into())));
            sets.push(format!("tax_no = {}", bind(no.into())));
        }
        if sets.is_empty() {
            return Ok(());
        }
        sets.push("updated_at = ?".to_string());
        sets.push("updated_by = ?".to_string());
        sets.push("row_version = row_version + 1".to_string());
        values.push(at.to_string().into());
        values.push(by.into());
        values.push(id.into());
        let sql = format!("UPDATE suppliers SET {} WHERE id = ?", sets.join(", "));
        let n = self
            .conn
            .execute(&sql, params_from_iter(values.iter()))
            .app()?;
        one_row(n, "Supplier")
    }

    fn set_active(&self, id: i64, active: bool, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE suppliers SET is_active = ?2, updated_at = ?3, updated_by = ?4,
                        row_version = row_version + 1 WHERE id = ?1",
                params![id, active, at, by],
            )
            .app()?;
        one_row(n, "Supplier")
    }

    fn phone_owner(&self, phone: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM suppliers WHERE phone = ?1 LIMIT 1",
            [phone],
            |r| r.get(0),
        ))
    }
}

const MECHANIC_COLS: &str = "m.id, m.code, m.name, m.garage_name, m.area, m.mobile, m.nic,
     m.scheme_id, COALESCE(s.default_rate_bp, 0), m.customer_id, m.notes, m.is_active, m.row_version";

fn mechanic_row(r: &Row<'_>) -> rusqlite::Result<MechanicRow> {
    Ok(MechanicRow {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        garage_name: r.get(3)?,
        area: r.get(4)?,
        mobile: r.get(5)?,
        nic: r.get(6)?,
        scheme_id: r.get(7)?,
        commission_rate_bp: r.get(8)?,
        customer_id: r.get(9)?,
        notes: r.get(10)?,
        is_active: r.get(11)?,
        row_version: r.get(12)?,
    })
}

const MECHANIC_FROM: &str = "FROM mechanics m LEFT JOIN commission_schemes s ON s.id = m.scheme_id";

impl MechanicRepo for SqlTx<'_> {
    fn get(&self, id: i64) -> AppResult<Option<MechanicRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {MECHANIC_COLS} {MECHANIC_FROM} WHERE m.id = ?1"),
            [id],
            mechanic_row,
        ))
    }

    fn find_by_code(&self, code: &str) -> AppResult<Option<MechanicRow>> {
        let Some(id) =
            opt(self
                .conn
                .query_row("SELECT id FROM mechanics WHERE code = ?1", [code], |r| {
                    r.get(0)
                }))?
        else {
            return Ok(None);
        };
        MechanicRepo::get(self, id)
    }

    fn search(
        &self,
        query: &str,
        include_inactive: bool,
        limit: usize,
    ) -> AppResult<Vec<MechanicRow>> {
        let mut sql = format!("SELECT {MECHANIC_COLS} {MECHANIC_FROM} WHERE 1 = 1");
        let mut params: Vec<Value> = Vec::new();
        let mut bind = |v: Value| -> String {
            params.push(v);
            format!("?{}", params.len())
        };
        if !query.is_empty() {
            let like = format!("{}%", query.to_uppercase());
            sql.push_str(&format!(
                " AND (m.code LIKE {} OR upper(m.name) LIKE upper({}) OR m.mobile LIKE {})",
                bind(like.clone().into()),
                bind(format!("%{query}%").into()),
                bind(like.into())
            ));
        }
        if !include_inactive {
            sql.push_str(" AND m.is_active = 1");
        }
        sql.push_str(" ORDER BY m.code");
        sql.push_str(&format!(" LIMIT {}", bind((limit as i64).into())));
        let mut stmt = self.conn.prepare(&sql).app()?;
        stmt.query_map(params_from_iter(params.iter()), mechanic_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn insert(&self, m: &MechanicRow, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO mechanics (code, name, garage_name, area, mobile, nic, scheme_id,
                                        customer_id, notes, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    m.code,
                    m.name,
                    m.garage_name,
                    m.area,
                    m.mobile,
                    m.nic,
                    m.scheme_id,
                    m.customer_id,
                    m.notes,
                    at,
                    by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update(&self, id: i64, patch: &MechanicPatch, at: &str, by: i64) -> AppResult<()> {
        let mut sets: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        let mut bind = |v: Value| -> String {
            values.push(v);
            format!("?{}", values.len())
        };
        macro_rules! field {
            ($col:literal, $opt:expr) => {
                if let Some(v) = $opt {
                    sets.push(format!("{} = {}", $col, bind(v.into())));
                }
            };
        }
        field!("name", patch.name.clone());
        field!("garage_name", patch.garage_name.clone());
        field!("area", patch.area.clone());
        field!("mobile", patch.mobile.clone());
        field!("nic", patch.nic.clone());
        field!("scheme_id", patch.scheme_id);
        field!("customer_id", patch.customer_id);
        field!("notes", patch.notes.clone());
        if let Some(v) = patch.is_active {
            sets.push(format!("is_active = {}", bind(v.into())));
        }
        if sets.is_empty() {
            return Ok(());
        }
        sets.push("updated_at = ?".to_string());
        sets.push("updated_by = ?".to_string());
        sets.push("row_version = row_version + 1".to_string());
        values.push(at.to_string().into());
        values.push(by.into());
        values.push(id.into());
        let sql = format!("UPDATE mechanics SET {} WHERE id = ?", sets.join(", "));
        let n = self
            .conn
            .execute(&sql, params_from_iter(values.iter()))
            .app()?;
        one_row(n, "Mechanic")
    }

    fn set_active(&self, id: i64, active: bool, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE mechanics SET is_active = ?2, updated_at = ?3, updated_by = ?4,
                        row_version = row_version + 1 WHERE id = ?1",
                params![id, active, at, by],
            )
            .app()?;
        one_row(n, "Mechanic")
    }
}
