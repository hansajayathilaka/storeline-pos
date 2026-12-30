//! Schema migrations (backend plan §3.2).
//!
//! One explicit, ordered list of migration file names. The [`migration_set!`]
//! macro turns it into both [`MIGRATION_SOURCES`] (name + compiled-in SQL) and
//! [`MIGRATIONS`] (the `rusqlite_migration` steps), so the two can never drift
//! apart or be reordered independently.
//!
//! `migrations/CHECKSUMS` pins the SHA-256 of every applied file. The
//! `migrations_are_append_only` test compares it with the SQL compiled into this
//! crate, and `cargo xtask check-migrations` compares it with `main` so an edit
//! to an applied migration cannot be hidden by updating `CHECKSUMS` in the same
//! change.

use crate::db::Db;
use crate::error::Result;
use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

macro_rules! migration_set {
    ($($file:literal),+ $(,)?) => {
        /// `(file name, SQL)` of every migration, in application order.
        pub const MIGRATION_SOURCES: &[(&str, &str)] = &[
            $(($file, include_str!(concat!("../migrations/", $file)))),+
        ];

        /// The ordered migration set, in application order.
        pub static MIGRATIONS: &[M] = &[
            $(M::up(include_str!(concat!("../migrations/", $file)))),+
        ];
    };
}

migration_set!(
    "0001_auth.sql",
    "0002_company_settings_printing.sql",
    "0003_audit_backup_import.sql",
    "0004_refdata.sql",
    "0005_parties.sql",
    "0006_items.sql",
    "0007_items_fts.sql",
    "0008_stock_core.sql",
    "0009_sales_core.sql",
    "0010_grn_core.sql",
    "0011_labels.sql",
    "0012_system_roles.sql",
    "0013_posted_document_guards.sql",
    "0014_indexes_and_ledger_guards.sql",
    "0015_role_permission_implications.sql",
    "0016_approval_binding.sql",
    "0017_gl_core.sql",
    "0018_stock_ledger_core.sql",
    "0019_purchasing.sql",
    "0020_ap_entry_document_unique.sql",
    "0021_grn_link_guards.sql",
    "0022_sales_invoicing.sql",
    "0023_returns_receivables.sql",
    "0024_cheques_payables.sql",
    "0025_documents_print_labels.sql",
    "0026_commission.sql",
    "0027_tax.sql",
    "0028_legacy_import.sql",
    "0029_report_presets.sql",
    "0030_quotations_insurance.sql",
    "0031_cash_up_backup.sql",
    "0032_backup_maintenance.sql",
    "0033_bank_reconciliation.sql",
    "0034_year_close.sql",
    "0035_commission_tiers_setoff.sql",
    "0036_customer_notes_write_off.sql",
    "0037_label_template_default.sql",
    "0038_turnover_levy.sql",
    "0039_recurring_vouchers.sql",
    "0040_voucher_print_templates.sql",
    "0041_voucher_cheques.sql",
    "0042_journal_scheduled_reversals.sql",
    "0043_masters_import_permission.sql",
    "0044_item_fitments_unique.sql",
    "0045_deactivate_customer_suppliers.sql",
);

/// The `migrations/CHECKSUMS` file as compiled into this crate.
pub const CHECKSUMS: &str = include_str!("../migrations/CHECKSUMS");

/// The latest schema version (== the number of migrations).
pub fn schema_version() -> i32 {
    MIGRATIONS.len() as i32
}

/// Apply all pending migrations to a database (already open with pragmas applied).
pub fn migrate(db: &Db) -> Result<()> {
    db.write(|conn| {
        Migrations::from_slice(MIGRATIONS).to_latest(conn)?;
        Ok(())
    })
}

/// Read `PRAGMA user_version`.
pub fn current_version(conn: &Connection) -> Result<i32> {
    let v: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(v)
}
