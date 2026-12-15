//! `company_profile`, `settings`, `number_series`, `printer_profiles`,
//! `document_printer_map` (F02 §6).

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::params;
use sl_app::error::AppResult;
use sl_app::ports::{CompanyRepo, PrinterRepo, SeriesRepo, SeriesRow, SettingsRepo};
use sl_contract::dto::{CompanyProfile, DocumentPrinterMapEntry, PrinterKind, PrinterProfile};

impl CompanyRepo for SqlTx<'_> {
    fn get(&self) -> AppResult<Option<CompanyProfile>> {
        opt(self.conn.query_row(
            "SELECT name, proprietor, address1, address2, address3, phone1, phone2, email,
                    br_no, tax_reg_no, tagline, footer, row_version
             FROM company_profile WHERE id = 1",
            [],
            |r| {
                let s = |i: usize| -> rusqlite::Result<String> {
                    Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default())
                };
                Ok(CompanyProfile {
                    business_name: s(0)?,
                    proprietor: s(1)?,
                    address1: s(2)?,
                    address2: s(3)?,
                    address3: s(4)?,
                    phone1: s(5)?,
                    phone2: s(6)?,
                    email: s(7)?,
                    registration_no: s(8)?,
                    tax_registration_no: s(9)?,
                    tagline: s(10)?,
                    document_footer: s(11)?,
                    row_version: r.get(12)?,
                })
            },
        ))
    }

    fn save(&self, p: &CompanyProfile, at: &str, by: i64) -> AppResult<()> {
        let blank = |s: &String| (!s.is_empty()).then(|| s.clone());
        self.conn
            .execute(
                "INSERT INTO company_profile
                     (id, name, proprietor, address1, address2, address3, phone1, phone2, email,
                      br_no, tax_reg_no, tagline, footer, updated_at, updated_by)
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT (id) DO UPDATE SET
                     name = excluded.name, proprietor = excluded.proprietor,
                     address1 = excluded.address1, address2 = excluded.address2,
                     address3 = excluded.address3, phone1 = excluded.phone1,
                     phone2 = excluded.phone2, email = excluded.email, br_no = excluded.br_no,
                     tax_reg_no = excluded.tax_reg_no, tagline = excluded.tagline,
                     footer = excluded.footer, updated_at = excluded.updated_at,
                     updated_by = excluded.updated_by, row_version = row_version + 1",
                params![
                    p.business_name,
                    blank(&p.proprietor),
                    blank(&p.address1),
                    blank(&p.address2),
                    blank(&p.address3),
                    blank(&p.phone1),
                    blank(&p.phone2),
                    blank(&p.email),
                    blank(&p.registration_no),
                    blank(&p.tax_registration_no),
                    blank(&p.tagline),
                    blank(&p.document_footer),
                    at,
                    by
                ],
            )
            .app()
            .map(|_| ())
    }
}

impl SettingsRepo for SqlTx<'_> {
    fn overrides(&self) -> AppResult<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value_json FROM settings ORDER BY key")
            .app()?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn upsert(&self, key: &str, value_json: &str, at: &str, by: i64) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO settings (key, value_json, updated_at, updated_by)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json,
                     updated_at = excluded.updated_at, updated_by = excluded.updated_by",
                params![key, value_json, at, by],
            )
            .app()
            .map(|_| ())
    }
}

fn series_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SeriesRow> {
    Ok(SeriesRow {
        code: r.get(0)?,
        prefix: r.get(1)?,
        next_number: r.get(2)?,
        padding: r.get(3)?,
        yearly_reset: r.get::<_, String>(4)? == "YEARLY",
        last_reset_year: r.get(5)?,
        row_version: r.get(6)?,
    })
}

const SERIES_COLS: &str =
    "code, prefix, next_number, padding, reset_policy, last_reset_year, row_version";

impl SeriesRepo for SqlTx<'_> {
    fn list(&self) -> AppResult<Vec<SeriesRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {SERIES_COLS} FROM number_series ORDER BY rowid"
            ))
            .app()?;
        stmt.query_map([], series_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn get(&self, code: &str) -> AppResult<Option<SeriesRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {SERIES_COLS} FROM number_series WHERE code = ?1"),
            [code],
            series_row,
        ))
    }

    fn save(&self, row: &SeriesRow) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE number_series SET prefix = ?2, next_number = ?3, padding = ?4,
                        reset_policy = ?5, last_reset_year = ?6, row_version = row_version + 1
                 WHERE code = ?1",
                params![
                    row.code,
                    row.prefix,
                    row.next_number,
                    row.padding,
                    if row.yearly_reset { "YEARLY" } else { "NEVER" },
                    row.last_reset_year
                ],
            )
            .app()?;
        one_row(n, "Number series")
    }
}

impl PrinterRepo for SqlTx<'_> {
    fn profiles(&self) -> AppResult<Vec<PrinterProfile>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT p.id, p.name, p.kind, p.os_printer_name, p.columns, p.lines_per_page,
                        p.condensed, p.cut_paper, p.drawer_kick, p.is_active,
                        EXISTS (SELECT 1 FROM document_printer_map m
                                WHERE m.printer_profile_id = p.id AND m.user_id IS NULL)
                 FROM printer_profiles p ORDER BY p.name",
            )
            .app()?;
        stmt.query_map([], |r| {
            let kind: String = r.get(2)?;
            Ok(PrinterProfile {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: PrinterKind::parse(&kind).unwrap_or(PrinterKind::Pdf),
                os_printer_name: r.get(3)?,
                columns: r.get(4)?,
                lines_per_page: r.get(5)?,
                condensed: r.get(6)?,
                cut_paper: r.get(7)?,
                drawer_kick: r.get(8)?,
                is_active: r.get(9)?,
                is_default: r.get(10)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn document_map(&self) -> AppResult<Vec<DocumentPrinterMapEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT doc_type, user_id, printer_profile_id, copies
                 FROM document_printer_map ORDER BY doc_type, user_id",
            )
            .app()?;
        stmt.query_map([], |r| {
            Ok(DocumentPrinterMapEntry {
                doc_type: r.get(0)?,
                user_id: r.get(1)?,
                printer_profile_id: r.get(2)?,
                copies: r.get(3)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }
}
