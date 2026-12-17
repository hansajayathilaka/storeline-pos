//! Repositories: one [`SqlTx`] over a connection implements every `sl-app`
//! repository port (backend plan §4.4). Inside a write it wraps the
//! `BEGIN IMMEDIATE` transaction; inside a read, a query-only reader.

mod audit;
mod auth;
mod backups;
mod cash_up;
mod cheques;
mod commission;
mod company;
mod documents;
mod gl;
mod items;
mod labels;
mod masters;
mod parties;
mod payables;
mod purchasing;
mod quotations;
mod receivables;
mod recurring;
mod refdata;
mod reports;
mod returns;
mod sales;
mod stock;
mod tax;
mod users;

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{
    ApprovalRepo, AuditRepo, BackupRepo, CashUpRepo, ChequeRepo, CompanyRepo, CustomerRepo,
    DocumentTemplateRepo, GlRepo, IdempotencyRepo, InsuranceRepo, ItemRepo, LabelRepo,
    MechanicRepo, PayablesRepo, PrintLogRepo, PrinterRepo, PurchasingRepo, QuotationRepo,
    ReceivablesRepo, RecoveryRepo, RefRepo, ReportRepo, ReturnsRepo, RoleRepo, SalesRepo,
    SeriesRepo, SessionRepo, SettingsRepo, StockDocRepo, StockRepo, SupplierRepo, TaxRepo, Tx,
    UserRepo,
};

/// Repositories bound to one connection or transaction.
pub struct SqlTx<'c> {
    pub(crate) conn: &'c Connection,
}

impl<'c> SqlTx<'c> {
    #[must_use]
    pub fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }
}

/// Map a SQLite error to the application error: constraint violations are a
/// `CONFLICT`, everything else `INTERNAL`. The SQLite text (table and column
/// names) is not shown to the user; the adapters log `INTERNAL` details under
/// an `error_id`, and a constraint failure carries its kind in `details`.
pub(crate) fn db_err(e: rusqlite::Error) -> AppError {
    if let rusqlite::Error::SqliteFailure(f, _) = &e
        && f.code == rusqlite::ErrorCode::ConstraintViolation
    {
        return AppError::conflict("The change conflicts with existing data")
            .with_details(serde_json::json!({ "reason": "CONSTRAINT" }));
    }
    AppError::internal(format!("database: {e}"))
}

impl From<crate::Error> for AppError {
    fn from(e: crate::Error) -> Self {
        match e {
            crate::Error::Sqlite(s) => db_err(s),
            other => AppError::internal(other.to_string()),
        }
    }
}

pub(crate) trait SqlResultExt<T> {
    fn app(self) -> AppResult<T>;
}

impl<T> SqlResultExt<T> for rusqlite::Result<T> {
    fn app(self) -> AppResult<T> {
        self.map_err(db_err)
    }
}

/// `query_row` that returns `None` for no rows.
pub(crate) fn opt<T>(r: rusqlite::Result<T>) -> AppResult<Option<T>> {
    r.optional().map_err(db_err)
}

/// Session and approval tokens are stored as SHA-256 (they are random and
/// long, so a fast hash is enough; the database never holds the token).
pub(crate) fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// Fail when an UPDATE touched no row.
pub(crate) fn one_row(n: usize, what: &str) -> AppResult<()> {
    if n == 0 {
        Err(AppError::not_found(format!("{what} not found")))
    } else {
        Ok(())
    }
}

impl Tx for SqlTx<'_> {
    fn schema_version(&self) -> AppResult<i64> {
        self.conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .app()
    }
    fn users(&self) -> &dyn UserRepo {
        self
    }
    fn roles(&self) -> &dyn RoleRepo {
        self
    }
    fn sessions(&self) -> &dyn SessionRepo {
        self
    }
    fn approvals(&self) -> &dyn ApprovalRepo {
        self
    }
    fn recovery(&self) -> &dyn RecoveryRepo {
        self
    }
    fn company(&self) -> &dyn CompanyRepo {
        self
    }
    fn settings(&self) -> &dyn SettingsRepo {
        self
    }
    fn series(&self) -> &dyn SeriesRepo {
        self
    }
    fn printers(&self) -> &dyn PrinterRepo {
        self
    }
    fn refdata(&self) -> &dyn RefRepo {
        self
    }
    fn items(&self) -> &dyn ItemRepo {
        self
    }
    fn customers(&self) -> &dyn CustomerRepo {
        self
    }
    fn suppliers(&self) -> &dyn SupplierRepo {
        self
    }
    fn mechanics(&self) -> &dyn MechanicRepo {
        self
    }
    fn stock(&self) -> &dyn StockRepo {
        self
    }
    fn labels(&self) -> &dyn LabelRepo {
        self
    }
    fn print_log(&self) -> &dyn PrintLogRepo {
        self
    }
    fn document_templates(&self) -> &dyn DocumentTemplateRepo {
        self
    }
    fn audit(&self) -> &dyn AuditRepo {
        self
    }
    fn idempotency(&self) -> &dyn IdempotencyRepo {
        self
    }
    fn gl(&self) -> &dyn GlRepo {
        self
    }
    fn stock_docs(&self) -> &dyn StockDocRepo {
        self
    }
    fn purchasing(&self) -> &dyn PurchasingRepo {
        self
    }
    fn sales(&self) -> &dyn SalesRepo {
        self
    }
    fn returns(&self) -> &dyn ReturnsRepo {
        self
    }
    fn receivables(&self) -> &dyn ReceivablesRepo {
        self
    }
    fn commission(&self) -> &dyn sl_app::ports::CommissionRepo {
        self
    }
    fn cheques(&self) -> &dyn ChequeRepo {
        self
    }
    fn payables(&self) -> &dyn PayablesRepo {
        self
    }
    fn tax(&self) -> &dyn TaxRepo {
        self
    }
    fn recurring(&self) -> &dyn sl_app::ports::RecurringRepo {
        self
    }
    fn reports(&self) -> &dyn ReportRepo {
        self
    }
    fn quotations(&self) -> &dyn QuotationRepo {
        self
    }
    fn insurance(&self) -> &dyn InsuranceRepo {
        self
    }
    fn cash_ups(&self) -> &dyn CashUpRepo {
        self
    }
    fn backups(&self) -> &dyn BackupRepo {
        self
    }
    fn master_import(&self) -> &dyn sl_app::ports::MasterImportRepo {
        self
    }
}
