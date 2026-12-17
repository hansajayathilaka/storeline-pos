-- 0041_voucher_cheques: F16-FR-020 payment voucher paid by cheque issues an F11 cheque.
--
-- A payment voucher (PV-) paid by CHEQUE now writes an issued cheque (direction OUT,
-- status ISSUED) with source_type VOUCHER_PAYMENT and source_id = the voucher id, so the
-- cheque appears in the F11 register and clears through cheque_clear like a supplier
-- payment cheque. Reversing the voucher cancels that cheque while it is still ISSUED.
--
-- cheques is rebuilt because the CHECK on source_type cannot be altered in place. The
-- rebuild is the same as 0026: ids are kept, every foreign key from other tables stays
-- valid, and the triggers are recreated with the same definitions.
--
-- Foreign keys are deferred for the swap: dropping the parent counts the child rows that
-- point at it. The statements run inside the migration transaction.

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
                              'SALE', 'RECEIPT', 'SUPPLIER_PAYMENT', 'COMMISSION_PAYMENT',
                              'OPENING', 'VOUCHER_PAYMENT')),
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
