-- 0024_cheques_payables: F11 cheque lifecycle and F12 supplier payables core (slice 14).
--
-- Adds:
--   * `bank_deposits` / `bank_deposit_cheques` (F11-FR-004): DEP- deposit slips, draft
--     until posted; a posted deposit is immutable;
--   * `cheques` rebuilt: the issued-cheque source SUPPLIER_PAYMENT, the bank account a
--     cheque went through (`bank_account_id`, `deposit_id`), bank reconciliation fields
--     (`cleared_date`, `bank_reconciliation_id`, F11-FR-005/008) and the return reason
--     check (F11-FR-006);
--   * `cheque_events` (F11 §7): an append-only history of every status change;
--   * `ap_entries` rebuilt: the supplier bill, debit and credit note and payment doc
--     types (F12 §3), and `due_date` on owed items (F12-BR-002);
--   * `ap_allocations` rebuilt as a link between one owed item (amount > 0) and one
--     settling item (amount < 0) of the same supplier, the same model as the receivables
--     ledger (F10 §6, F12-FR-011). Open amount = amount − Σ owed-side + Σ settle-side;
--   * `ar_entries` / `ar_allocations` widened for a returned cheque (CHEQUE_RETURN,
--     F11-FR-006, F11-BR-002) and its redeposit (CHEQUE_REDEPOSIT, F11-FR-007);
--   * `supplier_payments` (F12-FR-020), `supplier_bills` / `supplier_bill_lines` (F12
--     §6), `supplier_notes` / `supplier_note_lines` (F12-FR-030/031);
--   * posting keys SUPPLIER.PAYABLE and CHEQUE.RETURN_AR, and the number series SCN,
--     SDN and SB.
--
-- The payables ledger is append-only (rule 3). Earlier migrations are not edited. Rebuilt
-- tables keep their ids, so every foreign key that points at them still resolves.

PRAGMA defer_foreign_keys = ON;

------------------------------------------------------------------------------
-- Guard: ap_allocations has no writer before this slice (grn_has_allocations only
-- reads it), so it must be empty; the copy below would silently change its meaning.
------------------------------------------------------------------------------

CREATE TABLE ap_allocation_guard (x INTEGER NOT NULL CHECK (x = 0));
INSERT INTO ap_allocation_guard (x) SELECT COUNT(*) FROM ap_allocations;
DROP TABLE ap_allocation_guard;

------------------------------------------------------------------------------
-- ap_entries: rebuild with the wider doc types and due_date.
------------------------------------------------------------------------------

CREATE TABLE ap_entries_new (
    id                  INTEGER PRIMARY KEY,
    supplier_id         INTEGER NOT NULL REFERENCES suppliers(id),
    business_date       TEXT NOT NULL
                        CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    due_date            TEXT
                        CHECK (due_date IS NULL
                               OR due_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    doc_type            TEXT NOT NULL CHECK (doc_type IN (
                            'GRN', 'GRN_EXTRA_COST', 'GRN_REVERSAL', 'PURCHASE_RETURN',
                            'SUPPLIER_BILL', 'SUPPLIER_DEBIT_NOTE', 'SUPPLIER_CREDIT_NOTE',
                            'SUPPLIER_PAYMENT', 'SUPPLIER_PAYMENT_VOID')),
    doc_id              INTEGER NOT NULL,
    doc_no              TEXT NOT NULL,
    supplier_invoice_no TEXT,
    -- + owed to the supplier (credit), − owed by the supplier (debit).
    amount              INTEGER NOT NULL CHECK (amount <> 0),
    created_at          TEXT NOT NULL,
    created_by          INTEGER NOT NULL REFERENCES users(id)
);

-- Existing owed items get their due date from the supplier's terms, or 30 (the default of
-- payables.default_terms_days) when the supplier has none.
INSERT INTO ap_entries_new
    (id, supplier_id, business_date, due_date, doc_type, doc_id, doc_no,
     supplier_invoice_no, amount, created_at, created_by)
SELECT e.id, e.supplier_id, e.business_date,
       CASE WHEN e.amount > 0
            THEN date(e.business_date, '+' || COALESCE(s.terms_days, 30) || ' days')
       END,
       e.doc_type, e.doc_id, e.doc_no, e.supplier_invoice_no, e.amount, e.created_at, e.created_by
