-- 0036_customer_notes_write_off: F10 customer credit and debit notes (F10-FR-030) and the
-- bulk write-off of small balances to Bad debts (F10-FR-031).
--
-- * `ar_entries` widened with CUSTOMER_CREDIT_NOTE (a credit item, the note reduces what the
--   customer owes) and CUSTOMER_DEBIT_NOTE (a debit item with a due date). `ar_allocations`
--   widened with the source CUSTOMER_NOTE: a credit note allocated to the invoices its lines
--   name, or to the oldest open debits when it writes off a balance.
-- * `customer_notes` (kind CREDIT/DEBIT, number CN-/DN-, source MANUAL or WRITE_OFF) and
--   `customer_note_lines` (description, amount, GL account, and the invoice a line settles).
--   Append-only. The header's ar_entry and journal links are set once, in the posting
--   transaction (the same pattern as supplier_notes in 0024).
-- * posting key CUSTOMER_NOTE.AR (the receivables control, 1200) for the control side of a
--   note. Permission receivables.write_off for the Owner and the Manager.
--
-- Rebuilt tables are copied with their ids, so the foreign keys that point at them still
-- resolve (the approach of 0023, 0024, 0028 and 0035). Earlier migrations are not edited.

PRAGMA defer_foreign_keys = ON;

------------------------------------------------------------------------------
-- ar_entries and ar_allocations: the 0035 definitions, widened (see below).
------------------------------------------------------------------------------

-- ar_entries: CUSTOMER_CREDIT_NOTE (credit) and CUSTOMER_DEBIT_NOTE (debit), F10-FR-030.
------------------------------------------------------------------------------

CREATE TABLE ar_allocations_keep AS SELECT * FROM ar_allocations;
DROP TABLE ar_allocations;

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
                       'CHEQUE_RETURN', 'CHEQUE_REDEPOSIT', 'OPENING', 'OPENING_CREDIT',
                       'COMMISSION_SETOFF', 'COMMISSION_SETOFF_VOID',
                       'CUSTOMER_CREDIT_NOTE', 'CUSTOMER_DEBIT_NOTE')),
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

DROP TABLE ar_entries;
ALTER TABLE ar_entries_new RENAME TO ar_entries;

CREATE UNIQUE INDEX ux_ar_entries_doc ON ar_entries(doc_type, doc_id);
CREATE INDEX idx_ar_entries_customer ON ar_entries(customer_id, id);

CREATE TRIGGER ar_entries_sign_by_type BEFORE INSERT ON ar_entries
WHEN (NEW.doc_type IN ('SALE', 'RECEIPT_VOID', 'CHEQUE_RETURN', 'OPENING',
                       'COMMISSION_SETOFF_VOID', 'CUSTOMER_DEBIT_NOTE') AND NEW.amount <= 0)
  OR (NEW.doc_type IN ('SALE_VOID', 'SALE_RETURN', 'RECEIPT', 'CHEQUE_REDEPOSIT', 'OPENING_CREDIT',
                       'COMMISSION_SETOFF', 'CUSTOMER_CREDIT_NOTE') AND NEW.amount >= 0)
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
-- ar_allocations: the 0035 definition, with CUSTOMER_NOTE as a source (a credit note
-- allocated to the invoices its lines name, or the write-off of a small balance).
------------------------------------------------------------------------------

