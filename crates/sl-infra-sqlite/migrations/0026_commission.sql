-- 0026_commission: F15 mechanics and commission.
--
-- Schemes and rules (F15 §6), commission entries (append-only ledger of what a
-- mechanic has earned on invoices, returns, voids and reassignments), commission
-- payments (CP-), the cheque source for an issued commission cheque, the CP number
-- series, the owner-only `commission.schemes` permission, and the reassignment rule:
-- a posted invoice's mechanic may change until a commission entry of it is paid.

PRAGMA defer_foreign_keys = ON;

------------------------------------------------------------------------------
-- Schemes: header columns for maintenance (the header table is from 0005).
------------------------------------------------------------------------------

ALTER TABLE commission_schemes ADD COLUMN is_active INTEGER NOT NULL DEFAULT 1
    CHECK (is_active IN (0, 1));
ALTER TABLE commission_schemes ADD COLUMN created_at TEXT NOT NULL DEFAULT '2000-01-01T00:00:00Z';
ALTER TABLE commission_schemes ADD COLUMN created_by INTEGER REFERENCES users(id);
ALTER TABLE commission_schemes ADD COLUMN updated_at TEXT;
ALTER TABLE commission_schemes ADD COLUMN updated_by INTEGER REFERENCES users(id);
ALTER TABLE commission_schemes ADD COLUMN row_version INTEGER NOT NULL DEFAULT 1
    CHECK (row_version >= 1);

-- Rules of a CATEGORY (rate) or FIXED_PER_ITEM (amount) scheme. A rule names exactly
-- one of a category, a make or an item (F15-FR-021).
CREATE TABLE commission_rules (
    id           INTEGER PRIMARY KEY,
    scheme_id    INTEGER NOT NULL REFERENCES commission_schemes(id),
    category_id  INTEGER REFERENCES categories(id),
    make_id      INTEGER REFERENCES makes(id),
    item_id      INTEGER REFERENCES items(id),
    rate_bp      INTEGER NOT NULL DEFAULT 0 CHECK (rate_bp BETWEEN 0 AND 10000),
    fixed_amount INTEGER NOT NULL DEFAULT 0 CHECK (fixed_amount >= 0),
    CHECK ((category_id IS NOT NULL) + (make_id IS NOT NULL) + (item_id IS NOT NULL) = 1)
);

CREATE UNIQUE INDEX idx_commission_rules_category
    ON commission_rules(scheme_id, category_id) WHERE category_id IS NOT NULL;
CREATE UNIQUE INDEX idx_commission_rules_make
    ON commission_rules(scheme_id, make_id) WHERE make_id IS NOT NULL;
CREATE UNIQUE INDEX idx_commission_rules_item
    ON commission_rules(scheme_id, item_id) WHERE item_id IS NOT NULL;

-- Tiered monthly settlement (F15-FR-021, F15-FR-025) is deferred: the table exists so
-- the schema matches F15 §6, but no service reads or writes it yet.
CREATE TABLE commission_tiers (
    id           INTEGER PRIMARY KEY,
    scheme_id    INTEGER NOT NULL REFERENCES commission_schemes(id),
    from_amount  INTEGER NOT NULL CHECK (from_amount >= 0),
    to_amount    INTEGER CHECK (to_amount IS NULL OR to_amount > from_amount),
    rate_bp      INTEGER NOT NULL DEFAULT 0 CHECK (rate_bp BETWEEN 0 AND 10000),
    fixed_amount INTEGER NOT NULL DEFAULT 0 CHECK (fixed_amount >= 0)
);

------------------------------------------------------------------------------
-- Commission payments (CP-). Immutable once posted except the print count and the
-- journal link, which is set right after the payment journal is written.
------------------------------------------------------------------------------

