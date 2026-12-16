-- 0028_legacy_import: F22 data import support (slice 18).
--
-- Adds:
--   * `ar_entries` widened with OPENING (an opening customer invoice still owed: a debit
--     item with a due date, F22 §4) and OPENING_CREDIT (an opening credit such as an
--     unallocated sales return: no due date). `doc_id` is the legacy outstanding-item
--     record number, so each imported item is unique and traceable;
--   * `cheques` widened with source OPENING (a post-dated cheque in hand taken over from
--     the legacy system, F22 §4 and F11-FR-001);
--   * an index on `import_issues(run_id)` for the issue list of a run.
--
-- Import runs and issues use the tables of 0003 unchanged. Earlier migrations are not
-- edited. Rebuilt tables are copied with their ids, so every foreign key that points at
-- them still resolves (the same approach as 0023 and 0024).

PRAGMA defer_foreign_keys = ON;

------------------------------------------------------------------------------
-- ar_entries: rebuild with the two opening doc types.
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
                       'SALE', 'SALE_VOID', 'SALE_RETURN', 'RECEIPT', 'RECEIPT_VOID',
                       'CHEQUE_RETURN', 'CHEQUE_REDEPOSIT', 'OPENING', 'OPENING_CREDIT')),
    doc_id         INTEGER NOT NULL,
    doc_no         TEXT NOT NULL,
    amount         INTEGER NOT NULL CHECK (amount <> 0),
    created_at     TEXT NOT NULL,
    created_by     INTEGER NOT NULL REFERENCES users(id)
);

INSERT INTO ar_entries_new
    (id, customer_id, business_date, due_date, doc_type, doc_id, doc_no, amount,
     created_at, created_by)
SELECT id, customer_id, business_date, due_date, doc_type, doc_id, doc_no, amount,
       created_at, created_by
FROM ar_entries;

-- ar_allocations references ar_entries and its triggers name it: keep its rows aside and
-- rebuild it after the rename (the same approach as 0024).
CREATE TABLE ar_allocations_keep AS SELECT * FROM ar_allocations;
DROP TABLE ar_allocations;

DROP TABLE ar_entries;
ALTER TABLE ar_entries_new RENAME TO ar_entries;

CREATE UNIQUE INDEX ux_ar_entries_doc ON ar_entries(doc_type, doc_id);
CREATE INDEX idx_ar_entries_customer ON ar_entries(customer_id, id);

CREATE TRIGGER ar_entries_sign_by_type BEFORE INSERT ON ar_entries
WHEN (NEW.doc_type IN ('SALE', 'RECEIPT_VOID', 'CHEQUE_RETURN', 'OPENING') AND NEW.amount <= 0)
  OR (NEW.doc_type IN ('SALE_VOID', 'SALE_RETURN', 'RECEIPT', 'CHEQUE_REDEPOSIT', 'OPENING_CREDIT')
      AND NEW.amount >= 0)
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
-- ar_allocations: the 0024 definition, with its rows restored.
------------------------------------------------------------------------------

CREATE TABLE ar_allocations (
    id               INTEGER PRIMARY KEY,
    debit_entry_id   INTEGER NOT NULL REFERENCES ar_entries(id),
    credit_entry_id  INTEGER NOT NULL REFERENCES ar_entries(id),
    amount           INTEGER NOT NULL CHECK (amount <> 0),
    discount_amount  INTEGER NOT NULL DEFAULT 0,
    source_type      TEXT NOT NULL CHECK (source_type IN (
                         'RECEIPT', 'RECEIPT_VOID', 'APPLY_CREDIT', 'SALE_VOID', 'EXCHANGE',
                         'CHEQUE_REDEPOSIT')),
    source_id        INTEGER NOT NULL,
    business_date    TEXT NOT NULL
                     CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    allocated_at     TEXT NOT NULL,
    allocated_by     INTEGER NOT NULL REFERENCES users(id),
    CHECK (debit_entry_id <> credit_entry_id),
    CHECK (CASE WHEN amount > 0 THEN discount_amount BETWEEN 0 AND amount
                ELSE discount_amount BETWEEN amount AND 0 END)
);

INSERT INTO ar_allocations
    (id, debit_entry_id, credit_entry_id, amount, discount_amount, source_type, source_id,
     business_date, allocated_at, allocated_by)
SELECT id, debit_entry_id, credit_entry_id, amount, discount_amount, source_type, source_id,
       business_date, allocated_at, allocated_by
FROM ar_allocations_keep;

DROP TABLE ar_allocations_keep;

CREATE INDEX idx_ar_allocations_debit ON ar_allocations(debit_entry_id);
CREATE INDEX idx_ar_allocations_credit ON ar_allocations(credit_entry_id);
CREATE INDEX idx_ar_allocations_source ON ar_allocations(source_type, source_id);

CREATE TRIGGER ar_allocations_sides BEFORE INSERT ON ar_allocations
WHEN (SELECT amount FROM ar_entries WHERE id = NEW.debit_entry_id) <= 0
  OR (SELECT amount FROM ar_entries WHERE id = NEW.credit_entry_id) >= 0
  OR (SELECT customer_id FROM ar_entries WHERE id = NEW.debit_entry_id)
     IS NOT (SELECT customer_id FROM ar_entries WHERE id = NEW.credit_entry_id)
BEGIN
    SELECT RAISE(ABORT, 'ar_allocations: a debit must link a debit item and a credit item of one customer');
END;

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
-- cheques: rebuild with the OPENING source (0026 definition plus one source type).
------------------------------------------------------------------------------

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
                              'SALE', 'RECEIPT', 'SUPPLIER_PAYMENT', 'COMMISSION_PAYMENT',
                              'OPENING')),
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
-- Import issues are read per run.
------------------------------------------------------------------------------

CREATE INDEX idx_import_issues_run ON import_issues(run_id);