CREATE TABLE ar_allocations (
    id               INTEGER PRIMARY KEY,
    debit_entry_id   INTEGER NOT NULL REFERENCES ar_entries(id),
    credit_entry_id  INTEGER NOT NULL REFERENCES ar_entries(id),
    amount           INTEGER NOT NULL CHECK (amount <> 0),
    discount_amount  INTEGER NOT NULL DEFAULT 0,
    source_type      TEXT NOT NULL CHECK (source_type IN (
                         'RECEIPT', 'RECEIPT_VOID', 'APPLY_CREDIT', 'SALE_VOID', 'EXCHANGE',
                         'CHEQUE_REDEPOSIT', 'COMMISSION_SETOFF_VOID', 'CUSTOMER_NOTE')),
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
-- Customer credit and debit notes (F10-FR-030, F10-FR-031). A credit note (CN-) is a credit
-- item (negative) and may allocate to the invoices its lines name; a debit note (DN-) is a
-- debit item with a due date (F10-BR-002) and takes no allocation. Lines carry the GL
-- account they post to. Both sides are posted in one transaction.
------------------------------------------------------------------------------

CREATE TABLE customer_notes (
    id                 INTEGER PRIMARY KEY,
    number             TEXT NOT NULL UNIQUE CHECK (length(trim(number)) > 0),
    kind               TEXT NOT NULL CHECK (kind IN ('CREDIT', 'DEBIT')),
    -- WRITE_OFF: posted by the bulk write-off of small balances (ar_write_off).
    source             TEXT NOT NULL DEFAULT 'MANUAL' CHECK (source IN ('MANUAL', 'WRITE_OFF')),
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    customer_id        INTEGER NOT NULL REFERENCES customers(id),
    customer_name      TEXT NOT NULL,
    reason             TEXT NOT NULL CHECK (length(trim(reason)) BETWEEN 1 AND 200),
    total              INTEGER NOT NULL CHECK (total > 0),
    -- Set once, in the posting transaction (see supplier_notes).
    ar_entry_id        INTEGER UNIQUE REFERENCES ar_entries(id),
    journal_entry_id   INTEGER UNIQUE REFERENCES journal_entries(id),
    client_request_id  TEXT NOT NULL UNIQUE CHECK (length(trim(client_request_id)) > 0),
    printed_count      INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    created_at         TEXT NOT NULL,
    created_by         INTEGER NOT NULL REFERENCES users(id),
    CHECK ((ar_entry_id IS NULL) = (journal_entry_id IS NULL)),
    CHECK (source = 'MANUAL' OR kind = 'CREDIT')
);

CREATE INDEX idx_customer_notes_customer ON customer_notes(customer_id, id);

CREATE TRIGGER customer_notes_link_once BEFORE UPDATE ON customer_notes
WHEN OLD.ar_entry_id IS NOT NULL
  OR NEW.printed_count < OLD.printed_count
  OR NEW.number IS NOT OLD.number
  OR NEW.kind IS NOT OLD.kind
  OR NEW.source IS NOT OLD.source
  OR NEW.total IS NOT OLD.total
  OR NEW.customer_id IS NOT OLD.customer_id
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.reason IS NOT OLD.reason
  OR NEW.client_request_id IS NOT OLD.client_request_id
BEGIN
    SELECT RAISE(ABORT, 'customer_notes: a posted note is immutable');
END;

CREATE TRIGGER customer_notes_no_delete BEFORE DELETE ON customer_notes
BEGIN
    SELECT RAISE(ABORT, 'customer_notes is append-only');
END;

CREATE TABLE customer_note_lines (
    id                INTEGER PRIMARY KEY,
    note_id           INTEGER NOT NULL REFERENCES customer_notes(id),
    line_no           INTEGER NOT NULL CHECK (line_no >= 1),
    -- The invoice (debit item) a credit note line settles; NULL = on account (F10-FR-030).
    debit_entry_id    INTEGER REFERENCES ar_entries(id),
    description       TEXT NOT NULL CHECK (length(trim(description)) > 0),
    gl_account_id     INTEGER NOT NULL REFERENCES gl_accounts(id),
    amount            INTEGER NOT NULL CHECK (amount > 0),
    UNIQUE (note_id, line_no)
);

CREATE TRIGGER customer_note_lines_no_update BEFORE UPDATE ON customer_note_lines
BEGIN
    SELECT RAISE(ABORT, 'customer_note_lines is append-only');
END;

CREATE TRIGGER customer_note_lines_no_delete BEFORE DELETE ON customer_note_lines
BEGIN
    SELECT RAISE(ABORT, 'customer_note_lines is append-only');
END;

------------------------------------------------------------------------------
-- Posting key and permission.
------------------------------------------------------------------------------

-- The receivables control account of a customer note (1200, as SALE_RETURN.AR).
INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
SELECT 'CUSTOMER_NOTE.AR', NULL, a.id, '2000-01-01T00:00:00Z', 1
FROM gl_accounts a WHERE a.code = '1200';

-- receivables.write_off (bulk write-off of small balances, F10-FR-031): Owner and Manager.
INSERT INTO role_permissions (role_id, permission) VALUES
    (2, 'receivables.write_off'), (3, 'receivables.write_off');
