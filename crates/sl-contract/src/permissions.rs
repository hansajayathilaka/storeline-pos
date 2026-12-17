//! Permission names (users-and-roles §2) and the permission catalogue.
//!
//! The seed matrix grants the rows of users-and-roles §2. A limited (◐) entry is
//! its own permission (`customers.create`, `reports.sales.own_day`). Wildcards
//! (`settings.*`, …) are grantable as written and match every permission that
//! starts with the area prefix (`sl_domain::auth::PermissionSet::allows`). The
//! concrete permissions under a wildcard (`settings.view`, `users.edit`, …) are
//! what services check; they are listed too, so a custom role can hold one of
//! them without the whole area.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

macro_rules! permissions {
    ($( $konst:ident = $name:literal, $group:literal; )*) => {
        $( pub const $konst: &str = $name; )*

        /// Every grantable permission, in catalogue order.
        pub const PERMISSIONS: &[PermissionInfo] = &[
            $( PermissionInfo { name: $name, group: $group, description_key: concat!("perm.", $name) }, )*
        ];
    };
}

/// One catalogue entry. `description_key` is the i18n key the UI shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionInfo {
    pub name: &'static str,
    pub group: &'static str,
    pub description_key: &'static str,
}

impl PermissionInfo {
    /// Whether this entry is an `area.*` wildcard.
    #[must_use]
    pub fn is_wildcard(&self) -> bool {
        self.name.ends_with(".*")
    }
}

permissions! {
    // Sales (F06–F09)
    SALES_INVOICE_CREATE = "sales.invoice.create", "sales";
    SALES_INVOICE_PRICE_BELOW_COST = "sales.invoice.price_below_cost", "sales";
    SALES_INVOICE_VOID = "sales.invoice.void", "sales";
    SALES_CASH_UP_APPROVE = "sales.cash_up.approve", "sales";
    SALES_RETURN_CREATE = "sales.return.create", "sales";
    SALES_RETURN_WITHOUT_INVOICE = "sales.return.without_invoice", "sales";
    SALES_QUOTATION_ALL = "sales.quotation.*", "sales";
    SALES_INSURANCE_BILL_ALL = "sales.insurance_bill.*", "sales";
    SALES_REPRINT = "sales.reprint", "sales";
    SALES_INVOICE_DISCOUNT_ABOVE_MAX = "sales.invoice.discount_above_max", "sales";
    SALES_DRAFT_VIEW_ALL = "sales.draft.view_all", "sales";
    // Items and stock (F04, F05, F13, F14)
    ITEMS_VIEW_COST = "items.view_cost", "items";
    ITEMS_EDIT = "items.edit", "items";
    ITEMS_EDIT_PRICE = "items.edit_price", "items";
    ITEMS_LAST_COST_APPROVE = "items.last_cost.approve", "items";
    STOCK_RECEIVE = "stock.receive", "stock";
    STOCK_RECEIVE_POST = "stock.receive.post", "stock";
    STOCK_RECEIVE_REVERSE = "stock.receive.reverse", "stock";
    STOCK_COUNT = "stock.count", "stock";
    STOCK_ADJUST_APPROVE = "stock.adjust.approve", "stock";
    STOCK_VIEW = "stock.view", "stock";
    STOCK_ADJUST = "stock.adjust", "stock";
    STOCK_OPENING_APPROVE = "stock.opening.approve", "stock";
    LABELS_PRINT = "labels.print", "stock";
    // Customers and receivables (F10, F11)
    CUSTOMERS_EDIT = "customers.edit", "customers";
    CUSTOMERS_CREATE = "customers.create", "customers";
    RECEIVABLES_RECEIPT = "receivables.receipt", "customers";
    RECEIVABLES_ADJUST = "receivables.adjust", "customers";
    RECEIVABLES_RECEIPT_REVERSE = "receivables.receipt.reverse", "customers";
    RECEIVABLES_RECEIPT_DISCOUNT = "receivables.receipt.discount", "customers";
    RECEIVABLES_WRITE_OFF = "receivables.write_off", "customers";
    CHEQUES_MANAGE = "cheques.manage", "customers";
    CHEQUES_DEPOSIT_EARLY = "cheques.deposit.early", "customers";
    // Suppliers and payables (F12)
    SUPPLIERS_EDIT = "suppliers.edit", "suppliers";
    PAYABLES_PAYMENT = "payables.payment", "suppliers";
    PAYABLES_ADJUST = "payables.adjust", "suppliers";
    // Mechanics (F15)
    MECHANICS_MANAGE = "mechanics.manage", "mechanics";
    COMMISSION_PAY = "commission.pay", "mechanics";
    COMMISSION_SCHEMES = "commission.schemes", "mechanics";
    // Ledger (F16)
    GL_VOUCHER = "gl.voucher", "gl";
    GL_JOURNAL = "gl.journal", "gl";
    GL_PERIOD_CLOSE = "gl.period.close", "gl";
    GL_YEAR_CLOSE = "gl.year.close", "gl";
    GL_VIEW = "gl.view", "gl";
    GL_ACCOUNTS_MANAGE = "gl.accounts.manage", "gl";
    GL_PERIOD_REOPEN = "gl.period.reopen", "gl";
    GL_BANK_RECONCILE = "gl.bank.reconcile", "gl";
    DOCUMENTS_BACKDATE = "documents.backdate", "gl";
    // Reports (F18)
    REPORTS_SALES = "reports.sales", "reports";
    REPORTS_SALES_OWN_DAY = "reports.sales.own_day", "reports";
    REPORTS_PROFIT = "reports.profit", "reports";
    REPORTS_EXPORT = "reports.export", "reports";
    // Administration (F01, F02, F20, F21)
    SETTINGS_ALL = "settings.*", "admin";
    SETTINGS_VIEW = "settings.view", "admin";
    SETTINGS_EDIT = "settings.edit", "admin";
    SETTINGS_OWNER_ONLY = "settings.owner_only", "admin";
    USERS_ALL = "users.*", "admin";
    USERS_VIEW = "users.view", "admin";
    USERS_EDIT = "users.edit", "admin";
    ROLES_ALL = "roles.*", "admin";
    ROLES_VIEW = "roles.view", "admin";
    ROLES_EDIT = "roles.edit", "admin";
    BACKUP_RUN = "backup.run", "admin";
    BACKUP_RESTORE = "backup.restore", "admin";
    MASTERS_IMPORT = "masters.import", "admin";
    INTEGRITY_RUN = "integrity.run", "admin";
    MAINTENANCE_RUN = "maintenance.run", "admin";
    AUDIT_VIEW = "audit.view", "admin";
}

