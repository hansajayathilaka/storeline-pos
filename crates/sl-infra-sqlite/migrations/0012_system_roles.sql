-- 0012_system_roles: seed the five default roles and their permissions from
-- users-and-roles §2. The two "◐" (limited) entries are split into separate
-- permissions: customers.create (cashier) and reports.sales.own_day (cashier).

INSERT INTO roles
    (id, code, name, is_system, allow_pin_login, idle_minutes, backdate_days, created_at, created_by)
VALUES
    (2, 'OWNER',        'Owner',        1, 1, 60, 0, '2000-01-01T00:00:00Z', 1),
    (3, 'MANAGER',      'Manager',      1, 1, 60, 0, '2000-01-01T00:00:00Z', 1),
    (4, 'CASHIER',      'Cashier',      1, 1, 15, 0, '2000-01-01T00:00:00Z', 1),
    (5, 'STOREKEEPER',  'Storekeeper',  1, 1, 60, 0, '2000-01-01T00:00:00Z', 1),
    (6, 'ACCOUNTANT',   'Accountant',   1, 1, 60, 0, '2000-01-01T00:00:00Z', 1);

-- Owner: every permission in the matrix.
INSERT INTO role_permissions (role_id, permission) VALUES
    (2, 'sales.invoice.create'), (2, 'sales.invoice.price_below_cost'), (2, 'sales.invoice.void'),
    (2, 'sales.cash_up.approve'), (2, 'sales.return.create'), (2, 'sales.return.without_invoice'),
    (2, 'sales.quotation.*'), (2, 'sales.insurance_bill.*'), (2, 'sales.reprint'),
    (2, 'items.view_cost'), (2, 'items.edit'), (2, 'items.edit_price'),
    (2, 'stock.receive'), (2, 'stock.count'), (2, 'stock.adjust.approve'), (2, 'labels.print'),
    (2, 'customers.edit'), (2, 'receivables.receipt'), (2, 'receivables.adjust'),
    (2, 'cheques.manage'), (2, 'suppliers.edit'), (2, 'payables.payment'), (2, 'payables.adjust'),
    (2, 'mechanics.manage'), (2, 'commission.pay'),
    (2, 'gl.voucher'), (2, 'gl.journal'), (2, 'gl.period.close'), (2, 'gl.year.close'),
    (2, 'documents.backdate'),
    (2, 'reports.sales'), (2, 'reports.profit'), (2, 'reports.export'),
    (2, 'settings.*'), (2, 'users.*'), (2, 'roles.*'),
    (2, 'backup.run'), (2, 'backup.restore'), (2, 'audit.view');

-- Manager: every matrix entry except GL, settings/users/roles, backup.restore and audit.
INSERT INTO role_permissions (role_id, permission) VALUES
    (3, 'sales.invoice.create'), (3, 'sales.invoice.price_below_cost'), (3, 'sales.invoice.void'),
    (3, 'sales.cash_up.approve'), (3, 'sales.return.create'), (3, 'sales.return.without_invoice'),
    (3, 'sales.quotation.*'), (3, 'sales.insurance_bill.*'), (3, 'sales.reprint'),
    (3, 'items.view_cost'), (3, 'items.edit'), (3, 'items.edit_price'),
    (3, 'stock.receive'), (3, 'stock.count'), (3, 'stock.adjust.approve'), (3, 'labels.print'),
    (3, 'customers.edit'), (3, 'receivables.receipt'), (3, 'receivables.adjust'),
    (3, 'cheques.manage'), (3, 'suppliers.edit'), (3, 'payables.payment'), (3, 'payables.adjust'),
    (3, 'mechanics.manage'), (3, 'commission.pay'),
    (3, 'documents.backdate'),
    (3, 'reports.sales'), (3, 'reports.profit'), (3, 'reports.export'),
    (3, 'backup.run');

-- Cashier: counter sales and receipts only; "customers ◐ create" and
-- "reports.sales ◐ own day" become the limited permissions.
INSERT INTO role_permissions (role_id, permission) VALUES
    (4, 'sales.invoice.create'), (4, 'sales.return.create'),
    (4, 'sales.quotation.*'), (4, 'sales.insurance_bill.*'), (4, 'sales.reprint'),
    (4, 'labels.print'),
    (4, 'customers.create'), (4, 'receivables.receipt'),
    (4, 'reports.sales.own_day'),
    (4, 'backup.run');

-- Storekeeper: stock and items, no pricing.
INSERT INTO role_permissions (role_id, permission) VALUES
    (5, 'items.view_cost'), (5, 'items.edit'),
    (5, 'stock.receive'), (5, 'stock.count'), (5, 'labels.print'),
    (5, 'suppliers.edit'),
    (5, 'backup.run');

-- Accountant: ledger, payables/receivables, reports, no pricing or posting.
INSERT INTO role_permissions (role_id, permission) VALUES
    (6, 'sales.reprint'), (6, 'items.view_cost'),
    (6, 'customers.edit'), (6, 'receivables.receipt'), (6, 'receivables.adjust'),
    (6, 'cheques.manage'), (6, 'suppliers.edit'), (6, 'payables.payment'), (6, 'payables.adjust'),
    (6, 'mechanics.manage'), (6, 'commission.pay'),
    (6, 'gl.voucher'), (6, 'gl.journal'), (6, 'gl.period.close'),
    (6, 'documents.backdate'),
    (6, 'reports.sales'), (6, 'reports.profit'), (6, 'reports.export'),
    (6, 'backup.run');
