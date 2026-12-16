-- 0035_commission_tiers_setoff: F15 tiered commission, commission payment reversal and
-- set-off against the mechanic's customer account (slice 18 of F15).
--
-- * `commission_entries` rebuilt:
--     - kind TIER_ADJUST and source TIER_SETTLEMENT: the month-end true-up of a TIERED
--       scheme (F15-FR-025). It has no invoice (invoice_id NULL) and names its month in
--       `tier_month`.
--     - the PAID -> PAYABLE move is allowed only for an entry released by a payment
--       reversal (the reversal table and its entry links are written first).
-- * `commission_payments` rebuilt: method SETOFF (set off against the mechanic's customer
--   account; no cash, bank or cheque).
-- * `commission_payment_reversals` and `commission_payment_reversal_entries`: a reversal
--   of a CP- payment (F15-FR-030). Append-only; the journal reverses the payment's journal.
-- * `ar_entries` widened with COMMISSION_SETOFF (a credit item on the customer account,
--   the set-off) and COMMISSION_SETOFF_VOID (the debit item a reversal of a set-off posts).
--   `ar_allocations` widened with the source COMMISSION_SETOFF_VOID (the void debit is
--   allocated against the credit it undoes).
--
-- Rebuilt tables are copied with their ids, so the foreign keys that point at them still
-- resolve (the approach of 0023, 0024 and 0028). Earlier migrations are not edited.

PRAGMA defer_foreign_keys = ON;

-- sales_invoices_posted_immutable names commission_entries in its body. SQLite re-checks
-- every trigger when a table is renamed, so the trigger is set aside while the tables are
-- rebuilt and recreated at the end (its 0026 definition, unchanged).
DROP TRIGGER sales_invoices_posted_immutable;

------------------------------------------------------------------------------
-- commission_payments: the SETOFF method.
------------------------------------------------------------------------------

CREATE TABLE commission_entries_keep AS SELECT * FROM commission_entries;
DROP TABLE commission_entries;

DROP TRIGGER commission_payments_immutable;
DROP TRIGGER commission_payments_no_delete;
DROP INDEX idx_commission_payments_mechanic;

CREATE TABLE commission_payments_new (
    id                 INTEGER PRIMARY KEY,
    number             TEXT NOT NULL UNIQUE CHECK (length(trim(number)) > 0),
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    mechanic_id        INTEGER NOT NULL REFERENCES mechanics(id),
    amount             INTEGER NOT NULL CHECK (amount > 0),
    method             TEXT NOT NULL CHECK (method IN ('CASH', 'BANK_TRANSFER', 'CHEQUE', 'SETOFF')),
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
                                  AND cheque_id IS NOT NULL)),
    CHECK (method <> 'SETOFF' OR (cash_account_id IS NULL AND bank_account_id IS NULL
                                  AND cheque_id IS NULL))
);

INSERT INTO commission_payments_new
    (id, number, business_date, mechanic_id, amount, method, cash_account_id, bank_account_id,
     cheque_id, entry_count, journal_entry_id, notes, client_request_id, printed_count,
     created_at, created_by)
SELECT id, number, business_date, mechanic_id, amount, method, cash_account_id, bank_account_id,
       cheque_id, entry_count, journal_entry_id, notes, client_request_id, printed_count,
       created_at, created_by
FROM commission_payments;

DROP TABLE commission_payments;
ALTER TABLE commission_payments_new RENAME TO commission_payments;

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
-- commission_entries: TIER_ADJUST rows (no invoice, a tier month) and the release of
-- paid entries by a payment reversal.
------------------------------------------------------------------------------

