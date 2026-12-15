-- 0022_sales_invoicing: F06 counter-sale invoicing core (slice 12).
--
-- Adds what posting a counter sale needs beyond 0009/0013:
--   * journal links on the invoice (as 0021 does for GRNs): the sale's journal
--     entry and, after a void, the reversing entry. Frozen once set;
--   * the price reason of a line (FREE for a zero price, F06-BR-002);
--   * `cheques` (F11 §7, minimal: the cheques a sale receives, F06-FR-025), and
--     the cheque link of `sales_tenders`, which is rebuilt to add its FK
--     (backend plan §3.3);
--   * `ar_entries` and `ar_allocations` (F10 §6, append-only): the receivables
--     ledger. A credit sale's amount on account is a `SALE` entry; a void adds a
--     `SALE_VOID` entry. Allocations are written by receipts (F10, not yet built)
--     and block a void (F06-FR-033, F06-AC-007);
--   * the posting key SALE.SERVICE (non-stock lines, account 4200) and the two
--     owner-granted permissions of this slice.
--
-- Earlier migrations are not edited (rule: never edit an applied migration).

------------------------------------------------------------------------------
-- Columns
------------------------------------------------------------------------------

ALTER TABLE sales_invoices ADD COLUMN journal_entry_id INTEGER REFERENCES journal_entries(id);
ALTER TABLE sales_invoices ADD COLUMN void_journal_entry_id INTEGER REFERENCES journal_entries(id);

ALTER TABLE sales_invoice_lines ADD COLUMN price_reason TEXT
    CHECK (price_reason IS NULL OR length(trim(price_reason)) BETWEEN 1 AND 60);

------------------------------------------------------------------------------
-- Cheques (F11 §7, the part a counter sale needs)
------------------------------------------------------------------------------

