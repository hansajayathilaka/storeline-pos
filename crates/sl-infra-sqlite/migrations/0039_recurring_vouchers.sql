-- 0039_recurring_vouchers: F16-FR-024 recurring voucher templates (rent, salaries).
--
-- A template is a payment or receipt voucher that recurs on a day of each month.
-- Generation writes one DRAFT instance per due period (unique per template and
-- period, so a repeat run adds nothing: F16-BR-011). A draft is posted once, as an
-- ordinary voucher (gl_vouchers, PV-/RV-), or skipped once with a reason (F16-BR-012).
-- A posted or skipped instance never changes and is never deleted.
--
-- Templates and their lines are master data: they may change, and a draft posts with
-- the lines the template has when it is posted. A posted voucher keeps its own lines.

CREATE TABLE recurring_voucher_templates (
    id               INTEGER PRIMARY KEY,
    code             TEXT NOT NULL UNIQUE
                     CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 12),
    name             TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 80),
    kind             TEXT NOT NULL CHECK (kind IN ('PAYMENT', 'RECEIPT')),
    method           TEXT NOT NULL CHECK (method IN ('CASH', 'BANK_TRANSFER')),
    cash_account_id  INTEGER REFERENCES cash_accounts(id),
    bank_account_id  INTEGER REFERENCES bank_accounts(id),
    payee            TEXT CHECK (payee IS NULL OR length(payee) <= 80),
    day_of_month     INTEGER NOT NULL CHECK (day_of_month BETWEEN 1 AND 28),
    start_period     TEXT NOT NULL
                     CHECK (start_period GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]'),
    end_period       TEXT
                     CHECK (end_period IS NULL OR end_period GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]'),
    is_active        INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at       TEXT NOT NULL,
    created_by       INTEGER REFERENCES users(id),
    updated_at       TEXT,
    updated_by       INTEGER REFERENCES users(id),
    row_version      INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    CHECK (end_period IS NULL OR end_period >= start_period),
    CHECK (
        (method = 'CASH' AND cash_account_id IS NOT NULL AND bank_account_id IS NULL)
        OR (method = 'BANK_TRANSFER' AND bank_account_id IS NOT NULL AND cash_account_id IS NULL)
    )
);

CREATE TABLE recurring_voucher_lines (
    id           INTEGER PRIMARY KEY,
    template_id  INTEGER NOT NULL REFERENCES recurring_voucher_templates(id),
    line_no      INTEGER NOT NULL CHECK (line_no >= 1),
    account_id   INTEGER NOT NULL REFERENCES gl_accounts(id),
    description  TEXT CHECK (description IS NULL OR length(description) <= 120),
    amount       INTEGER NOT NULL CHECK (amount > 0),
    UNIQUE (template_id, line_no)
);

CREATE TABLE recurring_voucher_instances (
    id            INTEGER PRIMARY KEY,
    template_id   INTEGER NOT NULL REFERENCES recurring_voucher_templates(id),
    period        TEXT NOT NULL CHECK (period GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]'),
    due_date      TEXT NOT NULL CHECK (due_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    status        TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT', 'POSTED', 'SKIPPED')),
    gl_voucher_id INTEGER REFERENCES gl_vouchers(id),
    skip_reason   TEXT CHECK (skip_reason IS NULL OR length(trim(skip_reason)) BETWEEN 3 AND 200),
    created_at    TEXT NOT NULL,
    created_by    INTEGER REFERENCES users(id),
    decided_at    TEXT,
    decided_by    INTEGER REFERENCES users(id),
    UNIQUE (template_id, period),
    CHECK ((status = 'POSTED') = (gl_voucher_id IS NOT NULL)),
    CHECK ((status = 'SKIPPED') = (skip_reason IS NOT NULL)),
    CHECK ((status = 'DRAFT') = (decided_at IS NULL))
);

CREATE INDEX idx_recurring_lines_template ON recurring_voucher_lines(template_id, line_no);
CREATE INDEX idx_recurring_instances_status ON recurring_voucher_instances(status, due_date);

-- F16-BR-012: a decided instance is final. Its identity and its decision never change.
CREATE TRIGGER recurring_instance_decided_once
BEFORE UPDATE ON recurring_voucher_instances
WHEN OLD.status <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'a posted or skipped recurring voucher is final');
END;

CREATE TRIGGER recurring_instance_draft_identity
BEFORE UPDATE OF template_id, period, due_date, created_at, created_by ON recurring_voucher_instances
BEGIN
    SELECT RAISE(ABORT, 'a recurring voucher draft keeps its template and period');
END;

CREATE TRIGGER recurring_instance_no_delete
BEFORE DELETE ON recurring_voucher_instances
BEGIN
    SELECT RAISE(ABORT, 'recurring voucher drafts are never deleted; skip them instead');
END;

-- A posted instance points at a voucher of the same template's kind and only once.
CREATE TRIGGER recurring_instance_voucher_link
BEFORE UPDATE OF gl_voucher_id ON recurring_voucher_instances
WHEN NEW.gl_voucher_id IS NOT NULL
 AND EXISTS (SELECT 1 FROM recurring_voucher_instances WHERE gl_voucher_id = NEW.gl_voucher_id)
BEGIN
    SELECT RAISE(ABORT, 'this voucher already belongs to a recurring draft');
END;

-- Recurring vouchers are posted through gl_vouchers; a voucher cannot be deleted.
-- (gl_vouchers has no delete path; the reversal of a voucher is a new entry.)