CREATE TABLE commission_entries (
    id               INTEGER PRIMARY KEY,
    mechanic_id      INTEGER NOT NULL REFERENCES mechanics(id),
    scheme_id        INTEGER NOT NULL REFERENCES commission_schemes(id),
    invoice_id       INTEGER REFERENCES sales_invoices(id),
    kind             TEXT NOT NULL CHECK (kind IN (
                         'ACCRUAL', 'RETURN', 'VOID', 'REASSIGN_OUT', 'REASSIGN_IN',
                         'TIER_ADJUST')),
    source_type      TEXT NOT NULL CHECK (source_type IN (
                         'SALE', 'SALE_RETURN', 'SALE_VOID', 'SALE_REASSIGN',
                         'TIER_SETTLEMENT')),
    source_id        INTEGER NOT NULL,
    doc_no           TEXT NOT NULL CHECK (length(trim(doc_no)) > 0),
    business_date    TEXT NOT NULL
                     CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    tier_month       TEXT
                     CHECK (tier_month IS NULL
                            OR tier_month GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]'),
    base_amount      INTEGER NOT NULL,
    amount           INTEGER NOT NULL CHECK (amount <> 0),
    status           TEXT NOT NULL CHECK (status IN ('PENDING', 'PAYABLE', 'PAID')),
    payment_id       INTEGER REFERENCES commission_payments(id),
    paid_at          TEXT,
    journal_entry_id INTEGER REFERENCES journal_entries(id),
    created_at       TEXT NOT NULL,
    created_by       INTEGER NOT NULL REFERENCES users(id),
    -- Earning rows are positive; reversing rows are negative (F15-FR-023). A tier
    -- adjustment may be either sign (F15-FR-025).
    CHECK (kind NOT IN ('ACCRUAL', 'REASSIGN_IN') OR amount > 0),
    CHECK (kind IN ('ACCRUAL', 'REASSIGN_IN', 'TIER_ADJUST') OR amount < 0),
    -- A tier adjustment belongs to no invoice and names its month; a sale row names none.
    CHECK ((kind = 'TIER_ADJUST') = (invoice_id IS NULL)),
    CHECK ((kind = 'TIER_ADJUST') = (tier_month IS NOT NULL)),
    CHECK ((kind = 'TIER_ADJUST') = (source_type = 'TIER_SETTLEMENT')),
    -- Paid means a payment and a paid time; nothing else carries them.
    CHECK ((status = 'PAID') = (payment_id IS NOT NULL)),
    CHECK ((status = 'PAID') = (paid_at IS NOT NULL))
);

INSERT INTO commission_entries
    (id, mechanic_id, scheme_id, invoice_id, kind, source_type, source_id, doc_no,
     business_date, tier_month, base_amount, amount, status, payment_id, paid_at,
     journal_entry_id, created_at, created_by)
SELECT id, mechanic_id, scheme_id, invoice_id, kind, source_type, source_id, doc_no,
       business_date, NULL, base_amount, amount, status, payment_id, paid_at,
       journal_entry_id, created_at, created_by
FROM commission_entries_keep;

DROP TABLE commission_entries_keep;

CREATE INDEX idx_commission_entries_mechanic_status ON commission_entries(mechanic_id, status);
CREATE INDEX idx_commission_entries_invoice ON commission_entries(invoice_id);
CREATE INDEX idx_commission_entries_payment ON commission_entries(payment_id);
CREATE INDEX idx_commission_entries_date ON commission_entries(business_date);
CREATE INDEX idx_commission_entries_tier ON commission_entries(mechanic_id, tier_month);

------------------------------------------------------------------------------
-- Payment reversals (F15-FR-030). One reversal per payment; append-only.
------------------------------------------------------------------------------

CREATE TABLE commission_payment_reversals (
    id                 INTEGER PRIMARY KEY,
    payment_id         INTEGER NOT NULL UNIQUE REFERENCES commission_payments(id),
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    reason             TEXT NOT NULL CHECK (length(trim(reason)) BETWEEN 1 AND 200),
    journal_entry_id   INTEGER REFERENCES journal_entries(id),
    client_request_id  TEXT NOT NULL UNIQUE,
    created_at         TEXT NOT NULL,
    created_by         INTEGER NOT NULL REFERENCES users(id)
);

CREATE TABLE commission_payment_reversal_entries (
    reversal_id  INTEGER NOT NULL REFERENCES commission_payment_reversals(id),
    entry_id     INTEGER NOT NULL REFERENCES commission_entries(id),
    PRIMARY KEY (reversal_id, entry_id)
);

CREATE TRIGGER commission_payment_reversals_no_update BEFORE UPDATE ON commission_payment_reversals
BEGIN
    SELECT RAISE(ABORT, 'commission_payment_reversals is append-only');
END;