FROM ap_entries e
LEFT JOIN suppliers s ON s.id = e.supplier_id;

DROP TABLE ap_allocations;
DROP TABLE ap_entries;
ALTER TABLE ap_entries_new RENAME TO ap_entries;

CREATE INDEX idx_ap_entries_supplier ON ap_entries(supplier_id, id);
CREATE INDEX idx_ap_entries_doc ON ap_entries(doc_type, doc_id);
CREATE UNIQUE INDEX ux_ap_entries_doc_supplier
    ON ap_entries(doc_type, doc_id, supplier_id)
    WHERE doc_type IN ('GRN', 'PURCHASE_RETURN');

-- Owed (positive) types carry a due date; settling (negative) types do not.
CREATE TRIGGER ap_entries_sign_by_type BEFORE INSERT ON ap_entries
WHEN (NEW.doc_type IN ('GRN', 'GRN_EXTRA_COST', 'SUPPLIER_BILL', 'SUPPLIER_DEBIT_NOTE',
                       'SUPPLIER_PAYMENT_VOID') AND NEW.amount <= 0)
  OR (NEW.doc_type IN ('GRN_REVERSAL', 'PURCHASE_RETURN', 'SUPPLIER_CREDIT_NOTE',
                       'SUPPLIER_PAYMENT') AND NEW.amount >= 0)
BEGIN
    SELECT RAISE(ABORT, 'ap_entries: the amount sign does not match the document type');
END;

CREATE TRIGGER ap_entries_due_on_owed BEFORE INSERT ON ap_entries
WHEN (NEW.amount > 0 AND NEW.due_date IS NULL)
  OR (NEW.amount < 0 AND NEW.due_date IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'ap_entries: only an owed item has a due date');
END;

CREATE TRIGGER ap_entries_no_update BEFORE UPDATE ON ap_entries
BEGIN
    SELECT RAISE(ABORT, 'ap_entries is append-only');
END;

CREATE TRIGGER ap_entries_no_delete BEFORE DELETE ON ap_entries
BEGIN
    SELECT RAISE(ABORT, 'ap_entries is append-only');
END;

------------------------------------------------------------------------------
-- ap_allocations: links one owed item to one settling item of the same supplier.
------------------------------------------------------------------------------

CREATE TABLE ap_allocations (
    id               INTEGER PRIMARY KEY,
    owed_entry_id    INTEGER NOT NULL REFERENCES ap_entries(id),
    settle_entry_id  INTEGER NOT NULL REFERENCES ap_entries(id),
    -- Cents applied to both items. Negative = a reversal (append-only).
    amount           INTEGER NOT NULL CHECK (amount <> 0),
    source_type      TEXT NOT NULL CHECK (source_type IN (
                         'SUPPLIER_PAYMENT', 'SUPPLIER_PAYMENT_VOID', 'SUPPLIER_NOTE')),
    source_id        INTEGER NOT NULL,
    business_date    TEXT NOT NULL
                     CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    allocated_at     TEXT NOT NULL,
    allocated_by     INTEGER NOT NULL REFERENCES users(id),
    CHECK (owed_entry_id <> settle_entry_id)
);

CREATE INDEX idx_ap_allocations_owed ON ap_allocations(owed_entry_id);
CREATE INDEX idx_ap_allocations_settle ON ap_allocations(settle_entry_id);
CREATE INDEX idx_ap_allocations_source ON ap_allocations(source_type, source_id);

CREATE TRIGGER ap_allocations_sides BEFORE INSERT ON ap_allocations
WHEN (SELECT amount FROM ap_entries WHERE id = NEW.owed_entry_id) <= 0
  OR (SELECT amount FROM ap_entries WHERE id = NEW.settle_entry_id) >= 0
  OR (SELECT supplier_id FROM ap_entries WHERE id = NEW.owed_entry_id)
     IS NOT (SELECT supplier_id FROM ap_entries WHERE id = NEW.settle_entry_id)
BEGIN
    SELECT RAISE(ABORT, 'ap_allocations: a link must join an owed item and a settling item of one supplier');
END;

