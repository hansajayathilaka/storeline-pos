-- 0033_bank_reconciliation: F16-FR-032 bank reconciliation workflow (slice 16).
--
-- A reconciliation is a DRAFT while the accountant ticks lines, then FINISHED (saved
-- report) or CANCELLED (discarded). The draft lines are kept in
-- bank_reconciliation_items. Journal lines are marked only when a reconciliation is
-- finished: bank_reconciliation_id and cleared_date are set together, once.
--
-- bank_reconciliations is rebuilt because its CHECK on status and the finish fields
-- cannot be altered in place (same rebuild as cheques in 0024). Rows that exist are
-- carried over unchanged (no service wrote any before this migration).
--
-- Guards (append-only, F16-BR-003):
--   * one DRAFT per bank account (partial unique index);
--   * a reconciliation's identity and statement fields never change; it leaves DRAFT
--     once, to FINISHED or CANCELLED, and is never deleted;
--   * draft items are written only while their reconciliation is a DRAFT;
--   * a journal line is cleared at most once, by a DRAFT reconciliation of its own
--     bank account, with both cleared columns set together.
--
-- Permission: gl.bank.reconcile (Owner, Manager, Accountant).

PRAGMA defer_foreign_keys = ON;

CREATE TABLE bank_reconciliations_new (
    id                INTEGER PRIMARY KEY,
    bank_account_id   INTEGER NOT NULL REFERENCES bank_accounts(id),
    statement_date    TEXT NOT NULL
                      CHECK (statement_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    statement_balance INTEGER NOT NULL,
    book_balance      INTEGER NOT NULL DEFAULT 0,
    status            TEXT NOT NULL DEFAULT 'DRAFT'
                      CHECK (status IN ('DRAFT', 'FINISHED', 'CANCELLED')),
    expected_balance  INTEGER NOT NULL DEFAULT 0,
    difference        INTEGER NOT NULL DEFAULT 0,
    difference_reason TEXT
                      CHECK (difference_reason IS NULL OR length(trim(difference_reason)) BETWEEN 3 AND 200),
    cleared_count     INTEGER NOT NULL DEFAULT 0 CHECK (cleared_count >= 0),
    finished_at       TEXT,
    finished_by       INTEGER REFERENCES users(id),
    cancelled_at      TEXT,
    cancelled_by      INTEGER REFERENCES users(id),
    created_at        TEXT NOT NULL,
    created_by        INTEGER NOT NULL REFERENCES users(id),
    CHECK ((status = 'FINISHED') = (finished_at IS NOT NULL)),
    CHECK ((status = 'FINISHED') = (finished_by IS NOT NULL)),
    CHECK ((status = 'CANCELLED') = (cancelled_at IS NOT NULL) AND (status <> 'CANCELLED' OR cancelled_by IS NOT NULL)),
    CHECK (status = 'FINISHED' OR (difference = 0 AND difference_reason IS NULL AND expected_balance = 0)),
    CHECK (difference = 0 OR difference_reason IS NOT NULL)
);

INSERT INTO bank_reconciliations_new
    (id, bank_account_id, statement_date, statement_balance, book_balance, status,
     finished_at, finished_by, created_at, created_by)
SELECT id, bank_account_id, statement_date, statement_balance, book_balance, status,
       CASE WHEN status = 'FINISHED' THEN created_at END,
       CASE WHEN status = 'FINISHED' THEN created_by END,
       created_at, created_by
FROM bank_reconciliations;

DROP TABLE bank_reconciliations;
ALTER TABLE bank_reconciliations_new RENAME TO bank_reconciliations;

CREATE UNIQUE INDEX idx_bank_reconciliations_one_draft
    ON bank_reconciliations(bank_account_id) WHERE status = 'DRAFT';
CREATE INDEX idx_bank_reconciliations_account
    ON bank_reconciliations(bank_account_id, statement_date);

CREATE TRIGGER bank_reconciliations_no_delete BEFORE DELETE ON bank_reconciliations
BEGIN
    SELECT RAISE(ABORT, 'bank_reconciliations cannot be deleted');
END;

CREATE TRIGGER bank_reconciliations_limited_update BEFORE UPDATE ON bank_reconciliations
WHEN OLD.status <> 'DRAFT'
  OR NEW.status = 'DRAFT'
  OR NEW.id IS NOT OLD.id
  OR NEW.bank_account_id IS NOT OLD.bank_account_id
  OR NEW.statement_date IS NOT OLD.statement_date
  OR NEW.statement_balance IS NOT OLD.statement_balance
  OR NEW.created_at IS NOT OLD.created_at
  OR NEW.created_by IS NOT OLD.created_by
BEGIN
    SELECT RAISE(ABORT, 'bank_reconciliations: only a DRAFT may be finished or cancelled');
END;

-- Draft items: written and ticked only while the reconciliation is a DRAFT.
CREATE TRIGGER bank_reconciliation_items_insert_guard BEFORE INSERT ON bank_reconciliation_items
WHEN (SELECT r.status FROM bank_reconciliations r WHERE r.id = NEW.reconciliation_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'bank_reconciliation_items: items change only while the reconciliation is a DRAFT');
END;

CREATE TRIGGER bank_reconciliation_items_update_guard BEFORE UPDATE ON bank_reconciliation_items
WHEN (SELECT r.status FROM bank_reconciliations r WHERE r.id = OLD.reconciliation_id) IS NOT 'DRAFT'
  OR NEW.reconciliation_id IS NOT OLD.reconciliation_id
  OR NEW.journal_line_id IS NOT OLD.journal_line_id
BEGIN
    SELECT RAISE(ABORT, 'bank_reconciliation_items: items change only while the reconciliation is a DRAFT');
END;

-- Journal lines: cleared once, both columns together, by a DRAFT reconciliation of the
-- line's own bank account. Finishing sets both columns in one statement while the
-- reconciliation is still a DRAFT.
CREATE TRIGGER journal_lines_recon_once BEFORE UPDATE OF bank_reconciliation_id, cleared_date ON journal_lines
WHEN (OLD.bank_reconciliation_id IS NOT NULL OR OLD.cleared_date IS NOT NULL)
 AND (NEW.bank_reconciliation_id IS NOT OLD.bank_reconciliation_id
      OR NEW.cleared_date IS NOT OLD.cleared_date)
BEGIN
    SELECT RAISE(ABORT, 'journal_lines: a cleared line cannot be changed');
END;

CREATE TRIGGER journal_lines_recon_pair BEFORE UPDATE OF bank_reconciliation_id, cleared_date ON journal_lines
WHEN (NEW.bank_reconciliation_id IS NULL) <> (NEW.cleared_date IS NULL)
BEGIN
    SELECT RAISE(ABORT, 'journal_lines: reconciliation link and cleared date are set together');
END;

CREATE TRIGGER journal_lines_recon_link BEFORE UPDATE OF bank_reconciliation_id ON journal_lines
WHEN NEW.bank_reconciliation_id IS NOT NULL
 AND NOT EXISTS (
    SELECT 1
    FROM bank_reconciliations r
    JOIN bank_accounts b ON b.id = r.bank_account_id
    WHERE r.id = NEW.bank_reconciliation_id
      AND r.status = 'DRAFT'
      AND b.gl_account_id = NEW.account_id)
BEGIN
    SELECT RAISE(ABORT, 'journal_lines: a line is cleared only by a DRAFT reconciliation of its own bank account');
END;

-- Permission: gl.bank.reconcile. Owner and Manager and Accountant keep the reconciliation.
INSERT INTO role_permissions (role_id, permission)
SELECT id, 'gl.bank.reconcile' FROM roles WHERE code IN ('OWNER', 'MANAGER', 'ACCOUNTANT');