CREATE TABLE commission_payments (
    id                 INTEGER PRIMARY KEY,
    number             TEXT NOT NULL UNIQUE CHECK (length(trim(number)) > 0),
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    mechanic_id        INTEGER NOT NULL REFERENCES mechanics(id),
    amount             INTEGER NOT NULL CHECK (amount > 0),
    method             TEXT NOT NULL CHECK (method IN ('CASH', 'BANK_TRANSFER', 'CHEQUE')),
    cash_account_id    INTEGER REFERENCES cash_accounts(id),
    bank_account_id    INTEGER REFERENCES bank_accounts(id),
    cheque_id          INTEGER REFERENCES cheques(id),
    entry_count        INTEGER NOT NULL CHECK (entry_count > 0),
    journal_entry_id   INTEGER REFERENCES journal_entries(id),
    notes              TEXT,
    client_request_id  TEXT NOT NULL UNIQUE,
    printed_count      INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    created_at         TEXT NOT NULL,
    created_by         INTEGER NOT NULL REFERENCES users(id),
    CHECK (method <> 'CASH' OR (cash_account_id IS NOT NULL AND bank_account_id IS NULL
                                AND cheque_id IS NULL)),
    CHECK (method <> 'BANK_TRANSFER' OR (bank_account_id IS NOT NULL AND cash_account_id IS NULL
                                         AND cheque_id IS NULL)),
    CHECK (method <> 'CHEQUE' OR (bank_account_id IS NOT NULL AND cash_account_id IS NULL
                                  AND cheque_id IS NOT NULL))
);

CREATE INDEX idx_commission_payments_mechanic ON commission_payments(mechanic_id, business_date);

CREATE TRIGGER commission_payments_immutable BEFORE UPDATE ON commission_payments
WHEN NEW.id IS NOT OLD.id
  OR NEW.number IS NOT OLD.number
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.mechanic_id IS NOT OLD.mechanic_id
  OR NEW.amount IS NOT OLD.amount
  OR NEW.method IS NOT OLD.method
  OR NEW.cash_account_id IS NOT OLD.cash_account_id
  OR NEW.bank_account_id IS NOT OLD.bank_account_id
  OR NEW.cheque_id IS NOT OLD.cheque_id
  OR NEW.entry_count IS NOT OLD.entry_count
  OR NEW.client_request_id IS NOT OLD.client_request_id
  OR NEW.created_at IS NOT OLD.created_at
  OR NEW.created_by IS NOT OLD.created_by
  OR (OLD.journal_entry_id IS NOT NULL AND NEW.journal_entry_id IS NOT OLD.journal_entry_id)
  OR NEW.printed_count < OLD.printed_count
BEGIN
    SELECT RAISE(ABORT, 'commission_payments: a posted payment is immutable');
END;

CREATE TRIGGER commission_payments_no_delete BEFORE DELETE ON commission_payments
BEGIN
    SELECT RAISE(ABORT, 'commission_payments: a payment is never deleted');
END;

------------------------------------------------------------------------------
-- Commission entries. Append-only: a return, void or reassignment adds a negative
-- (or offsetting) row; an entry is never edited or deleted. Only the status moves
-- (PENDING -> PAYABLE -> PAID) and the payment and journal links are set.
------------------------------------------------------------------------------

CREATE TABLE commission_entries (
    id               INTEGER PRIMARY KEY,
    mechanic_id      INTEGER NOT NULL REFERENCES mechanics(id),
    scheme_id        INTEGER NOT NULL REFERENCES commission_schemes(id),
    invoice_id       INTEGER NOT NULL REFERENCES sales_invoices(id),
    kind             TEXT NOT NULL CHECK (kind IN (
                         'ACCRUAL', 'RETURN', 'VOID', 'REASSIGN_OUT', 'REASSIGN_IN')),
    source_type      TEXT NOT NULL CHECK (source_type IN (
                         'SALE', 'SALE_RETURN', 'SALE_VOID', 'SALE_REASSIGN')),
    source_id        INTEGER NOT NULL,
    doc_no           TEXT NOT NULL CHECK (length(trim(doc_no)) > 0),
    business_date    TEXT NOT NULL
                     CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    base_amount      INTEGER NOT NULL,
    amount           INTEGER NOT NULL CHECK (amount <> 0),
    status           TEXT NOT NULL CHECK (status IN ('PENDING', 'PAYABLE', 'PAID')),
    payment_id       INTEGER REFERENCES commission_payments(id),
    paid_at          TEXT,
    journal_entry_id INTEGER REFERENCES journal_entries(id),
    created_at       TEXT NOT NULL,
    created_by       INTEGER NOT NULL REFERENCES users(id),
    -- Earning rows are positive; reversing rows are negative (F15-FR-023).
    CHECK (kind NOT IN ('ACCRUAL', 'REASSIGN_IN') OR amount > 0),
    CHECK (kind IN ('ACCRUAL', 'REASSIGN_IN') OR amount < 0),
    -- Paid means a payment and a paid time; nothing else carries them.
    CHECK ((status = 'PAID') = (payment_id IS NOT NULL)),
    CHECK ((status = 'PAID') = (paid_at IS NOT NULL))
);

