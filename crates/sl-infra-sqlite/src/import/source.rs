//! Read-only access to the decoded legacy extract, and the hashes that prove the
//! source was not changed (F22-AC-003).
//!
//! The source is opened with `SQLITE_OPEN_READ_ONLY`, so nothing can be written to it.
//! The hashes are taken before and after the read as an independent check.

use crate::error::{Error, Result};
use rusqlite::{Connection, OpenFlags, Row};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The decoded database inside a legacy data folder.
pub const DEFAULT_FILE: &str = "buddhika.db";

/// Tables the import reads. A missing table means the file is not the expected extract.
pub const REQUIRED_TABLES: &[&str] = &[
    "stock",
    "customer",
    "supplier",
    "customer_outstanding",
    "supplier_outstanding",
    "postdated_cheque",
    "sales_rep",
    "category",
    "vehicle_model",
];

/// One row of `stock` (STOCK.DAT).
#[derive(Debug, Clone, PartialEq)]
pub struct StockRow {
    pub rec: i64,
    pub flag: String,
    pub item_code: String,
    pub part_no: String,
    pub make: String,
    pub category: String,
    pub vehicle_brand: String,
    pub vehicle_model: String,
    pub equal_to: String,
    pub description: String,
    pub rack: String,
    pub selling_price: Option<f64>,
    pub nett_price: Option<f64>,
    pub discount_pct: Option<f64>,
    pub margin_pct: Option<f64>,
    pub supplier_code: String,
    pub reorder_level: Option<f64>,
}

/// One row of `customer` (AR-MST.DAT). `num1..num5` are credit limit, period days,
/// opening, sales and receipts (SRS §9.3).
#[derive(Debug, Clone, PartialEq)]
pub struct CustomerRow {
    pub rec: i64,
    pub flag: String,
    pub code: String,
    pub name: String,
    pub address: String,
    pub contact: String,
    pub num1: Option<f64>,
    pub num2: Option<f64>,
    pub num4: Option<f64>,
    pub num5: Option<f64>,
}

/// One row of `supplier` (AP-MST.DAT, the fields the import reads).
#[derive(Debug, Clone, PartialEq)]
pub struct SupplierRow {
    pub rec: i64,
    pub flag: String,
    pub code: String,
    pub name: String,
    pub address: String,
    pub contact: String,
}

/// One row of `customer_outstanding` (AR-OS.DAT). `amount1` is the balance due and
/// `amount2` the invoice amount (SRS §9.3).
#[derive(Debug, Clone, PartialEq)]
pub struct CustomerOutstandingRow {
    pub rec: i64,
    pub flag: String,
    pub customer_code: String,
    pub date: String,
    pub ref_no: String,
    pub balance_due: Option<f64>,
    pub invoice_amount: Option<f64>,
}

/// One row of `supplier_outstanding` (AP-OS.DAT).
#[derive(Debug, Clone, PartialEq)]
pub struct SupplierOutstandingRow {
    pub rec: i64,
    pub flag: String,
    pub supplier_code: String,
    pub date: String,
    pub ref_no: String,
    pub amount: Option<f64>,
    pub dr_cr: String,
}

/// One row of `postdated_cheque` (PD-CQ.DAT). The DB columns carry the source meaning
/// given in SRS §9.3: `mode` is the cheque number, `bank` holds bank and branch.
#[derive(Debug, Clone, PartialEq)]
pub struct PostdatedChequeRow {
    pub rec: i64,
    pub flag: String,
    pub customer_code: String,
    pub receipt_no: String,
    pub remarks: String,
    pub cheque_no: String,
    pub bank: String,
    pub due_date: String,
    pub amount: Option<f64>,
    pub status: String,
}

/// One row of `sales_rep` (SLSREP.DAT).
#[derive(Debug, Clone, PartialEq)]
pub struct SalesRepRow {
    pub rec: i64,
    pub flag: String,
    pub code: String,
    pub name: String,
}

/// One row of `supplier_list`: the legacy supplier list (code and name only). Optional:
/// an extract without the table is read with no rows.
#[derive(Debug, Clone, PartialEq)]
pub struct SupplierListRow {
    pub rec: i64,
    pub code: String,
    pub name: String,
}

/// One row of `category` (SET-CAT.DAT).
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryRow {
    pub rec: i64,
    pub name: String,
}

/// One row of `vehicle_model` (SET-VMOD.DAT).
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleModelRow {
    pub rec: i64,
    pub brand: String,
    pub model: String,
}