-- Net allocations on each side stay between zero and the item's size (F12-BR-003).
CREATE TRIGGER ap_allocations_within_open AFTER INSERT ON ap_allocations
WHEN (SELECT COALESCE(SUM(amount), 0) FROM ap_allocations
       WHERE owed_entry_id = NEW.owed_entry_id)
     NOT BETWEEN 0 AND (SELECT ABS(amount) FROM ap_entries WHERE id = NEW.owed_entry_id)
  OR (SELECT COALESCE(SUM(amount), 0) FROM ap_allocations
       WHERE settle_entry_id = NEW.settle_entry_id)
     NOT BETWEEN 0 AND (SELECT ABS(amount) FROM ap_entries WHERE id = NEW.settle_entry_id)
BEGIN
    SELECT RAISE(ABORT, 'ap_allocations: an allocation cannot exceed the open amount of either item');
END;

CREATE TRIGGER ap_allocations_no_update BEFORE UPDATE ON ap_allocations
BEGIN
    SELECT RAISE(ABORT, 'ap_allocations is append-only');
END;

CREATE TRIGGER ap_allocations_no_delete BEFORE DELETE ON ap_allocations
BEGIN
    SELECT RAISE(ABORT, 'ap_allocations is append-only');
END;

------------------------------------------------------------------------------
-- ar_entries: a returned cheque debits the customer (CHEQUE_RETURN, due on the day);
-- its redeposit credits the customer (CHEQUE_REDEPOSIT). Rebuilt like 0023.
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
                       'CHEQUE_RETURN', 'CHEQUE_REDEPOSIT')),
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

-- ar_allocations references ar_entries: keep its rows aside, rebuild it below.
CREATE TABLE ar_allocations_keep AS SELECT * FROM ar_allocations;
DROP TABLE ar_allocations;
DROP TABLE ar_entries;
ALTER TABLE ar_entries_new RENAME TO ar_entries;

CREATE UNIQUE INDEX ux_ar_entries_doc ON ar_entries(doc_type, doc_id);
CREATE INDEX idx_ar_entries_customer ON ar_entries(customer_id, id);

CREATE TRIGGER ar_entries_sign_by_type BEFORE INSERT ON ar_entries
WHEN (NEW.doc_type IN ('SALE', 'RECEIPT_VOID', 'CHEQUE_RETURN') AND NEW.amount <= 0)
  OR (NEW.doc_type IN ('SALE_VOID', 'SALE_RETURN', 'RECEIPT', 'CHEQUE_REDEPOSIT') AND NEW.amount >= 0)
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
-- Bank deposits (F11-FR-004). A deposit is a DRAFT until posted; then it is final.
------------------------------------------------------------------------------

CREATE TABLE bank_deposits (
    id                INTEGER PRIMARY KEY,
    number            TEXT UNIQUE CHECK (number IS NULL OR length(trim(number)) > 0),
    status            TEXT NOT NULL CHECK (status IN ('DRAFT', 'POSTED')),
    business_date     TEXT NOT NULL
                      CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    bank_account_id   INTEGER NOT NULL REFERENCES bank_accounts(id),
    cash_account_id   INTEGER REFERENCES cash_accounts(id),
    cheque_total      INTEGER NOT NULL DEFAULT 0 CHECK (cheque_total >= 0),
    cash_total        INTEGER NOT NULL DEFAULT 0 CHECK (cash_total >= 0),
    approval_id       INTEGER REFERENCES approvals(id),
    journal_entry_id  INTEGER UNIQUE REFERENCES journal_entries(id),
    notes             TEXT CHECK (notes IS NULL OR length(notes) <= 200),
    client_request_id TEXT NOT NULL UNIQUE CHECK (length(trim(client_request_id)) > 0),
    printed_count     INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    posted_at         TEXT,
    posted_by         INTEGER REFERENCES users(id),
    created_at        TEXT NOT NULL,
    created_by        INTEGER NOT NULL REFERENCES users(id),
    updated_at        TEXT,
    updated_by        INTEGER REFERENCES users(id),
    row_version       INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    CHECK (cheque_total + cash_total > 0),
    CHECK (cash_total = 0 OR cash_account_id IS NOT NULL),
    CHECK (status = 'DRAFT' OR (number IS NOT NULL AND posted_at IS NOT NULL
                                AND posted_by IS NOT NULL AND journal_entry_id IS NOT NULL))
);

CREATE INDEX idx_bank_deposits_account_date ON bank_deposits(bank_account_id, business_date);