/// Reference lists (F03) are edited by the roles that maintain items: Owner,
/// Manager, Storekeeper (F03 §2). There is no separate matrix row.
pub const REFDATA_EDIT: &str = ITEMS_EDIT;

/// Whether `name` is in the catalogue.
#[must_use]
pub fn is_known(name: &str) -> bool {
    PERMISSIONS.iter().any(|p| p.name == name)
}

/// A catalogue entry as sent to the UI (`permissions_catalogue`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PermissionDef {
    pub key: String,
    pub module: String,
    pub description_key: String,
    pub is_wildcard: bool,
}

impl From<&PermissionInfo> for PermissionDef {
    fn from(p: &PermissionInfo) -> Self {
        Self {
            key: p.name.to_string(),
            module: p.group.to_string(),
            description_key: p.description_key.to_string(),
            is_wildcard: p.is_wildcard(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn catalogue_has_no_duplicates() {
        let names: BTreeSet<&str> = PERMISSIONS.iter().map(|p| p.name).collect();
        assert_eq!(names.len(), PERMISSIONS.len());
    }

    #[test]
    fn every_matrix_row_is_in_the_catalogue() {
        // users-and-roles §2, row by row (wildcards as written, ◐ split).
        for name in [
            "sales.invoice.create",
            "sales.invoice.price_below_cost",
            "sales.invoice.void",
            "sales.cash_up.approve",
            "sales.return.create",
            "sales.return.without_invoice",
            "sales.quotation.*",
            "sales.insurance_bill.*",
            "sales.reprint",
            "items.view_cost",
            "items.edit",
            "items.edit_price",
            "items.last_cost.approve",
            "stock.receive",
            "stock.count",
            "stock.adjust.approve",
            "stock.view",
            "stock.adjust",
            "stock.opening.approve",
            "labels.print",
            "customers.edit",
            "customers.create",
            "receivables.receipt",
            "receivables.adjust",
            "receivables.receipt.reverse",
            "receivables.receipt.discount",
            "receivables.write_off",
            "cheques.manage",
            "cheques.deposit.early",
            "suppliers.edit",
            "payables.payment",
            "payables.adjust",
            "mechanics.manage",
            "commission.pay",
            "gl.voucher",
            "gl.journal",
            "gl.period.close",
            "gl.year.close",
            "gl.view",
            "gl.accounts.manage",
            "gl.period.reopen",
            "gl.bank.reconcile",
            "documents.backdate",
            "reports.sales",
            "reports.sales.own_day",
            "reports.profit",
            "reports.export",
            "settings.*",
            "users.*",
            "roles.*",
            "backup.run",
            "backup.restore",
            "integrity.run",
            "maintenance.run",
            "audit.view",
        ] {
            assert!(is_known(name), "{name} missing from PERMISSIONS");
        }
    }

    #[test]
    fn wildcards_are_flagged() {
        let wild: Vec<&str> = PERMISSIONS
            .iter()
            .filter(|p| p.is_wildcard())
            .map(|p| p.name)
            .collect();
        assert_eq!(
            wild,
            [
                "sales.quotation.*",
                "sales.insurance_bill.*",
                "settings.*",
                "users.*",
                "roles.*"
            ]
        );
    }
}