/// Every row the import reads, and the table row counts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extract {
    pub table_counts: BTreeMap<String, i64>,
    pub stock: Vec<StockRow>,
    pub customers: Vec<CustomerRow>,
    pub suppliers: Vec<SupplierRow>,
    pub customer_outstanding: Vec<CustomerOutstandingRow>,
    pub supplier_outstanding: Vec<SupplierOutstandingRow>,
    pub postdated_cheques: Vec<PostdatedChequeRow>,
    pub sales_reps: Vec<SalesRepRow>,
    pub categories: Vec<CategoryRow>,
    pub vehicle_models: Vec<VehicleModelRow>,
    /// Empty when the extract has no `supplier_list` table.
    pub supplier_list: Vec<SupplierListRow>,
}

/// The optional legacy supplier list table.
const OPTIONAL_SUPPLIER_LIST: &str = "supplier_list";

/// An open, read-only legacy extract.
pub struct Source {
    conn: Connection,
    file: PathBuf,
}

/// The database file a source argument names: the file itself, or `buddhika.db`
/// inside a folder.
pub fn locate(path: &Path) -> Result<PathBuf> {
    let file = if path.is_dir() {
        path.join(DEFAULT_FILE)
    } else {
        path.to_path_buf()
    };
    if !file.is_file() {
        return Err(Error::Import(format!(
            "legacy extract {} was not found",
            file.display()
        )));
    }
    Ok(file)
}