CREATE TRIGGER bank_deposits_insert_guard BEFORE INSERT ON bank_deposits
WHEN NEW.status <> 'DRAFT' OR NEW.number IS NOT NULL OR NEW.printed_count <> 0
BEGIN
    SELECT RAISE(ABORT, 'bank_deposits: insert as DRAFT only');
END;

CREATE TRIGGER bank_deposits_draft_update BEFORE UPDATE ON bank_deposits
WHEN OLD.status = 'DRAFT' AND (
       NEW.id IS NOT OLD.id
    OR NEW.status NOT IN ('DRAFT', 'POSTED')
    OR NEW.printed_count < OLD.printed_count
    OR (NEW.status = 'POSTED'
        AND (NEW.number IS NULL OR NEW.posted_at IS NULL OR NEW.posted_by IS NULL
             OR NEW.journal_entry_id IS NULL)))
BEGIN
    SELECT RAISE(ABORT, 'bank_deposits: a DRAFT may only be edited or posted with its number, journal and posting');
END;

CREATE TRIGGER bank_deposits_posted_update BEFORE UPDATE ON bank_deposits
WHEN OLD.status = 'POSTED' AND (
       NEW.printed_count < OLD.printed_count
    OR NEW.id IS NOT OLD.id
    OR NEW.number IS NOT OLD.number
    OR NEW.status IS NOT OLD.status
    OR NEW.business_date IS NOT OLD.business_date
    OR NEW.bank_account_id IS NOT OLD.bank_account_id
    OR NEW.cash_account_id IS NOT OLD.cash_account_id
    OR NEW.cheque_total IS NOT OLD.cheque_total
    OR NEW.cash_total IS NOT OLD.cash_total
    OR NEW.journal_entry_id IS NOT OLD.journal_entry_id
    OR NEW.approval_id IS NOT OLD.approval_id
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.posted_by IS NOT OLD.posted_by
    OR NEW.created_at IS NOT OLD.created_at
    OR NEW.created_by IS NOT OLD.created_by)
BEGIN
    SELECT RAISE(ABORT, 'bank_deposits: a posted deposit is immutable');
END;

CREATE TRIGGER bank_deposits_no_delete BEFORE DELETE ON bank_deposits
WHEN OLD.status <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'bank_deposits: only a DRAFT deposit may be deleted');
END;

------------------------------------------------------------------------------
-- cheques: rebuilt for the issued-cheque source, the bank account and deposit links,
-- the reconciliation fields and the return reason list. Identity fields stay frozen.
------------------------------------------------------------------------------

PRAGMA defer_foreign_keys = ON;

DROP TRIGGER cheques_identity_frozen;
DROP TRIGGER cheques_no_delete;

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
    source_type           TEXT NOT NULL CHECK (source_type IN ('SALE', 'RECEIPT', 'SUPPLIER_PAYMENT')),
    source_id             INTEGER,
    -- The bank account the cheque was issued from, or deposited into (F11-FR-004/008).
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
    -- Received cheques (IN) and issued cheques (OUT) have their own status sets.
    CHECK (direction = 'IN' OR status IN ('ISSUED', 'CLEARED', 'CANCELLED')),
    CHECK (direction = 'OUT' OR status IN (
               'RECEIVED', 'PDC', 'DEPOSITED', 'CLEARED', 'RETURNED', 'CLOSED', 'CANCELLED')),
    CHECK (cleared_date IS NULL OR status = 'CLEARED')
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

-- A cheque is deposited into one bank account; once set it does not move.
CREATE TRIGGER cheques_bank_account_frozen BEFORE UPDATE ON cheques
WHEN OLD.bank_account_id IS NOT NULL AND NEW.bank_account_id IS NOT OLD.bank_account_id
BEGIN
    SELECT RAISE(ABORT, 'cheques: the bank account of a cheque is fixed once set');
END;

------------------------------------------------------------------------------
-- Bank deposit lines: the cheques of a deposit (posted lines are immutable).
------------------------------------------------------------------------------

CREATE TABLE bank_deposit_cheques (
    id          INTEGER PRIMARY KEY,
    deposit_id  INTEGER NOT NULL REFERENCES bank_deposits(id),
    cheque_id   INTEGER NOT NULL REFERENCES cheques(id),
    UNIQUE (deposit_id, cheque_id)
);