CREATE TABLE cheques (
    id              INTEGER PRIMARY KEY,
    direction       TEXT NOT NULL CHECK (direction IN ('IN', 'OUT')),
    status          TEXT NOT NULL CHECK (status IN (
                        'RECEIVED', 'PDC', 'DEPOSITED', 'CLEARED',
                        'RETURNED', 'CLOSED', 'CANCELLED', 'ISSUED')),
    customer_id     INTEGER REFERENCES customers(id),
    supplier_id     INTEGER REFERENCES suppliers(id),
    payee           TEXT,
    bank_id         INTEGER NOT NULL REFERENCES banks(id),
    branch          TEXT NOT NULL CHECK (length(trim(branch)) BETWEEN 1 AND 60),
    cheque_no       TEXT NOT NULL CHECK (length(trim(cheque_no)) BETWEEN 1 AND 20),
    cheque_date     TEXT NOT NULL
                    CHECK (cheque_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount          INTEGER NOT NULL CHECK (amount > 0),
    source_type     TEXT NOT NULL CHECK (source_type IN ('SALE')),
    source_id       INTEGER,
    return_reason   TEXT,
    charges         INTEGER NOT NULL DEFAULT 0 CHECK (charges >= 0),
    notes           TEXT,
    created_at      TEXT NOT NULL,
    created_by      INTEGER NOT NULL REFERENCES users(id),
    updated_at      TEXT,
    updated_by      INTEGER REFERENCES users(id),
    row_version     INTEGER NOT NULL DEFAULT 1,
    CHECK (direction = 'IN' OR supplier_id IS NOT NULL OR payee IS NOT NULL)
);

CREATE INDEX idx_cheques_customer ON cheques(customer_id);
CREATE INDEX idx_cheques_bank_no ON cheques(bank_id, cheque_no);
CREATE INDEX idx_cheques_source ON cheques(source_type, source_id);

-- What a cheque is (who, which bank, which number, which amount, which document)
-- never changes. Its status moves through the F11 life cycle; a cheque is never
-- deleted.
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

------------------------------------------------------------------------------
-- sales_tenders: add the cheque FK (rebuild, backend plan §3.2 / §3.3).
-- The copy runs before any guard trigger exists on the new table, so posted
-- tenders copy across unchanged.
------------------------------------------------------------------------------

CREATE TABLE sales_tenders_new (
    id          INTEGER PRIMARY KEY,
    invoice_id  INTEGER NOT NULL REFERENCES sales_invoices(id),
    kind        TEXT NOT NULL CHECK (kind IN ('CASH', 'CHEQUE', 'CARD', 'ON_ACCOUNT')),
    amount      INTEGER NOT NULL CHECK (amount > 0),
    cheque_id   INTEGER REFERENCES cheques(id),
    reference   TEXT,
    -- The cheque details as entered on a DRAFT, kept until posting writes the
    -- cheque record (F06-FR-022). NULL for other kinds.
    bank_id     INTEGER REFERENCES banks(id),
    branch      TEXT CHECK (branch IS NULL OR length(trim(branch)) BETWEEN 1 AND 60),
    cheque_no   TEXT CHECK (cheque_no IS NULL OR length(trim(cheque_no)) BETWEEN 1 AND 20),
    cheque_date TEXT CHECK (cheque_date IS NULL
                            OR cheque_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')
);

INSERT INTO sales_tenders_new (id, invoice_id, kind, amount, cheque_id, reference)
SELECT id, invoice_id, kind, amount, cheque_id, reference FROM sales_tenders;

DROP TABLE sales_tenders;
ALTER TABLE sales_tenders_new RENAME TO sales_tenders;

-- At most one ON_ACCOUNT tender per invoice (F06-FR-023).
CREATE UNIQUE INDEX idx_sales_tenders_one_on_account ON sales_tenders(invoice_id)
    WHERE kind = 'ON_ACCOUNT';
CREATE INDEX idx_sales_tenders_invoice ON sales_tenders(invoice_id);
CREATE UNIQUE INDEX idx_sales_tenders_cheque ON sales_tenders(cheque_id)
    WHERE cheque_id IS NOT NULL;

CREATE TRIGGER sales_tenders_insert_guard BEFORE INSERT ON sales_tenders
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_tenders: tenders may only be added to a DRAFT invoice');
END;

CREATE TRIGGER sales_tenders_update_guard BEFORE UPDATE ON sales_tenders
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) IS NOT 'DRAFT'
  OR (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_tenders: tenders of a posted invoice are immutable');
END;

CREATE TRIGGER sales_tenders_delete_guard BEFORE DELETE ON sales_tenders
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_tenders: tenders of a posted invoice are immutable');
END;

------------------------------------------------------------------------------
-- Posted invoices: the journal links are frozen (as 0021 does for GRNs).
-- The void link is set only on the POSTED -> VOID transition.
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
    OR NEW.mechanic_id IS NOT OLD.mechanic_id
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
-- Receivables ledger (F10 §6, append-only). Amounts are signed like ap_entries:
-- + owed by the customer (a credit sale), − a void that undoes it.
------------------------------------------------------------------------------

CREATE TABLE ar_entries (
    id             INTEGER PRIMARY KEY,
    customer_id    INTEGER NOT NULL REFERENCES customers(id),
    business_date  TEXT NOT NULL
                   CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    doc_type       TEXT NOT NULL CHECK (doc_type IN ('SALE', 'SALE_VOID')),
    doc_id         INTEGER NOT NULL,
    doc_no         TEXT NOT NULL,
    amount         INTEGER NOT NULL CHECK (amount <> 0),
    created_at     TEXT NOT NULL,
    created_by     INTEGER NOT NULL REFERENCES users(id)
);

-- One debit and at most one undo per document (a double post cannot book twice).
CREATE UNIQUE INDEX ux_ar_entries_doc ON ar_entries(doc_type, doc_id);
CREATE INDEX idx_ar_entries_customer ON ar_entries(customer_id, id);

CREATE TRIGGER ar_entries_sign_by_type BEFORE INSERT ON ar_entries
WHEN (NEW.doc_type = 'SALE' AND NEW.amount <= 0)
  OR (NEW.doc_type = 'SALE_VOID' AND NEW.amount >= 0)
BEGIN
    SELECT RAISE(ABORT, 'ar_entries: the amount sign does not match the document type');
END;

CREATE TRIGGER ar_entries_no_update BEFORE UPDATE ON ar_entries
BEGIN
    SELECT RAISE(ABORT, 'ar_entries is append-only');
END;

CREATE TRIGGER ar_entries_no_delete BEFORE DELETE ON ar_entries
BEGIN
    SELECT RAISE(ABORT, 'ar_entries is append-only');
END;

CREATE TABLE ar_allocations (
    id           INTEGER PRIMARY KEY,
    entry_id     INTEGER NOT NULL REFERENCES ar_entries(id),
    amount       INTEGER NOT NULL CHECK (amount > 0),
    allocated_at TEXT NOT NULL,
    allocated_by INTEGER NOT NULL REFERENCES users(id)
);

CREATE INDEX idx_ar_allocations_entry ON ar_allocations(entry_id);

CREATE TRIGGER ar_allocations_no_update BEFORE UPDATE ON ar_allocations
BEGIN
    SELECT RAISE(ABORT, 'ar_allocations is append-only');
END;

CREATE TRIGGER ar_allocations_no_delete BEFORE DELETE ON ar_allocations
BEGIN
    SELECT RAISE(ABORT, 'ar_allocations is append-only');
END;

------------------------------------------------------------------------------
-- Posting key for non-stock (sundry / service) lines: account 4200.
------------------------------------------------------------------------------

INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
SELECT 'SALE.SERVICE', NULL, a.id, '2000-01-01T00:00:00Z', 1
FROM gl_accounts a
WHERE a.code = '4200';

------------------------------------------------------------------------------
-- Permissions added by this slice (users-and-roles §2): discounts above the
-- maximum are an approvable action; a manager sees every parked draft.
-- Owner = 2, Manager = 3.
------------------------------------------------------------------------------

INSERT INTO role_permissions (role_id, permission) VALUES
    (2, 'sales.invoice.discount_above_max'), (3, 'sales.invoice.discount_above_max'),
    (2, 'sales.draft.view_all'), (3, 'sales.draft.view_all');