impl Source {
    /// Open the extract read-only and check that every required table exists.
    pub fn open(path: &Path) -> Result<Self> {
        let file = locate(path)?;
        let conn = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let source = Self { conn, file };
        for table in REQUIRED_TABLES {
            let present: i64 = source.conn.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )?;
            if present == 0 {
                return Err(Error::Import(format!(
                    "{} has no table `{table}`: not a legacy extract",
                    source.file.display()
                )));
            }
        }
        Ok(source)
    }

    /// The file this source reads.
    pub fn file(&self) -> &Path {
        &self.file
    }

    fn has_table(&self, name: &str) -> Result<bool> {
        let present: i64 = self.conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get(0),
        )?;
        Ok(present > 0)
    }

    /// Read every table the import uses.
    pub fn extract(&self) -> Result<Extract> {
        let conn = &self.conn;
        let mut table_counts = BTreeMap::new();
        for table in REQUIRED_TABLES {
            let n: i64 =
                conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
            table_counts.insert((*table).to_string(), n);
        }
        let supplier_list = if self.has_table(OPTIONAL_SUPPLIER_LIST)? {
            let n: i64 = conn.query_row(
                &format!("SELECT count(*) FROM {OPTIONAL_SUPPLIER_LIST}"),
                [],
                |r| r.get(0),
            )?;
            table_counts.insert(OPTIONAL_SUPPLIER_LIST.to_string(), n);
            query(
                conn,
                "SELECT id, code, name FROM supplier_list ORDER BY id",
                |r| {
                    Ok(SupplierListRow {
                        rec: r.get(0)?,
                        code: text(r, 1)?,
                        name: text(r, 2)?,
                    })
                },
            )?
        } else {
            Vec::new()
        };
        Ok(Extract {
            table_counts,
            supplier_list,
            stock: query(
                conn,
                "SELECT id, flag, item_code, part_no, make, category, vehicle_brand,
                        vehicle_model, equal_to, description, rack, selling_price, nett_price,
                        discount_pct, margin_pct, supplier_code, reorder_level
                 FROM stock ORDER BY id",
                |r| {
                    Ok(StockRow {
                        rec: r.get(0)?,
                        flag: text(r, 1)?,
                        item_code: text(r, 2)?,
                        part_no: text(r, 3)?,
                        make: text(r, 4)?,
                        category: text(r, 5)?,
                        vehicle_brand: text(r, 6)?,
                        vehicle_model: text(r, 7)?,
                        equal_to: text(r, 8)?,
                        description: text(r, 9)?,
                        rack: text(r, 10)?,
                        selling_price: r.get(11)?,
                        nett_price: r.get(12)?,
                        discount_pct: r.get(13)?,
                        margin_pct: r.get(14)?,
                        supplier_code: text(r, 15)?,
                        reorder_level: r.get(16)?,
                    })
                },
            )?,
            customers: query(
                conn,
                "SELECT id, flag, code, name, address, contact, num1, num2, num4, num5
                 FROM customer ORDER BY id",
                |r| {
                    Ok(CustomerRow {
                        rec: r.get(0)?,
                        flag: text(r, 1)?,
                        code: text(r, 2)?,
                        name: text(r, 3)?,
                        address: text(r, 4)?,
                        contact: text(r, 5)?,
                        num1: r.get(6)?,
                        num2: r.get(7)?,
                        num4: r.get(8)?,
                        num5: r.get(9)?,
                    })
                },
            )?,
            suppliers: query(
                conn,
                "SELECT id, flag, code, name, address, contact FROM supplier ORDER BY id",
                |r| {
                    Ok(SupplierRow {
                        rec: r.get(0)?,
                        flag: text(r, 1)?,
                        code: text(r, 2)?,
                        name: text(r, 3)?,
                        address: text(r, 4)?,
                        contact: text(r, 5)?,
                    })
                },
            )?,
            customer_outstanding: query(
                conn,
                "SELECT id, flag, customer_code, date, ref_no, amount1, amount2
                 FROM customer_outstanding ORDER BY id",
                |r| {
                    Ok(CustomerOutstandingRow {
                        rec: r.get(0)?,
                        flag: text(r, 1)?,
                        customer_code: text(r, 2)?,
                        date: text(r, 3)?,
                        ref_no: text(r, 4)?,
                        balance_due: r.get(5)?,
                        invoice_amount: r.get(6)?,
                    })
                },
            )?,
            supplier_outstanding: query(
                conn,
                "SELECT id, flag, supplier_code, date, ref_no, amount, dr_cr
                 FROM supplier_outstanding ORDER BY id",
                |r| {
                    Ok(SupplierOutstandingRow {
                        rec: r.get(0)?,
                        flag: text(r, 1)?,
                        supplier_code: text(r, 2)?,
                        date: text(r, 3)?,
                        ref_no: text(r, 4)?,
                        amount: r.get(5)?,
                        dr_cr: text(r, 6)?,
                    })
                },
            )?,
            postdated_cheques: query(
                conn,
                "SELECT id, flag, customer_code, receipt_no, cheque_ref, mode, bank,
                        due_date, amount, status
                 FROM postdated_cheque ORDER BY id",
                |r| {
                    Ok(PostdatedChequeRow {
                        rec: r.get(0)?,
                        flag: text(r, 1)?,
                        customer_code: text(r, 2)?,
                        receipt_no: text(r, 3)?,
                        remarks: text(r, 4)?,
                        cheque_no: text(r, 5)?,
                        bank: text(r, 6)?,
                        due_date: text(r, 7)?,
                        amount: r.get(8)?,
                        status: text(r, 9)?,
                    })
                },
            )?,
            sales_reps: query(
                conn,
                "SELECT id, flag, code, name FROM sales_rep ORDER BY id",
                |r| {
                    Ok(SalesRepRow {
                        rec: r.get(0)?,
                        flag: text(r, 1)?,
                        code: text(r, 2)?,
                        name: text(r, 3)?,
                    })
                },
            )?,
            categories: query(conn, "SELECT id, name FROM category ORDER BY id", |r| {
                Ok(CategoryRow {
                    rec: r.get(0)?,
                    name: text(r, 1)?,
                })
            })?,
            vehicle_models: query(
                conn,
                "SELECT id, brand, model FROM vehicle_model ORDER BY id",
                |r| {
                    Ok(VehicleModelRow {
                        rec: r.get(0)?,
                        brand: text(r, 1)?,
                        model: text(r, 2)?,
                    })
                },
            )?,
        })
    }
}

/// Text column; NULL reads as empty.
fn text(row: &Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

fn query<T>(
    conn: &Connection,
    sql: &str,
    map: impl Fn(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([], |r| map(r))?
        .collect::<std::result::Result<Vec<T>, _>>()?;
    Ok(rows)
}

/// SHA-256 of every file the source argument names: the file itself, or each regular
/// file directly inside a folder. Keys are file names, values are lower-case hex.
pub fn hash_sources(path: &Path) -> Result<BTreeMap<String, String>> {
    let files: Vec<PathBuf> = if path.is_dir() {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                files.push(entry.path());
            }
        }
        files.sort();
        files
    } else {
        vec![path.to_path_buf()]
    };
    let mut hashes = BTreeMap::new();
    for file in files {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = std::fs::read(&file)?;
        hashes.insert(name, hex::encode(Sha256::digest(&bytes)));
    }
    Ok(hashes)
}