CREATE TRIGGER commission_payment_reversals_no_delete BEFORE DELETE ON commission_payment_reversals
BEGIN
    SELECT RAISE(ABORT, 'commission_payment_reversals is append-only');
END;

CREATE TRIGGER commission_payment_reversal_entries_no_update
BEFORE UPDATE ON commission_payment_reversal_entries
BEGIN
    SELECT RAISE(ABORT, 'commission_payment_reversal_entries is append-only');
END;

CREATE TRIGGER commission_payment_reversal_entries_no_delete
BEFORE DELETE ON commission_payment_reversal_entries
BEGIN
    SELECT RAISE(ABORT, 'commission_payment_reversal_entries is append-only');
END;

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
  OR NEW.tier_month IS NOT OLD.tier_month
  OR NEW.base_amount IS NOT OLD.base_amount
  OR NEW.amount IS NOT OLD.amount
  OR NEW.created_at IS NOT OLD.created_at
  OR NEW.created_by IS NOT OLD.created_by
BEGIN
    SELECT RAISE(ABORT, 'commission_entries: the amounts and links of an entry are immutable');
END;

-- A paid entry is final, except that a payment reversal releases it (to PAYABLE, with
-- its link written in commission_payment_reversal_entries first). Only a payable entry
-- can be paid.
CREATE TRIGGER commission_entries_status_guard BEFORE UPDATE OF status ON commission_entries
WHEN (OLD.status = 'PAID'
      AND NOT (NEW.status = 'PAYABLE'
               AND EXISTS (SELECT 1 FROM commission_payment_reversal_entries r
                           WHERE r.entry_id = OLD.id)))
  OR (NEW.status = 'PAID' AND OLD.status <> 'PAYABLE')
BEGIN
    SELECT RAISE(ABORT, 'commission_entries: a paid entry is final; only a payable entry is paid');
END;

-- The payment and the journal link are set once. A release by a reversal clears the
-- payment link, and only for an entry the reversal lists.
CREATE TRIGGER commission_entries_links_set_once BEFORE UPDATE ON commission_entries
WHEN (OLD.payment_id IS NOT NULL AND NEW.payment_id IS NOT OLD.payment_id
      AND NOT (NEW.payment_id IS NULL
               AND EXISTS (SELECT 1 FROM commission_payment_reversal_entries r
                           WHERE r.entry_id = OLD.id)))
  OR (OLD.journal_entry_id IS NOT NULL AND NEW.journal_entry_id IS NOT OLD.journal_entry_id)
BEGIN
    SELECT RAISE(ABORT, 'commission_entries: the payment and journal links are set once');
END;

------------------------------------------------------------------------------
-- ar_entries: COMMISSION_SETOFF (credit) and COMMISSION_SETOFF_VOID (debit).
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
                       'COMMISSION_SETOFF', 'COMMISSION_SETOFF_VOID')),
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
                       'COMMISSION_SETOFF_VOID') AND NEW.amount <= 0)
  OR (NEW.doc_type IN ('SALE_VOID', 'SALE_RETURN', 'RECEIPT', 'CHEQUE_REDEPOSIT', 'OPENING_CREDIT',
                       'COMMISSION_SETOFF') AND NEW.amount >= 0)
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
-- ar_allocations: the 0028 definition, with COMMISSION_SETOFF_VOID as a source.
------------------------------------------------------------------------------

CREATE TABLE ar_allocations (
    id               INTEGER PRIMARY KEY,
    debit_entry_id   INTEGER NOT NULL REFERENCES ar_entries(id),
    credit_entry_id  INTEGER NOT NULL REFERENCES ar_entries(id),
    amount           INTEGER NOT NULL CHECK (amount <> 0),
    discount_amount  INTEGER NOT NULL DEFAULT 0,
    source_type      TEXT NOT NULL CHECK (source_type IN (
                         'RECEIPT', 'RECEIPT_VOID', 'APPLY_CREDIT', 'SALE_VOID', 'EXCHANGE',
                         'CHEQUE_REDEPOSIT', 'COMMISSION_SETOFF_VOID')),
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
-- sales_invoices_posted_immutable (0026 definition), recreated now that its tables exist.
------------------------------------------------------------------------------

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