CREATE INDEX idx_commission_entries_mechanic_status ON commission_entries(mechanic_id, status);
CREATE INDEX idx_commission_entries_invoice ON commission_entries(invoice_id);
CREATE INDEX idx_commission_entries_payment ON commission_entries(payment_id);
CREATE INDEX idx_commission_entries_date ON commission_entries(business_date);

CREATE TRIGGER commission_entries_no_delete BEFORE DELETE ON commission_entries
BEGIN
    SELECT RAISE(ABORT, 'commission_entries: an entry is never deleted');
END;

CREATE TRIGGER commission_entries_identity_frozen BEFORE UPDATE ON commission_entries
WHEN NEW.id IS NOT OLD.id
  OR NEW.mechanic_id IS NOT OLD.mechanic_id
  OR NEW.scheme_id IS NOT OLD.scheme_id
  OR NEW.invoice_id IS NOT OLD.invoice_id
  OR NEW.kind IS NOT OLD.kind
  OR NEW.source_type IS NOT OLD.source_type
  OR NEW.source_id IS NOT OLD.source_id
  OR NEW.doc_no IS NOT OLD.doc_no
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.base_amount IS NOT OLD.base_amount
  OR NEW.amount IS NOT OLD.amount
  OR NEW.created_at IS NOT OLD.created_at
  OR NEW.created_by IS NOT OLD.created_by
BEGIN
    SELECT RAISE(ABORT, 'commission_entries: the amounts and links of an entry are immutable');
END;

-- A paid entry is final, and only a payable entry can be paid.
CREATE TRIGGER commission_entries_status_guard BEFORE UPDATE OF status ON commission_entries
WHEN OLD.status = 'PAID'
  OR (NEW.status = 'PAID' AND OLD.status <> 'PAYABLE')
BEGIN
    SELECT RAISE(ABORT, 'commission_entries: a paid entry is final; only a payable entry is paid');
END;

-- The payment and the journal link are set once.
CREATE TRIGGER commission_entries_links_set_once BEFORE UPDATE ON commission_entries
WHEN (OLD.payment_id IS NOT NULL AND NEW.payment_id IS NOT OLD.payment_id)
  OR (OLD.journal_entry_id IS NOT NULL AND NEW.journal_entry_id IS NOT OLD.journal_entry_id)
BEGIN
    SELECT RAISE(ABORT, 'commission_entries: the payment and journal links are set once');
END;

------------------------------------------------------------------------------
-- Issued commission cheques: the cheques table accepts the COMMISSION_PAYMENT source.
-- Rebuilt as in 0024; the payee is the mechanic (no supplier).
------------------------------------------------------------------------------

PRAGMA defer_foreign_keys = ON;

DROP TRIGGER cheques_identity_frozen;
DROP TRIGGER cheques_no_delete;
DROP TRIGGER cheques_bank_account_frozen;