CREATE INDEX idx_bank_deposit_cheques_cheque ON bank_deposit_cheques(cheque_id);

CREATE TRIGGER bank_deposit_cheques_insert_guard BEFORE INSERT ON bank_deposit_cheques
WHEN (SELECT status FROM bank_deposits WHERE id = NEW.deposit_id) <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'bank_deposit_cheques: cheques may only be added to a DRAFT deposit');
END;

CREATE TRIGGER bank_deposit_cheques_no_update BEFORE UPDATE ON bank_deposit_cheques
BEGIN
    SELECT RAISE(ABORT, 'bank_deposit_cheques is append-only');
END;

CREATE TRIGGER bank_deposit_cheques_delete_guard BEFORE DELETE ON bank_deposit_cheques
WHEN (SELECT status FROM bank_deposits WHERE id = OLD.deposit_id) <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'bank_deposit_cheques: lines of a posted deposit are immutable');
END;

------------------------------------------------------------------------------
-- Cheque history (F11 §7): one row per status change, plus the creation row.
------------------------------------------------------------------------------

CREATE TABLE cheque_events (
    id                 INTEGER PRIMARY KEY,
    cheque_id          INTEGER NOT NULL REFERENCES cheques(id),
    event              TEXT NOT NULL CHECK (event IN (
                           'RECEIVED', 'PDC', 'DEPOSITED', 'CLEARED', 'RETURNED',
                           'REDEPOSITED', 'CLOSED', 'CANCELLED', 'ISSUED')),
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    at                 TEXT NOT NULL,
    user_id            INTEGER NOT NULL REFERENCES users(id),
    deposit_id         INTEGER REFERENCES bank_deposits(id),
    journal_entry_id   INTEGER REFERENCES journal_entries(id),
    ar_entry_id        INTEGER REFERENCES ar_entries(id),
    return_reason      TEXT CHECK (return_reason IS NULL OR return_reason IN (
                           'INSUFFICIENT_FUNDS', 'SIGNATURE', 'STALE', 'STOPPED', 'OTHER')),
    charges            INTEGER NOT NULL DEFAULT 0 CHECK (charges >= 0),
    recovered          INTEGER CHECK (recovered IS NULL OR recovered IN (0, 1)),
    reason             TEXT CHECK (reason IS NULL OR length(reason) <= 200)
);

CREATE INDEX idx_cheque_events_cheque ON cheque_events(cheque_id, id);

