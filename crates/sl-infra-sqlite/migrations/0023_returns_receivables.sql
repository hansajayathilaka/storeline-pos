-- 0023_returns_receivables: F07 sales returns and the F10 receivables core (slice 13).
--
-- Adds:
--   * `ar_entries` widened: the doc types SALE_RETURN (credit to account, F07-AC-003),
--     RECEIPT (a receipt is one credit item for its whole tender, F10-FR-021) and
--     RECEIPT_VOID (the undo of a receipt). `due_date` (F10-BR-002) is stored on
--     debit items so ageing does not depend on later changes to the customer;
--   * `ar_allocations` rebuilt as a link between one debit item and one credit item
--     (F10 §6). Open amount = amount − Σ debit-side allocations + Σ credit-side
--     allocations (a credit item's amount is negative). A reversal is an allocation
--     row with the opposite sign: the table stays append-only;
--   * `cheques` widened: source RECEIPT (F11-FR-001, cheques taken on a receipt);
--   * `sales_returns` / `sales_return_lines` (F07 §6), `receipts` / `receipt_tenders`
--     (F10 §6);
--   * posting keys RECEIPT.CARD and SALE_RETURN.AR; permissions
--     receivables.receipt.reverse and receivables.receipt.discount.
--
-- Earlier migrations are not edited. The rebuilt tables are copied with their ids,
-- so every foreign key that points at them still resolves.

------------------------------------------------------------------------------
-- ar_allocations: the old table has no writer (F06 only read it), so it must be
-- empty. The guard below aborts the migration if any row exists.
------------------------------------------------------------------------------

CREATE TABLE ar_allocation_guard (x INTEGER NOT NULL CHECK (x = 0));
INSERT INTO ar_allocation_guard (x) SELECT COUNT(*) FROM ar_allocations;
DROP TABLE ar_allocation_guard;

DROP TABLE ar_allocations;

------------------------------------------------------------------------------
-- ar_entries: rebuild with the wider doc types and due_date.
------------------------------------------------------------------------------

CREATE TABLE ar_entries_new (
    id             INTEGER PRIMARY KEY,
    customer_id    INTEGER NOT NULL REFERENCES customers(id),
    business_date  TEXT NOT NULL
                   CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    due_date       TEXT
                   CHECK (due_date IS NULL
                          OR due_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    doc_type       TEXT NOT NULL CHECK (doc_type IN (
                       'SALE', 'SALE_VOID', 'SALE_RETURN', 'RECEIPT', 'RECEIPT_VOID')),
    doc_id         INTEGER NOT NULL,
    doc_no         TEXT NOT NULL,
    amount         INTEGER NOT NULL CHECK (amount <> 0),
    created_at     TEXT NOT NULL,
    created_by     INTEGER NOT NULL REFERENCES users(id)
);

-- Existing debit items (credit sales) get their due date from the customer's credit
-- days, or 30 (the default of credit.default_days) when the customer has none.
INSERT INTO ar_entries_new
    (id, customer_id, business_date, due_date, doc_type, doc_id, doc_no, amount,
     created_at, created_by)
SELECT e.id, e.customer_id, e.business_date,
       CASE WHEN e.amount > 0
            THEN date(e.business_date, '+' || COALESCE(c.credit_days, 30) || ' days')
       END,
       e.doc_type, e.doc_id, e.doc_no, e.amount, e.created_at, e.created_by
FROM ar_entries e
JOIN customers c ON c.id = e.customer_id;

DROP TABLE ar_entries;
ALTER TABLE ar_entries_new RENAME TO ar_entries;

-- One debit and at most one undo per document (a double post cannot book twice).
CREATE UNIQUE INDEX ux_ar_entries_doc ON ar_entries(doc_type, doc_id);
CREATE INDEX idx_ar_entries_customer ON ar_entries(customer_id, id);

CREATE TRIGGER ar_entries_sign_by_type BEFORE INSERT ON ar_entries
WHEN (NEW.doc_type IN ('SALE', 'RECEIPT_VOID') AND NEW.amount <= 0)
  OR (NEW.doc_type IN ('SALE_VOID', 'SALE_RETURN', 'RECEIPT') AND NEW.amount >= 0)
BEGIN
    SELECT RAISE(ABORT, 'ar_entries: the amount sign does not match the document type');
END;

CREATE TRIGGER ar_entries_due_on_debit BEFORE INSERT ON ar_entries
WHEN (NEW.amount > 0 AND NEW.due_date IS NULL)
  OR (NEW.amount < 0 AND NEW.due_date IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'ar_entries: only a debit item has a due date');
END;

CREATE TRIGGER ar_entries_no_update BEFORE UPDATE ON ar_entries
BEGIN
    SELECT RAISE(ABORT, 'ar_entries is append-only');
END;

CREATE TRIGGER ar_entries_no_delete BEFORE DELETE ON ar_entries
BEGIN
    SELECT RAISE(ABORT, 'ar_entries is append-only');
END;

------------------------------------------------------------------------------
-- ar_allocations: links one debit item to one credit item of the same customer.
------------------------------------------------------------------------------

CREATE TABLE ar_allocations (
    id               INTEGER PRIMARY KEY,
    debit_entry_id   INTEGER NOT NULL REFERENCES ar_entries(id),
    credit_entry_id  INTEGER NOT NULL REFERENCES ar_entries(id),
    -- Cents applied to both items (cash part + discount part). Negative = a reversal.
    amount           INTEGER NOT NULL CHECK (amount <> 0),
    -- The settlement-discount part of `amount` (F10-FR-023); same sign as `amount`.
    discount_amount  INTEGER NOT NULL DEFAULT 0,
    source_type      TEXT NOT NULL CHECK (source_type IN (
                         'RECEIPT', 'RECEIPT_VOID', 'APPLY_CREDIT', 'SALE_VOID', 'EXCHANGE')),
    source_id        INTEGER NOT NULL,
    business_date    TEXT NOT NULL
                     CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    allocated_at     TEXT NOT NULL,
    allocated_by     INTEGER NOT NULL REFERENCES users(id),
    CHECK (debit_entry_id <> credit_entry_id),
    CHECK (CASE WHEN amount > 0 THEN discount_amount BETWEEN 0 AND amount
                ELSE discount_amount BETWEEN amount AND 0 END)
);

CREATE INDEX idx_ar_allocations_debit ON ar_allocations(debit_entry_id);
CREATE INDEX idx_ar_allocations_credit ON ar_allocations(credit_entry_id);
CREATE INDEX idx_ar_allocations_source ON ar_allocations(source_type, source_id);

-- The debit must be a debit item and the credit a credit item, both of one customer.
CREATE TRIGGER ar_allocations_sides BEFORE INSERT ON ar_allocations
WHEN (SELECT amount FROM ar_entries WHERE id = NEW.debit_entry_id) <= 0
  OR (SELECT amount FROM ar_entries WHERE id = NEW.credit_entry_id) >= 0
  OR (SELECT customer_id FROM ar_entries WHERE id = NEW.debit_entry_id)
     IS NOT (SELECT customer_id FROM ar_entries WHERE id = NEW.credit_entry_id)
BEGIN
    SELECT RAISE(ABORT, 'ar_allocations: a debit must link a debit item and a credit item of one customer');
END;

-- Net allocations on each side stay between zero and the item's size (F10-BR-003).
CREATE TRIGGER ar_allocations_within_open AFTER INSERT ON ar_allocations
WHEN (SELECT COALESCE(SUM(amount), 0) FROM ar_allocations
       WHERE debit_entry_id = NEW.debit_entry_id)
     NOT BETWEEN 0 AND (SELECT ABS(amount) FROM ar_entries WHERE id = NEW.debit_entry_id)
  OR (SELECT COALESCE(SUM(amount), 0) FROM ar_allocations
       WHERE credit_entry_id = NEW.credit_entry_id)
     NOT BETWEEN 0 AND (SELECT ABS(amount) FROM ar_entries WHERE id = NEW.credit_entry_id)
BEGIN
    SELECT RAISE(ABORT, 'ar_allocations: an allocation cannot exceed the open amount of either item');
END;

CREATE TRIGGER ar_allocations_no_update BEFORE UPDATE ON ar_allocations
BEGIN
    SELECT RAISE(ABORT, 'ar_allocations is append-only');
END;

CREATE TRIGGER ar_allocations_no_delete BEFORE DELETE ON ar_allocations
BEGIN
    SELECT RAISE(ABORT, 'ar_allocations is append-only');
END;

------------------------------------------------------------------------------
-- cheques: rebuild to accept source RECEIPT. The identity triggers and the
-- delete guard are dropped for the copy and recreated on the new table.
-- sales_tenders references cheques(id); the foreign keys are checked at commit,
-- when the renamed table holds the same ids again.
------------------------------------------------------------------------------

PRAGMA defer_foreign_keys = ON;

DROP TRIGGER cheques_identity_frozen;
DROP TRIGGER cheques_no_delete;

CREATE TABLE cheques_new (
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
    source_type     TEXT NOT NULL CHECK (source_type IN ('SALE', 'RECEIPT')),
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

INSERT INTO cheques_new
    (id, direction, status, customer_id, supplier_id, payee, bank_id, branch, cheque_no,
     cheque_date, amount, source_type, source_id, return_reason, charges, notes,
     created_at, created_by, updated_at, updated_by, row_version)
SELECT id, direction, status, customer_id, supplier_id, payee, bank_id, branch, cheque_no,
       cheque_date, amount, source_type, source_id, return_reason, charges, notes,
       created_at, created_by, updated_at, updated_by, row_version
FROM cheques;

DROP TABLE cheques;
ALTER TABLE cheques_new RENAME TO cheques;

CREATE INDEX idx_cheques_customer ON cheques(customer_id);
CREATE INDEX idx_cheques_bank_no ON cheques(bank_id, cheque_no);
CREATE INDEX idx_cheques_source ON cheques(source_type, source_id);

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
-- Sales returns (F07 §6). A return is a DRAFT until posting; a posted return is
-- read-only except its print count and the one-time exchange link.
------------------------------------------------------------------------------

CREATE TABLE sales_returns (
    id                  INTEGER PRIMARY KEY,
    number              TEXT UNIQUE CHECK (number IS NULL OR length(trim(number)) > 0),
    status              TEXT NOT NULL CHECK (status IN ('DRAFT', 'POSTED')),
    business_date       TEXT NOT NULL
                        CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    original_invoice_id INTEGER REFERENCES sales_invoices(id),
    customer_id         INTEGER REFERENCES customers(id),
    customer_name       TEXT,
    reason_code         TEXT CHECK (reason_code IS NULL OR reason_code IN (
                            'WRONG_PART', 'DEFECTIVE', 'NOT_NEEDED', 'WARRANTY', 'OTHER')),
    reason_note         TEXT CHECK (reason_note IS NULL OR length(trim(reason_note)) BETWEEN 1 AND 200),
    refund_method       TEXT NOT NULL CHECK (refund_method IN ('CASH', 'ACCOUNT', 'EXCHANGE')),
    refund_amount       INTEGER NOT NULL DEFAULT 0 CHECK (refund_amount >= 0),
    net_total           INTEGER NOT NULL DEFAULT 0 CHECK (net_total >= 0),
    cost_total          INTEGER NOT NULL DEFAULT 0 CHECK (cost_total >= 0),
    exchange_invoice_id INTEGER REFERENCES sales_invoices(id),
    approval_id         INTEGER REFERENCES approvals(id),
    journal_entry_id    INTEGER REFERENCES journal_entries(id),
    client_request_id   TEXT NOT NULL UNIQUE,
    printed_count       INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    posted_at           TEXT,
    posted_by           INTEGER REFERENCES users(id),
    created_at          TEXT NOT NULL,
    created_by          INTEGER NOT NULL REFERENCES users(id),
    updated_at          TEXT,
    updated_by          INTEGER REFERENCES users(id),
    row_version         INTEGER NOT NULL DEFAULT 1,
    CHECK (status = 'DRAFT' OR (number IS NOT NULL AND posted_at IS NOT NULL
                                AND journal_entry_id IS NOT NULL
                                AND reason_code IS NOT NULL)),
    CHECK (refund_method <> 'EXCHANGE' OR exchange_invoice_id IS NULL OR status = 'POSTED')
);

CREATE INDEX idx_sales_returns_invoice ON sales_returns(original_invoice_id);
CREATE INDEX idx_sales_returns_customer ON sales_returns(customer_id);

CREATE TABLE sales_return_lines (
    id                    INTEGER PRIMARY KEY,
    return_id             INTEGER NOT NULL REFERENCES sales_returns(id),
    line_no               INTEGER NOT NULL CHECK (line_no > 0),
    original_line_id      INTEGER REFERENCES sales_invoice_lines(id),
    item_id               INTEGER NOT NULL REFERENCES items(id),
    description           TEXT NOT NULL CHECK (length(trim(description)) > 0),
    is_stock              INTEGER NOT NULL CHECK (is_stock IN (0, 1)),
    -- Zero while a draft is prefilled from an invoice (F07-FR-001); posting drops zero lines.
    qty                   INTEGER NOT NULL CHECK (qty >= 0),
    unit_price            INTEGER NOT NULL CHECK (unit_price >= 0),
    net_unit_price        INTEGER NOT NULL CHECK (net_unit_price >= 0),
    -- Value returned to the customer: the original net price incl. the invoice-discount
    -- share (F07-BR-003), exact over partial returns.
    amount                INTEGER NOT NULL CHECK (amount >= 0),
    condition             TEXT NOT NULL CHECK (condition IN ('RESTOCK', 'DAMAGED')),
    unit_cost             INTEGER NOT NULL CHECK (unit_cost >= 0),
    cost_amount           INTEGER NOT NULL CHECK (cost_amount >= 0),
    stock_movement_id     INTEGER REFERENCES stock_movements(id),
    write_off_movement_id INTEGER REFERENCES stock_movements(id),
    UNIQUE (return_id, line_no)
);

CREATE INDEX idx_sales_return_lines_original ON sales_return_lines(original_line_id);

CREATE TRIGGER sales_returns_posted_immutable BEFORE UPDATE ON sales_returns
WHEN OLD.status <> 'DRAFT' AND (
       NEW.status <> OLD.status
    OR NEW.id IS NOT OLD.id
    OR NEW.number IS NOT OLD.number
    OR NEW.business_date IS NOT OLD.business_date
    OR NEW.original_invoice_id IS NOT OLD.original_invoice_id
    OR NEW.customer_id IS NOT OLD.customer_id
    OR NEW.customer_name IS NOT OLD.customer_name
    OR NEW.reason_code IS NOT OLD.reason_code
    OR NEW.reason_note IS NOT OLD.reason_note
    OR NEW.refund_method IS NOT OLD.refund_method
    OR NEW.refund_amount IS NOT OLD.refund_amount
    OR NEW.net_total IS NOT OLD.net_total
    OR NEW.cost_total IS NOT OLD.cost_total
    OR NEW.approval_id IS NOT OLD.approval_id
    OR NEW.journal_entry_id IS NOT OLD.journal_entry_id
    OR NEW.client_request_id IS NOT OLD.client_request_id
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.posted_by IS NOT OLD.posted_by
    OR NEW.created_at IS NOT OLD.created_at
    OR NEW.created_by IS NOT OLD.created_by
    OR (OLD.exchange_invoice_id IS NOT NULL AND NEW.exchange_invoice_id IS NOT OLD.exchange_invoice_id)
    OR NEW.printed_count < OLD.printed_count
)
BEGIN
    SELECT RAISE(ABORT, 'sales_returns: a posted return is immutable');
END;

CREATE TRIGGER sales_returns_no_delete_posted BEFORE DELETE ON sales_returns
WHEN OLD.status <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_returns: a posted return is never deleted');
END;

-- Lines belong to a DRAFT return only.
CREATE TRIGGER sales_return_lines_insert_guard BEFORE INSERT ON sales_return_lines
WHEN (SELECT status FROM sales_returns WHERE id = NEW.return_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_return_lines: lines may only be added to a DRAFT return');
END;

CREATE TRIGGER sales_return_lines_update_guard BEFORE UPDATE ON sales_return_lines
WHEN (SELECT status FROM sales_returns WHERE id = OLD.return_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_return_lines: lines of a posted return are immutable');
END;

CREATE TRIGGER sales_return_lines_delete_guard BEFORE DELETE ON sales_return_lines
WHEN (SELECT status FROM sales_returns WHERE id = OLD.return_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_return_lines: lines of a posted return are immutable');
END;

------------------------------------------------------------------------------
-- Receipts (F10 §6). A receipt is posted in one step; its number is RC-. The
-- journal link is set once, in the same transaction, after the journal is posted.
-- Reversal changes the status once and sets the reversal fields.
------------------------------------------------------------------------------

CREATE TABLE receipts (
    id                        INTEGER PRIMARY KEY,
    number                    TEXT NOT NULL UNIQUE CHECK (length(trim(number)) > 0),
    status                    TEXT NOT NULL CHECK (status IN ('POSTED', 'REVERSED')),
    business_date             TEXT NOT NULL
                              CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    customer_id               INTEGER NOT NULL REFERENCES customers(id),
    customer_name             TEXT NOT NULL,
    -- Money received: cash + cheques + card (F10-FR-020).
    tender_total              INTEGER NOT NULL CHECK (tender_total > 0),
    -- Cash applied to invoices, and the remainder kept as an advance (F10-FR-022).
    allocated_total           INTEGER NOT NULL CHECK (allocated_total >= 0),
    advance_amount            INTEGER NOT NULL CHECK (advance_amount >= 0),
    settlement_discount       INTEGER NOT NULL DEFAULT 0 CHECK (settlement_discount >= 0),
    notes                     TEXT,
    journal_entry_id          INTEGER REFERENCES journal_entries(id),
    reversal_journal_entry_id INTEGER REFERENCES journal_entries(id),
    reversal_reason           TEXT,
    reversed_at               TEXT,
    reversed_by               INTEGER REFERENCES users(id),
    client_request_id         TEXT NOT NULL UNIQUE,
    printed_count             INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    posted_at                 TEXT NOT NULL,
    posted_by                 INTEGER NOT NULL REFERENCES users(id),
    created_at                TEXT NOT NULL,
    created_by                INTEGER NOT NULL REFERENCES users(id),
    CHECK (allocated_total + advance_amount = tender_total),
    CHECK (status = 'POSTED' OR (reversed_at IS NOT NULL AND reversal_reason IS NOT NULL))
);

CREATE INDEX idx_receipts_customer ON receipts(customer_id, id);

CREATE TABLE receipt_tenders (
    id          INTEGER PRIMARY KEY,
    receipt_id  INTEGER NOT NULL REFERENCES receipts(id),
    kind        TEXT NOT NULL CHECK (kind IN ('CASH', 'CHEQUE', 'CARD')),
    amount      INTEGER NOT NULL CHECK (amount > 0),
    cheque_id   INTEGER REFERENCES cheques(id),
    reference   TEXT CHECK (reference IS NULL OR length(trim(reference)) BETWEEN 1 AND 60),
    CHECK ((kind = 'CHEQUE') = (cheque_id IS NOT NULL))
);

CREATE INDEX idx_receipt_tenders_receipt ON receipt_tenders(receipt_id);

-- A receipt changes only by its one status move (POSTED -> REVERSED, with the
-- reversal fields), the set-once journal links and the print count.
CREATE TRIGGER receipts_immutable BEFORE UPDATE ON receipts
WHEN NEW.status NOT IN ('POSTED', 'REVERSED')
  OR (OLD.status = 'REVERSED' AND NEW.status <> 'REVERSED')
  OR (NEW.status = 'POSTED' AND (NEW.reversal_reason IS NOT NULL
                                 OR NEW.reversed_at IS NOT NULL
                                 OR NEW.reversed_by IS NOT NULL
                                 OR NEW.reversal_journal_entry_id IS NOT NULL))
  OR (NEW.status = 'REVERSED' AND OLD.status <> 'POSTED')
  OR NEW.printed_count < OLD.printed_count
  OR NEW.id IS NOT OLD.id
  OR NEW.number IS NOT OLD.number
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.customer_id IS NOT OLD.customer_id
  OR NEW.customer_name IS NOT OLD.customer_name
  OR NEW.tender_total IS NOT OLD.tender_total
  OR NEW.allocated_total IS NOT OLD.allocated_total
  OR NEW.advance_amount IS NOT OLD.advance_amount
  OR NEW.settlement_discount IS NOT OLD.settlement_discount
  OR NEW.notes IS NOT OLD.notes
  OR NEW.client_request_id IS NOT OLD.client_request_id
  OR NEW.posted_at IS NOT OLD.posted_at
  OR NEW.posted_by IS NOT OLD.posted_by
  OR NEW.created_at IS NOT OLD.created_at
  OR NEW.created_by IS NOT OLD.created_by
  OR (OLD.journal_entry_id IS NOT NULL AND NEW.journal_entry_id IS NOT OLD.journal_entry_id)
  OR (OLD.reversal_journal_entry_id IS NOT NULL
      AND NEW.reversal_journal_entry_id IS NOT OLD.reversal_journal_entry_id)
BEGIN
    SELECT RAISE(ABORT, 'receipts: a posted receipt is immutable');
END;

CREATE TRIGGER receipts_no_delete BEFORE DELETE ON receipts
BEGIN
    SELECT RAISE(ABORT, 'receipts: a receipt is never deleted');
END;

CREATE TRIGGER receipt_tenders_no_update BEFORE UPDATE ON receipt_tenders
BEGIN
    SELECT RAISE(ABORT, 'receipt_tenders is append-only');
END;

CREATE TRIGGER receipt_tenders_no_delete BEFORE DELETE ON receipt_tenders
BEGIN
    SELECT RAISE(ABORT, 'receipt_tenders is append-only');
END;

------------------------------------------------------------------------------
-- Posting keys: card receipts go to the card/transfer clearing account (1040);
-- credit items of the receivables control (credit to account, F07-FR-005) go to AR.
------------------------------------------------------------------------------

INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
SELECT m.k, NULL, a.id, '2000-01-01T00:00:00Z', 1
FROM (
    SELECT 'RECEIPT.CARD' AS k, '1040' AS code
    UNION ALL SELECT 'SALE_RETURN.AR', '1200'
) AS m
JOIN gl_accounts a ON a.code = m.code;

------------------------------------------------------------------------------
-- Permissions added by this slice (users-and-roles §2). Owner = 2, Manager = 3.
------------------------------------------------------------------------------

INSERT INTO role_permissions (role_id, permission) VALUES
    (2, 'receivables.receipt.reverse'), (3, 'receivables.receipt.reverse'),
    (2, 'receivables.receipt.discount'), (3, 'receivables.receipt.discount');