CREATE TABLE cheques_new (
    id                     INTEGER PRIMARY KEY,
    direction              TEXT NOT NULL CHECK (direction IN ('IN', 'OUT')),
    status                 TEXT NOT NULL CHECK (status IN (
                               'RECEIVED', 'PDC', 'DEPOSITED', 'CLEARED',
                               'RETURNED', 'CLOSED', 'CANCELLED', 'ISSUED')),
    customer_id           INTEGER REFERENCES customers(id),
    supplier_id           INTEGER REFERENCES suppliers(id),
    payee                 TEXT,
    bank_id               INTEGER NOT NULL REFERENCES banks(id),
    branch                TEXT NOT NULL CHECK (length(trim(branch)) BETWEEN 1 AND 60),
    cheque_no             TEXT NOT NULL CHECK (length(trim(cheque_no)) BETWEEN 1 AND 20),
    cheque_date           TEXT NOT NULL
                          CHECK (cheque_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount                INTEGER NOT NULL CHECK (amount > 0),
    source_type           TEXT NOT NULL CHECK (source_type IN (
                              'SALE', 'RECEIPT', 'SUPPLIER_PAYMENT', 'COMMISSION_PAYMENT')),
    source_id             INTEGER,
    bank_account_id       INTEGER REFERENCES bank_accounts(id),
    deposit_id            INTEGER REFERENCES bank_deposits(id),
    cleared_date          TEXT
                          CHECK (cleared_date IS NULL
                                 OR cleared_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    bank_reconciliation_id INTEGER REFERENCES bank_reconciliations(id),
    return_reason         TEXT CHECK (return_reason IS NULL OR return_reason IN (
                               'INSUFFICIENT_FUNDS', 'SIGNATURE', 'STALE', 'STOPPED', 'OTHER')),
    charges               INTEGER NOT NULL DEFAULT 0 CHECK (charges >= 0),
    notes                 TEXT,
    created_at            TEXT NOT NULL,
    created_by            INTEGER NOT NULL REFERENCES users(id),
    updated_at            TEXT,
    updated_by            INTEGER REFERENCES users(id),
    row_version           INTEGER NOT NULL DEFAULT 1,
    CHECK (direction = 'IN' OR supplier_id IS NOT NULL OR payee IS NOT NULL),
    CHECK (direction = 'IN' OR status IN ('ISSUED', 'CLEARED', 'CANCELLED')),
    CHECK (direction = 'OUT' OR status IN (
               'RECEIVED', 'PDC', 'DEPOSITED', 'CLEARED', 'RETURNED', 'CLOSED', 'CANCELLED')),
    CHECK (cleared_date IS NULL OR status = 'CLEARED')
);

INSERT INTO cheques_new
    (id, direction, status, customer_id, supplier_id, payee, bank_id, branch, cheque_no,
     cheque_date, amount, source_type, source_id, bank_account_id, deposit_id, cleared_date,
     bank_reconciliation_id, return_reason, charges, notes,
     created_at, created_by, updated_at, updated_by, row_version)
SELECT id, direction, status, customer_id, supplier_id, payee, bank_id, branch, cheque_no,
       cheque_date, amount, source_type, source_id, bank_account_id, deposit_id, cleared_date,
       bank_reconciliation_id, return_reason, charges, notes,
       created_at, created_by, updated_at, updated_by, row_version
FROM cheques;

DROP TABLE cheques;
ALTER TABLE cheques_new RENAME TO cheques;

CREATE INDEX idx_cheques_customer ON cheques(customer_id);
CREATE INDEX idx_cheques_supplier ON cheques(supplier_id);
CREATE INDEX idx_cheques_bank_no ON cheques(bank_id, cheque_no);
CREATE INDEX idx_cheques_source ON cheques(source_type, source_id);
CREATE INDEX idx_cheques_status_date ON cheques(status, cheque_date);
CREATE INDEX idx_cheques_deposit ON cheques(deposit_id);

CREATE TRIGGER cheques_identity_frozen BEFORE UPDATE ON cheques
WHEN NEW.direction IS NOT OLD.direction
  OR NEW.customer_id IS NOT OLD.customer_id
  OR NEW.supplier_id IS NOT OLD.supplier_id
  OR NEW.payee IS NOT OLD.payee
  OR NEW.bank_id IS NOT OLD.bank_id
  OR NEW.branch IS NOT OLD.branch
  OR NEW.cheque_no IS NOT OLD.cheque_no
  OR NEW.cheque_date IS NOT OLD.cheque_date
  OR NEW.amount IS NOT OLD.amount
  OR NEW.source_type IS NOT OLD.source_type
  OR NEW.source_id IS NOT OLD.source_id
  OR NEW.created_at IS NOT OLD.created_at
  OR NEW.created_by IS NOT OLD.created_by
BEGIN
    SELECT RAISE(ABORT, 'cheques: the identity of a cheque is immutable');
END;

CREATE TRIGGER cheques_no_delete BEFORE DELETE ON cheques
BEGIN
    SELECT RAISE(ABORT, 'cheques: a cheque is never deleted');
END;

CREATE TRIGGER cheques_bank_account_frozen BEFORE UPDATE ON cheques
WHEN OLD.bank_account_id IS NOT NULL AND NEW.bank_account_id IS NOT OLD.bank_account_id
BEGIN
    SELECT RAISE(ABORT, 'cheques: the bank account of a cheque is fixed once set');
END;

------------------------------------------------------------------------------
-- Reassignment (F15-FR-011, F15-BR-003): the mechanic of a posted invoice may change
-- until one of its commission entries is paid. Every other posted-invoice guard stays.
------------------------------------------------------------------------------

DROP TRIGGER sales_invoices_posted_immutable;

CREATE TRIGGER sales_invoices_posted_immutable BEFORE UPDATE ON sales_invoices
WHEN OLD.status <> 'DRAFT' AND (
       OLD.status = 'VOID'
    OR NEW.status NOT IN ('POSTED', 'VOID')
    OR NEW.printed_count < OLD.printed_count
    OR (NEW.status = 'POSTED' AND (NEW.void_reason IS NOT NULL
                                   OR NEW.voided_by IS NOT NULL
                                   OR NEW.voided_at IS NOT NULL
                                   OR NEW.void_journal_entry_id IS NOT NULL))
    OR (NEW.status = 'VOID' AND (NEW.void_reason IS NULL
                                 OR length(trim(NEW.void_reason)) = 0
                                 OR NEW.voided_by IS NULL
                                 OR NEW.voided_at IS NULL))
    OR NEW.id IS NOT OLD.id
    OR NEW.number IS NOT OLD.number
    OR NEW.business_date IS NOT OLD.business_date
    OR NEW.customer_id IS NOT OLD.customer_id
    OR NEW.customer_name IS NOT OLD.customer_name
    OR NEW.customer_address IS NOT OLD.customer_address
    OR NEW.customer_phone IS NOT OLD.customer_phone
    OR NEW.salesperson_user_id IS NOT OLD.salesperson_user_id
    OR (NEW.mechanic_id IS NOT OLD.mechanic_id
        AND (OLD.status <> 'POSTED'
             OR EXISTS (SELECT 1 FROM commission_entries c
                        WHERE c.invoice_id = OLD.id AND c.status = 'PAID')))
    OR NEW.gross IS NOT OLD.gross
    OR NEW.line_discount_total IS NOT OLD.line_discount_total
    OR NEW.invoice_discount IS NOT OLD.invoice_discount
    OR NEW.tax_total IS NOT OLD.tax_total
    OR NEW.rounding IS NOT OLD.rounding
    OR NEW.net_total IS NOT OLD.net_total
    OR NEW.paid_total IS NOT OLD.paid_total
    OR NEW.on_account IS NOT OLD.on_account
    OR NEW.change_given IS NOT OLD.change_given
    OR NEW.cost_total IS NOT OLD.cost_total
    OR NEW.vehicle_no IS NOT OLD.vehicle_no
    OR NEW.notes IS NOT OLD.notes
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.posted_by IS NOT OLD.posted_by
    OR NEW.approval_id IS NOT OLD.approval_id
    OR NEW.client_request_id IS NOT OLD.client_request_id
    OR NEW.created_at IS NOT OLD.created_at
    OR NEW.created_by IS NOT OLD.created_by
    OR NEW.journal_entry_id IS NOT OLD.journal_entry_id
    OR (OLD.void_journal_entry_id IS NOT NULL
        AND NEW.void_journal_entry_id IS NOT OLD.void_journal_entry_id)
)
BEGIN
    SELECT RAISE(ABORT, 'sales_invoices: posted invoice is immutable');
END;

------------------------------------------------------------------------------
-- Owner-only scheme permission. The CP- number series is seeded in 0002
-- (F15-FR-030), so it is not inserted again here.
------------------------------------------------------------------------------

INSERT INTO role_permissions (role_id, permission) VALUES
    (2, 'commission.schemes');      -- Owner only: commission schemes (F15 §1 actors)

-- Built-in payment voucher layouts for the CP- document (F19 defaults, as SUPPLIER_PAYMENT).
INSERT INTO document_templates (doc_type, printer_kind, name, version, source, is_builtin, is_default, created_at, created_by) VALUES
    ('COMMISSION_PAYMENT', 'DOT_MATRIX', 'Dot-matrix commission payment voucher', 1,
     '{"columns":100,"lines_per_page":30,"show":{"signature_lines":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('COMMISSION_PAYMENT', 'A4', 'A4 commission payment voucher', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1);