-- The history of received cheques that existed before this slice: the creation row, and a
-- CANCELLED row for those a void already cancelled (F06 cancels a voided tender's cheque).
INSERT INTO cheque_events (cheque_id, event, business_date, at, user_id)
SELECT id,
       CASE WHEN status = 'PDC' THEN 'PDC' ELSE 'RECEIVED' END,
       substr(created_at, 1, 10), created_at, created_by
FROM cheques
WHERE direction = 'IN';

INSERT INTO cheque_events (cheque_id, event, business_date, at, user_id)
SELECT id, 'CANCELLED', substr(created_at, 1, 10), created_at, created_by
FROM cheques
WHERE direction = 'IN' AND status = 'CANCELLED';

CREATE TRIGGER cheque_events_no_update BEFORE UPDATE ON cheque_events
BEGIN
    SELECT RAISE(ABORT, 'cheque_events is append-only');
END;

CREATE TRIGGER cheque_events_no_delete BEFORE DELETE ON cheque_events
BEGIN
    SELECT RAISE(ABORT, 'cheque_events is append-only');
END;

------------------------------------------------------------------------------
-- Supplier payments (F12-FR-020..023). A payment is posted in one step; its number is SP-.
-- It writes one negative payables item; its allocations settle owed items and any rest
-- is the advance (the open part of that item).
------------------------------------------------------------------------------

CREATE TABLE supplier_payments (
    id                        INTEGER PRIMARY KEY,
    number                    TEXT NOT NULL UNIQUE CHECK (length(trim(number)) > 0),
    status                    TEXT NOT NULL CHECK (status IN ('POSTED', 'REVERSED')),
    business_date             TEXT NOT NULL
                              CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    supplier_id               INTEGER NOT NULL REFERENCES suppliers(id),
    supplier_name             TEXT NOT NULL,
    method                    TEXT NOT NULL CHECK (method IN ('CASH', 'CHEQUE', 'BANK_TRANSFER')),
    cash_account_id           INTEGER REFERENCES cash_accounts(id),
    bank_account_id           INTEGER REFERENCES bank_accounts(id),
    cheque_id                 INTEGER REFERENCES cheques(id),
    amount                    INTEGER NOT NULL CHECK (amount > 0),
    allocated_total           INTEGER NOT NULL CHECK (allocated_total >= 0),
    advance_amount            INTEGER NOT NULL CHECK (advance_amount >= 0),
    ledger_entry_id           INTEGER REFERENCES ap_entries(id),
    reversal_entry_id         INTEGER REFERENCES ap_entries(id),
    notes                     TEXT CHECK (notes IS NULL OR length(notes) <= 200),
    journal_entry_id          INTEGER REFERENCES journal_entries(id),
    reversal_journal_entry_id INTEGER REFERENCES journal_entries(id),
    reversal_reason           TEXT,
    reversed_at               TEXT,
    reversed_by               INTEGER REFERENCES users(id),
    client_request_id         TEXT NOT NULL UNIQUE CHECK (length(trim(client_request_id)) > 0),
    printed_count             INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    posted_at                 TEXT NOT NULL,
    posted_by                 INTEGER NOT NULL REFERENCES users(id),
    created_at                TEXT NOT NULL,
    created_by                INTEGER NOT NULL REFERENCES users(id),
    CHECK (allocated_total + advance_amount = amount),
    CHECK (method <> 'CASH' OR (cash_account_id IS NOT NULL AND bank_account_id IS NULL AND cheque_id IS NULL)),
    CHECK (method <> 'BANK_TRANSFER' OR (bank_account_id IS NOT NULL AND cash_account_id IS NULL AND cheque_id IS NULL)),
    CHECK (method <> 'CHEQUE' OR (bank_account_id IS NOT NULL AND cash_account_id IS NULL AND cheque_id IS NOT NULL)),
    CHECK (status = 'POSTED' OR (reversed_at IS NOT NULL AND reversal_reason IS NOT NULL))
);

CREATE INDEX idx_supplier_payments_supplier ON supplier_payments(supplier_id, id);

-- A payment is final once reversed. A POSTED payment may be reversed once, and its links
-- (journal, payables item, reversal) are set once, in the posting transaction.
CREATE TRIGGER supplier_payments_final_update BEFORE UPDATE ON supplier_payments
WHEN OLD.status = 'REVERSED' OR (
       NEW.printed_count < OLD.printed_count
    OR NEW.id IS NOT OLD.id
    OR NEW.number IS NOT OLD.number
    OR (NEW.status IS NOT OLD.status AND NOT (OLD.status = 'POSTED' AND NEW.status = 'REVERSED'))
    OR NEW.business_date IS NOT OLD.business_date
    OR NEW.supplier_id IS NOT OLD.supplier_id
    OR NEW.supplier_name IS NOT OLD.supplier_name
    OR NEW.method IS NOT OLD.method
    OR NEW.cash_account_id IS NOT OLD.cash_account_id
    OR NEW.bank_account_id IS NOT OLD.bank_account_id
    OR NEW.cheque_id IS NOT OLD.cheque_id
    OR NEW.amount IS NOT OLD.amount
    OR NEW.allocated_total IS NOT OLD.allocated_total
    OR NEW.advance_amount IS NOT OLD.advance_amount
    OR (OLD.ledger_entry_id IS NOT NULL AND NEW.ledger_entry_id IS NOT OLD.ledger_entry_id)
    OR (OLD.reversal_entry_id IS NOT NULL AND NEW.reversal_entry_id IS NOT OLD.reversal_entry_id)
    OR NEW.notes IS NOT OLD.notes
    OR (OLD.journal_entry_id IS NOT NULL AND NEW.journal_entry_id IS NOT OLD.journal_entry_id)
    OR (OLD.reversal_journal_entry_id IS NOT NULL AND NEW.reversal_journal_entry_id IS NOT OLD.reversal_journal_entry_id)
    OR (OLD.reversal_reason IS NOT NULL AND NEW.reversal_reason IS NOT OLD.reversal_reason)
    OR NEW.client_request_id IS NOT OLD.client_request_id
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.posted_by IS NOT OLD.posted_by
    OR NEW.created_at IS NOT OLD.created_at
    OR NEW.created_by IS NOT OLD.created_by)
BEGIN
    SELECT RAISE(ABORT, 'supplier_payments: a payment is final; only a POSTED one may be reversed once');
END;

CREATE TRIGGER supplier_payments_no_delete BEFORE DELETE ON supplier_payments
BEGIN
    SELECT RAISE(ABORT, 'supplier_payments: a payment is never deleted');
END;

------------------------------------------------------------------------------
-- Supplier bills (F12 §6): a non-stock supplier invoice (transport, services) posted to
-- expense accounts against payables. Its number is SB-.
------------------------------------------------------------------------------

CREATE TABLE supplier_bills (
    id                 INTEGER PRIMARY KEY,
    number             TEXT NOT NULL UNIQUE CHECK (length(trim(number)) > 0),
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    due_date           TEXT NOT NULL
                       CHECK (due_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    supplier_id        INTEGER NOT NULL REFERENCES suppliers(id),
    supplier_name      TEXT NOT NULL,
    supplier_invoice_no TEXT NOT NULL CHECK (length(trim(supplier_invoice_no)) > 0),
    total              INTEGER NOT NULL CHECK (total > 0),
    -- Set once, in the posting transaction (the header is written first, its id is the doc id).
    ap_entry_id        INTEGER UNIQUE REFERENCES ap_entries(id),
    journal_entry_id   INTEGER UNIQUE REFERENCES journal_entries(id),
    notes              TEXT CHECK (notes IS NULL OR length(notes) <= 200),
    client_request_id  TEXT NOT NULL UNIQUE CHECK (length(trim(client_request_id)) > 0),
    printed_count      INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    created_at         TEXT NOT NULL,
    created_by         INTEGER NOT NULL REFERENCES users(id),
    CHECK ((ap_entry_id IS NULL) = (journal_entry_id IS NULL))
);

CREATE INDEX idx_supplier_bills_supplier ON supplier_bills(supplier_id, supplier_invoice_no);

-- Only the posting links are written after insert (once), and the printed count rises.
CREATE TRIGGER supplier_bills_link_once BEFORE UPDATE ON supplier_bills
WHEN OLD.ap_entry_id IS NOT NULL
  OR NEW.printed_count < OLD.printed_count
  OR NEW.number IS NOT OLD.number
  OR NEW.total IS NOT OLD.total
  OR NEW.supplier_id IS NOT OLD.supplier_id
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.due_date IS NOT OLD.due_date
  OR NEW.supplier_invoice_no IS NOT OLD.supplier_invoice_no
  OR NEW.client_request_id IS NOT OLD.client_request_id
BEGIN
    SELECT RAISE(ABORT, 'supplier_bills: a posted bill is immutable');
END;

CREATE TABLE supplier_bill_lines (
    id              INTEGER PRIMARY KEY,
    bill_id         INTEGER NOT NULL REFERENCES supplier_bills(id),
    line_no         INTEGER NOT NULL CHECK (line_no >= 1),
    description     TEXT NOT NULL CHECK (length(trim(description)) > 0),
    gl_account_id   INTEGER NOT NULL REFERENCES gl_accounts(id),
    amount          INTEGER NOT NULL CHECK (amount > 0),
    UNIQUE (bill_id, line_no)
);

CREATE TRIGGER supplier_bills_no_delete BEFORE DELETE ON supplier_bills
BEGIN
    SELECT RAISE(ABORT, 'supplier_bills is append-only');
END;

CREATE TRIGGER supplier_bill_lines_no_update BEFORE UPDATE ON supplier_bill_lines
BEGIN
    SELECT RAISE(ABORT, 'supplier_bill_lines is append-only');
END;

CREATE TRIGGER supplier_bill_lines_no_delete BEFORE DELETE ON supplier_bill_lines
BEGIN
    SELECT RAISE(ABORT, 'supplier_bill_lines is append-only');
END;

------------------------------------------------------------------------------
-- Supplier credit and debit notes (F12-FR-030/031). A credit note (SCN-) reduces what is
-- owed (a negative item, allocated to the invoices its lines name); a debit note (SDN-)
-- increases it (an owed item, no allocation). Lines carry the GL account they post to.
------------------------------------------------------------------------------

CREATE TABLE supplier_notes (
    id                 INTEGER PRIMARY KEY,
    number             TEXT NOT NULL UNIQUE CHECK (length(trim(number)) > 0),
    kind               TEXT NOT NULL CHECK (kind IN ('CREDIT', 'DEBIT')),
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    supplier_id        INTEGER NOT NULL REFERENCES suppliers(id),
    supplier_name      TEXT NOT NULL,
    reason             TEXT NOT NULL CHECK (length(trim(reason)) BETWEEN 1 AND 200),
    total              INTEGER NOT NULL CHECK (total > 0),
    -- Set once, in the posting transaction (see supplier_bills).
    ap_entry_id        INTEGER UNIQUE REFERENCES ap_entries(id),
    journal_entry_id   INTEGER UNIQUE REFERENCES journal_entries(id),
    client_request_id  TEXT NOT NULL UNIQUE CHECK (length(trim(client_request_id)) > 0),
    printed_count      INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    created_at         TEXT NOT NULL,
    created_by         INTEGER NOT NULL REFERENCES users(id),
    CHECK ((ap_entry_id IS NULL) = (journal_entry_id IS NULL))
);

CREATE INDEX idx_supplier_notes_supplier ON supplier_notes(supplier_id, id);

CREATE TRIGGER supplier_notes_link_once BEFORE UPDATE ON supplier_notes
WHEN OLD.ap_entry_id IS NOT NULL
  OR NEW.printed_count < OLD.printed_count
  OR NEW.number IS NOT OLD.number
  OR NEW.kind IS NOT OLD.kind
  OR NEW.total IS NOT OLD.total
  OR NEW.supplier_id IS NOT OLD.supplier_id
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.reason IS NOT OLD.reason
  OR NEW.client_request_id IS NOT OLD.client_request_id
BEGIN
    SELECT RAISE(ABORT, 'supplier_notes: a posted note is immutable');
END;

CREATE TABLE supplier_note_lines (
    id                INTEGER PRIMARY KEY,
    note_id           INTEGER NOT NULL REFERENCES supplier_notes(id),
    line_no           INTEGER NOT NULL CHECK (line_no >= 1),
    -- The supplier invoice a credit note line applies to (F12-FR-030); NULL = no invoice.
    owed_entry_id     INTEGER REFERENCES ap_entries(id),
    description       TEXT NOT NULL CHECK (length(trim(description)) > 0),
    gl_account_id     INTEGER NOT NULL REFERENCES gl_accounts(id),
    amount            INTEGER NOT NULL CHECK (amount > 0),
    UNIQUE (note_id, line_no)
);

CREATE TRIGGER supplier_notes_no_delete BEFORE DELETE ON supplier_notes
BEGIN
    SELECT RAISE(ABORT, 'supplier_notes is append-only');
END;

CREATE TRIGGER supplier_note_lines_no_update BEFORE UPDATE ON supplier_note_lines
BEGIN
    SELECT RAISE(ABORT, 'supplier_note_lines is append-only');
END;

CREATE TRIGGER supplier_note_lines_no_delete BEFORE DELETE ON supplier_note_lines
BEGIN
    SELECT RAISE(ABORT, 'supplier_note_lines is append-only');
END;

------------------------------------------------------------------------------
-- Posting keys and number series.
------------------------------------------------------------------------------

-- cheques.deposit.early (approve a deposit of a cheque dated after the deposit day,
-- F11-FR-004): Owner and Manager.
INSERT INTO role_permissions (role_id, permission) VALUES
    (2, 'cheques.deposit.early'), (3, 'cheques.deposit.early');

-- The payables control account credited by a supplier bill or debit note.
INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
SELECT 'SUPPLIER.PAYABLE', NULL, a.id, '2000-01-01T00:00:00Z', 1
FROM gl_accounts a WHERE a.code = '2000';

-- The receivables control account debited when a customer's cheque is returned.
INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
SELECT 'CHEQUE.RETURN_AR', NULL, a.id, '2000-01-01T00:00:00Z', 1
FROM gl_accounts a WHERE a.code = '1200';

-- SCN and SDN (supplier credit and debit notes) are seeded by 0002; SB is new.
INSERT INTO number_series (code, prefix, next_number, padding, reset_policy) VALUES
    ('SB', 'SB-', 1, 6, 'NEVER');     -- Supplier bill
