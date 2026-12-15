-- 0017_gl_core: general ledger core (F16 §8; backend plan §9 slice 9, D-2).
--
-- Chart of accounts, fiscal years and monthly periods, append-only journal
-- entries and lines, the posting map, bank and cash accounts, manual vouchers
-- (PV / RV / TR), and the bank reconciliation tables.
--
-- Money is INTEGER cents and every amount is non-negative (CLAUDE.md rule 4).
-- A journal line has exactly one non-zero side. The balance rule (Σ debit = Σ
-- credit per entry, F16-BR-001) cannot be a row-level CHECK in SQLite, because
-- lines arrive one at a time inside the posting transaction. The posting code
-- checks it before the first insert, and integrity check IC-5 checks it after
-- every posting test.
--
-- Triggers make history append-only (F16-BR-003): entries and lines are never
-- deleted, an entry may only move POSTED -> REVERSED, and a line may only gain a
-- bank reconciliation link or a cleared date. Entries are written only into an
-- OPEN period whose dates contain the business date (F16-FR-011 backstop).
--
-- Seed data (idempotent by construction: a migration runs once): the default
-- chart of accounts from F16 §4 (editable afterwards), the cash accounts for the
-- counter and petty cash, a default posting map, and the JE- number series.
-- Bank accounts are not seeded; each one gets its own GL account
-- in the 1100–1199 range when it is created.
--
-- The grn_extra_costs table is rebuilt so that gl_account_id gets its foreign
-- key (plan §3.3). Its guard triggers and index are recreated afterwards.

-- ── Chart of accounts (F16-FR-001) ──────────────────────────────────────────

CREATE TABLE gl_accounts (
    id            INTEGER PRIMARY KEY,
    code          TEXT NOT NULL UNIQUE
                  CHECK (length(code) BETWEEN 4 AND 6 AND code NOT GLOB '*[^0-9]*'),
    name          TEXT NOT NULL CHECK (length(trim(name)) > 0),
    type          TEXT NOT NULL CHECK (type IN ('ASSET', 'LIABILITY', 'EQUITY', 'INCOME', 'EXPENSE')),
    sub_type      TEXT NOT NULL CHECK (length(sub_type) BETWEEN 1 AND 40),
    parent_id     INTEGER REFERENCES gl_accounts(id),
    is_control    INTEGER NOT NULL DEFAULT 0 CHECK (is_control IN (0, 1)),
    control_kind  TEXT CHECK (control_kind IN ('AR', 'AP', 'INVENTORY', 'COMMISSION', 'TAX')),
    is_cash       INTEGER NOT NULL DEFAULT 0 CHECK (is_cash IN (0, 1)),
    is_bank       INTEGER NOT NULL DEFAULT 0 CHECK (is_bank IN (0, 1)),
    allow_manual  INTEGER NOT NULL DEFAULT 1 CHECK (allow_manual IN (0, 1)),
    is_active     INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at    TEXT NOT NULL,
    created_by    INTEGER NOT NULL REFERENCES users(id),
    updated_at    TEXT,
    updated_by    INTEGER REFERENCES users(id),
    row_version   INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    CHECK ((is_control = 0 AND control_kind IS NULL) OR (is_control = 1 AND control_kind IS NOT NULL)),
    CHECK (NOT (is_cash = 1 AND is_bank = 1)),
    CHECK (parent_id IS NULL OR parent_id <> id)
);

-- ── Cash and bank accounts (F16-FR-003) ─────────────────────────────────────

CREATE TABLE cash_accounts (
    id            INTEGER PRIMARY KEY,
    name          TEXT NOT NULL CHECK (length(trim(name)) > 0),
    gl_account_id INTEGER NOT NULL UNIQUE REFERENCES gl_accounts(id),
    is_active     INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at    TEXT NOT NULL,
    created_by    INTEGER NOT NULL REFERENCES users(id),
    updated_at    TEXT,
    updated_by    INTEGER REFERENCES users(id),
    row_version   INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1)
);

CREATE TABLE bank_accounts (
    id              INTEGER PRIMARY KEY,
    name            TEXT NOT NULL CHECK (length(trim(name)) > 0),
    bank_id         INTEGER REFERENCES banks(id),
    branch          TEXT,
    account_no      TEXT NOT NULL CHECK (length(trim(account_no)) > 0),
    gl_account_id   INTEGER NOT NULL UNIQUE REFERENCES gl_accounts(id),
    next_cheque_no  INTEGER CHECK (next_cheque_no IS NULL OR next_cheque_no >= 1),
    is_active       INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at      TEXT NOT NULL,
    created_by      INTEGER NOT NULL REFERENCES users(id),
    updated_at      TEXT,
    updated_by      INTEGER REFERENCES users(id),
    row_version     INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    UNIQUE (bank_id, account_no)
);

-- ── Bank reconciliation (F16-FR-032); the workflow arrives in a later slice ──

CREATE TABLE bank_reconciliations (
    id                INTEGER PRIMARY KEY,
    bank_account_id   INTEGER NOT NULL REFERENCES bank_accounts(id),
    statement_date    TEXT NOT NULL
                      CHECK (statement_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    statement_balance INTEGER NOT NULL,
    book_balance      INTEGER NOT NULL,
    status            TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT', 'FINISHED')),
    created_at        TEXT NOT NULL,
    created_by        INTEGER NOT NULL REFERENCES users(id)
);

-- ── Fiscal years and monthly periods (F16-FR-040, F16-FR-041) ───────────────

CREATE TABLE fiscal_years (
    id           INTEGER PRIMARY KEY,
    name         TEXT NOT NULL UNIQUE CHECK (length(trim(name)) > 0),
    start_date   TEXT NOT NULL
                 CHECK (start_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    end_date     TEXT NOT NULL
                 CHECK (end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    status       TEXT NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'CLOSED', 'LOCKED')),
    created_at   TEXT NOT NULL,
    created_by   INTEGER NOT NULL REFERENCES users(id),
    updated_at   TEXT,
    updated_by   INTEGER REFERENCES users(id),
    row_version  INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    UNIQUE (start_date),
    CHECK (end_date >= start_date)
);

CREATE TABLE gl_periods (
    id             INTEGER PRIMARY KEY,
    fiscal_year_id INTEGER NOT NULL REFERENCES fiscal_years(id),
    period_no      INTEGER NOT NULL CHECK (period_no BETWEEN 1 AND 12),
    start_date     TEXT NOT NULL
                   CHECK (start_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    end_date       TEXT NOT NULL
                   CHECK (end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    status         TEXT NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'CLOSED')),
    closed_by      INTEGER REFERENCES users(id),
    closed_at      TEXT,
    reopened_by    INTEGER REFERENCES users(id),
    reopened_at    TEXT,
    reopen_reason  TEXT,
    created_at     TEXT NOT NULL,
    created_by     INTEGER NOT NULL REFERENCES users(id),
    updated_at     TEXT,
    updated_by     INTEGER REFERENCES users(id),
    row_version    INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    UNIQUE (fiscal_year_id, period_no),
    UNIQUE (start_date),
    CHECK (end_date >= start_date),
    CHECK (status = 'OPEN' OR closed_at IS NOT NULL)
);

-- ── Journal entries and lines (F16 §8, F16-BR-001 / -003 / -005) ────────────

CREATE TABLE journal_entries (
    id              INTEGER PRIMARY KEY,
    number          TEXT NOT NULL UNIQUE
                    CHECK (number GLOB 'JE-[0-9]*' OR number GLOB 'JV-[0-9]*'),
    business_date   TEXT NOT NULL
                    CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    period_id       INTEGER NOT NULL REFERENCES gl_periods(id),
    source_type     TEXT NOT NULL CHECK (length(source_type) BETWEEN 1 AND 30),
    source_id       INTEGER,
    narration       TEXT NOT NULL CHECK (length(trim(narration)) > 0),
    status          TEXT NOT NULL DEFAULT 'POSTED' CHECK (status IN ('POSTED', 'REVERSED')),
    reversal_of_id  INTEGER REFERENCES journal_entries(id),
    created_by      INTEGER NOT NULL REFERENCES users(id),
    created_at      TEXT NOT NULL,
    CHECK (reversal_of_id IS NULL OR reversal_of_id <> id)
);

CREATE TABLE journal_lines (
    id                     INTEGER PRIMARY KEY,
    entry_id               INTEGER NOT NULL REFERENCES journal_entries(id),
    line_no                INTEGER NOT NULL CHECK (line_no >= 1),
    account_id             INTEGER NOT NULL REFERENCES gl_accounts(id),
    debit                  INTEGER NOT NULL DEFAULT 0 CHECK (debit >= 0),
    credit                 INTEGER NOT NULL DEFAULT 0 CHECK (credit >= 0),
    description            TEXT,
    party_type             TEXT CHECK (party_type IN ('CUSTOMER', 'SUPPLIER', 'MECHANIC')),
    party_id               INTEGER,
    bank_reconciliation_id INTEGER REFERENCES bank_reconciliations(id),
    cleared_date           TEXT
                           CHECK (cleared_date IS NULL
                                  OR cleared_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    UNIQUE (entry_id, line_no),
    CHECK ((debit > 0 AND credit = 0) OR (debit = 0 AND credit > 0)),
    CHECK ((party_type IS NULL) = (party_id IS NULL))
);

CREATE TABLE bank_reconciliation_items (
    reconciliation_id INTEGER NOT NULL REFERENCES bank_reconciliations(id),
    journal_line_id   INTEGER NOT NULL REFERENCES journal_lines(id),
    cleared           INTEGER NOT NULL DEFAULT 0 CHECK (cleared IN (0, 1)),
    PRIMARY KEY (reconciliation_id, journal_line_id)
);

-- ── Posting map (F16-FR-002) ────────────────────────────────────────────────

CREATE TABLE posting_map (
    id          INTEGER PRIMARY KEY,
    event_key   TEXT NOT NULL CHECK (length(event_key) BETWEEN 1 AND 60),
    qualifier   TEXT CHECK (qualifier IS NULL OR length(qualifier) BETWEEN 1 AND 40),
    account_id  INTEGER NOT NULL REFERENCES gl_accounts(id),
    updated_at  TEXT NOT NULL,
    updated_by  INTEGER NOT NULL REFERENCES users(id)
);

-- One mapping per (key, qualifier); an unqualified mapping has qualifier ''.
CREATE UNIQUE INDEX idx_posting_map_key ON posting_map(event_key, IFNULL(qualifier, ''));

-- ── Manual vouchers (F16-FR-020..022) ───────────────────────────────────────

CREATE TABLE gl_vouchers (
    id                 INTEGER PRIMARY KEY,
    number             TEXT NOT NULL UNIQUE
                       CHECK (number GLOB 'PV-[0-9]*' OR number GLOB 'RV-[0-9]*' OR number GLOB 'DEP-[0-9]*'),
    kind               TEXT NOT NULL CHECK (kind IN ('PAYMENT', 'RECEIPT', 'TRANSFER')),
    method             TEXT CHECK (method IN ('CASH', 'CHEQUE', 'BANK_TRANSFER')),
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    cash_account_id    INTEGER REFERENCES cash_accounts(id),
    bank_account_id    INTEGER REFERENCES bank_accounts(id),
    to_cash_account_id INTEGER REFERENCES cash_accounts(id),
    to_bank_account_id INTEGER REFERENCES bank_accounts(id),
    cheque_no          TEXT CHECK (cheque_no IS NULL OR length(cheque_no) BETWEEN 1 AND 20),
    payee              TEXT,
    narration          TEXT NOT NULL CHECK (length(trim(narration)) > 0),
    total              INTEGER NOT NULL CHECK (total > 0),
    status             TEXT NOT NULL DEFAULT 'POSTED' CHECK (status IN ('POSTED', 'REVERSED')),
    journal_entry_id   INTEGER UNIQUE REFERENCES journal_entries(id),
    created_at         TEXT NOT NULL,
    created_by         INTEGER NOT NULL REFERENCES users(id),
    CHECK (
        (kind = 'PAYMENT' AND method IN ('CASH', 'CHEQUE', 'BANK_TRANSFER')
            AND to_cash_account_id IS NULL AND to_bank_account_id IS NULL
            AND (cash_account_id IS NULL) <> (bank_account_id IS NULL)
            AND (method = 'CASH') = (cash_account_id IS NOT NULL))
        OR
        (kind = 'RECEIPT' AND method IN ('CASH', 'BANK_TRANSFER')
            AND to_cash_account_id IS NULL AND to_bank_account_id IS NULL
            AND (cash_account_id IS NULL) <> (bank_account_id IS NULL)
            AND (method = 'CASH') = (cash_account_id IS NOT NULL))
        OR
        (kind = 'TRANSFER' AND method IS NULL AND cheque_no IS NULL
            AND (cash_account_id IS NULL) <> (bank_account_id IS NULL)
            AND (to_cash_account_id IS NULL) <> (to_bank_account_id IS NULL))
    ),
    CHECK (cheque_no IS NULL OR (kind = 'PAYMENT' AND method = 'CHEQUE'))
);

CREATE TABLE gl_voucher_lines (
    voucher_id   INTEGER NOT NULL REFERENCES gl_vouchers(id),
    line_no      INTEGER NOT NULL CHECK (line_no >= 1),
    account_id   INTEGER NOT NULL REFERENCES gl_accounts(id),
    description  TEXT,
    amount       INTEGER NOT NULL CHECK (amount > 0),
    PRIMARY KEY (voucher_id, line_no)
);

-- ── Indexes ─────────────────────────────────────────────────────────────────

-- F16-BR-003: one reversal per entry.
CREATE UNIQUE INDEX idx_journal_entries_one_reversal
    ON journal_entries(reversal_of_id) WHERE reversal_of_id IS NOT NULL;
CREATE INDEX idx_journal_entries_date ON journal_entries(business_date, id);
CREATE INDEX idx_journal_entries_source ON journal_entries(source_type, source_id);
CREATE INDEX idx_journal_entries_period ON journal_entries(period_id);
CREATE INDEX idx_journal_lines_account ON journal_lines(account_id, entry_id);
CREATE INDEX idx_journal_lines_recon ON journal_lines(bank_reconciliation_id);
CREATE INDEX idx_gl_periods_dates ON gl_periods(start_date, end_date);
CREATE INDEX idx_gl_vouchers_date ON gl_vouchers(business_date, id);

-- ── Append-only guards (F16-BR-003, F16-FR-011 backstop) ────────────────────

-- Accounts: code and type are frozen once postings exist, and an account with
-- postings cannot be deleted (F16-FR-001).
CREATE TRIGGER gl_accounts_no_delete_with_postings BEFORE DELETE ON gl_accounts
WHEN EXISTS (SELECT 1 FROM journal_lines WHERE account_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'gl_accounts: an account with postings cannot be deleted');
END;

CREATE TRIGGER gl_accounts_frozen_when_posted BEFORE UPDATE OF code, type ON gl_accounts
WHEN (NEW.code IS NOT OLD.code OR NEW.type IS NOT OLD.type)
 AND EXISTS (SELECT 1 FROM journal_lines WHERE account_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'gl_accounts: code and type are frozen once the account has postings');
END;

CREATE TRIGGER gl_periods_no_delete BEFORE DELETE ON gl_periods
BEGIN
    SELECT RAISE(ABORT, 'gl_periods cannot be deleted');
END;

CREATE TRIGGER fiscal_years_no_delete BEFORE DELETE ON fiscal_years
BEGIN
    SELECT RAISE(ABORT, 'fiscal_years cannot be deleted');
END;

-- Entries: never deleted; the only change is POSTED -> REVERSED.
CREATE TRIGGER journal_entries_insert_guard BEFORE INSERT ON journal_entries
WHEN NEW.status <> 'POSTED'
  OR (SELECT status FROM gl_periods WHERE id = NEW.period_id) IS NOT 'OPEN'
  OR NEW.business_date < (SELECT start_date FROM gl_periods WHERE id = NEW.period_id)
  OR NEW.business_date > (SELECT end_date FROM gl_periods WHERE id = NEW.period_id)
BEGIN
    SELECT RAISE(ABORT, 'journal_entries: entries are posted only into an open period, dated inside it');
END;

CREATE TRIGGER journal_entries_no_delete BEFORE DELETE ON journal_entries
BEGIN
    SELECT RAISE(ABORT, 'journal_entries is append-only');
END;

CREATE TRIGGER journal_entries_limited_update BEFORE UPDATE ON journal_entries
WHEN OLD.status <> 'POSTED' OR NEW.status <> 'REVERSED'
  OR NEW.id IS NOT OLD.id
  OR NEW.number IS NOT OLD.number
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.period_id IS NOT OLD.period_id
  OR NEW.source_type IS NOT OLD.source_type
  OR NEW.source_id IS NOT OLD.source_id
  OR NEW.narration IS NOT OLD.narration
  OR NEW.reversal_of_id IS NOT OLD.reversal_of_id
  OR NEW.created_by IS NOT OLD.created_by
  OR NEW.created_at IS NOT OLD.created_at
BEGIN
    SELECT RAISE(ABORT, 'journal_entries are immutable; only POSTED -> REVERSED is allowed');
END;

-- Lines: never deleted; the reconciliation link and cleared date may change.
-- A line may only be added to a POSTED entry of an OPEN period.
CREATE TRIGGER journal_lines_insert_guard BEFORE INSERT ON journal_lines
WHEN (SELECT e.status FROM journal_entries e WHERE e.id = NEW.entry_id) IS NOT 'POSTED'
  OR (SELECT p.status FROM journal_entries e JOIN gl_periods p ON p.id = e.period_id
      WHERE e.id = NEW.entry_id) IS NOT 'OPEN'
BEGIN
    SELECT RAISE(ABORT, 'journal_lines: lines are posted only to a POSTED entry in an open period');
END;

CREATE TRIGGER journal_lines_no_delete BEFORE DELETE ON journal_lines
BEGIN
    SELECT RAISE(ABORT, 'journal_lines is append-only');
END;

CREATE TRIGGER journal_lines_limited_update BEFORE UPDATE ON journal_lines
WHEN NEW.id IS NOT OLD.id
  OR NEW.entry_id IS NOT OLD.entry_id
  OR NEW.line_no IS NOT OLD.line_no
  OR NEW.account_id IS NOT OLD.account_id
  OR NEW.debit IS NOT OLD.debit
  OR NEW.credit IS NOT OLD.credit
  OR NEW.description IS NOT OLD.description
  OR NEW.party_type IS NOT OLD.party_type
  OR NEW.party_id IS NOT OLD.party_id
BEGIN
    SELECT RAISE(ABORT, 'journal_lines: only the reconciliation columns may change');
END;

CREATE TRIGGER bank_reconciliation_items_no_delete BEFORE DELETE ON bank_reconciliation_items
BEGIN
    SELECT RAISE(ABORT, 'bank_reconciliation_items cannot be deleted');
END;

-- Vouchers: header fixed except the one-time link to the entry and the
-- POSTED -> REVERSED status change. Lines are append-only.
CREATE TRIGGER gl_vouchers_no_delete BEFORE DELETE ON gl_vouchers
BEGIN
    SELECT RAISE(ABORT, 'gl_vouchers is append-only');
END;

CREATE TRIGGER gl_vouchers_limited_update BEFORE UPDATE ON gl_vouchers
WHEN NEW.id IS NOT OLD.id
  OR NEW.number IS NOT OLD.number
  OR NEW.kind IS NOT OLD.kind
  OR NEW.method IS NOT OLD.method
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.cash_account_id IS NOT OLD.cash_account_id
  OR NEW.bank_account_id IS NOT OLD.bank_account_id
  OR NEW.to_cash_account_id IS NOT OLD.to_cash_account_id
  OR NEW.to_bank_account_id IS NOT OLD.to_bank_account_id
  OR NEW.cheque_no IS NOT OLD.cheque_no
  OR NEW.payee IS NOT OLD.payee
  OR NEW.narration IS NOT OLD.narration
  OR NEW.total IS NOT OLD.total
  OR NEW.created_at IS NOT OLD.created_at
  OR NEW.created_by IS NOT OLD.created_by
  OR (OLD.journal_entry_id IS NOT NULL AND NEW.journal_entry_id IS NOT OLD.journal_entry_id)
  OR (NEW.status IS NOT OLD.status AND NOT (OLD.status = 'POSTED' AND NEW.status = 'REVERSED'))
BEGIN
    SELECT RAISE(ABORT, 'gl_vouchers: only the entry link and POSTED -> REVERSED may change');
END;

CREATE TRIGGER gl_voucher_lines_no_update BEFORE UPDATE ON gl_voucher_lines
BEGIN
    SELECT RAISE(ABORT, 'gl_voucher_lines is append-only');
END;

CREATE TRIGGER gl_voucher_lines_no_delete BEFORE DELETE ON gl_voucher_lines
BEGIN
    SELECT RAISE(ABORT, 'gl_voucher_lines is append-only');
END;

-- ── grn_extra_costs: add the gl_accounts foreign key (plan §3.3) ────────────

CREATE TABLE grn_extra_costs_rebuilt (
    id                INTEGER PRIMARY KEY,
    grn_id            INTEGER NOT NULL REFERENCES grns(id),
    description       TEXT NOT NULL,
    amount            INTEGER NOT NULL,
    payable_to        TEXT NOT NULL CHECK (payable_to IN ('SUPPLIER', 'OTHER', 'CASH')),
    payee_supplier_id INTEGER REFERENCES suppliers(id),
    gl_account_id     INTEGER REFERENCES gl_accounts(id)
);

INSERT INTO grn_extra_costs_rebuilt
    (id, grn_id, description, amount, payable_to, payee_supplier_id, gl_account_id)
SELECT id, grn_id, description, amount, payable_to, payee_supplier_id, gl_account_id
FROM grn_extra_costs;

-- Dropping the old table also drops its index and guard triggers, which are
-- recreated below (0013 guards, 0014 index).
DROP TABLE grn_extra_costs;
ALTER TABLE grn_extra_costs_rebuilt RENAME TO grn_extra_costs;

CREATE INDEX idx_grn_extra_costs_grn ON grn_extra_costs(grn_id);

CREATE TRIGGER grn_extra_costs_insert_guard BEFORE INSERT ON grn_extra_costs
WHEN (SELECT status FROM grns WHERE id = NEW.grn_id) IS NOT 'DRAFT'
  OR EXISTS (SELECT 1 FROM grn_extra_costs c
             JOIN grns g ON g.id = c.grn_id
             WHERE c.id = NEW.id AND g.status <> 'DRAFT')
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs: extra costs may only be added to a DRAFT GRN');
END;

CREATE TRIGGER grn_extra_costs_update_guard BEFORE UPDATE ON grn_extra_costs
WHEN (SELECT status FROM grns WHERE id = OLD.grn_id) IS NOT 'DRAFT'
  OR (SELECT status FROM grns WHERE id = NEW.grn_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs: extra costs of a posted GRN are immutable');
END;

CREATE TRIGGER grn_extra_costs_delete_guard BEFORE DELETE ON grn_extra_costs
WHEN (SELECT status FROM grns WHERE id = OLD.grn_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs: extra costs of a posted GRN are immutable');
END;

-- ── Permissions (users-and-roles §2, F01-BR-005) ────────────────────────────
-- gl.view: trial balance, ledgers, day book, periods (Owner, Accountant).
-- gl.accounts.manage: chart, posting map, bank and cash accounts, fiscal year
--   set-up (Owner only).
-- gl.period.reopen: re-open a closed period (Owner only).

INSERT INTO role_permissions (role_id, permission)
SELECT id, 'gl.view' FROM roles WHERE code IN ('OWNER', 'ACCOUNTANT');
INSERT INTO role_permissions (role_id, permission)
SELECT id, 'gl.accounts.manage' FROM roles WHERE code = 'OWNER';
INSERT INTO role_permissions (role_id, permission)
SELECT id, 'gl.period.reopen' FROM roles WHERE code = 'OWNER';

-- ── Number series (data-conventions §3) ────────────────────────────────────
-- PV-, RV-, JV- and DEP- already exist (0002). Transfer vouchers (cash <-> bank)
-- use DEP- ("bank deposit / transfer"); no new voucher series is introduced.
-- JE- (automatic journal entries) is new.

INSERT INTO number_series (code, prefix, next_number, padding, reset_policy)
VALUES ('JE', 'JE-', 1, 6, 'NEVER');

-- ── Seed: cash accounts (F16 §4 cash account rows) ──────────────────────────

INSERT INTO gl_accounts
    (code, name, type, sub_type, is_control, is_cash, allow_manual, created_at, created_by)
VALUES
    ('1000', 'Cash in hand – Counter', 'ASSET', 'CASH', 0, 1, 1, '2000-01-01T00:00:00Z', 1),
    ('1010', 'Petty cash',             'ASSET', 'CASH', 0, 1, 1, '2000-01-01T00:00:00Z', 1);

INSERT INTO cash_accounts (name, gl_account_id, created_at, created_by)
SELECT 'Counter', id, '2000-01-01T00:00:00Z', 1 FROM gl_accounts WHERE code = '1000'
UNION ALL
SELECT 'Petty cash', id, '2000-01-01T00:00:00Z', 1 FROM gl_accounts WHERE code = '1010';

-- ── Seed: default chart of accounts (F16 §4; editable, owner may change) ────
-- Control accounts (F16-BR-002): AR 1200, Inventory 1300, Tax 1400 and 2100,
-- AP 2000, Commission 2200. The 1100 family is created per bank account.

INSERT INTO gl_accounts
    (code, name, type, sub_type, is_control, control_kind, allow_manual, created_at, created_by)
VALUES
    ('1020', 'Cheques in hand',                    'ASSET',     'CURRENT_ASSET',      0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('1040', 'Card / transfer clearing',           'ASSET',     'CURRENT_ASSET',      0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('1200', 'Accounts receivable (control)',      'ASSET',     'RECEIVABLE',         1, 'AR',        0, '2000-01-01T00:00:00Z', 1),
    ('1300', 'Inventory (control)',                'ASSET',     'INVENTORY',          1, 'INVENTORY', 0, '2000-01-01T00:00:00Z', 1),
    ('1400', 'Input tax recoverable',              'ASSET',     'CURRENT_ASSET',      1, 'TAX',       0, '2000-01-01T00:00:00Z', 1),
    ('1500', 'Furniture & equipment',              'ASSET',     'FIXED_ASSET',        0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('1510', 'Accumulated depreciation',           'ASSET',     'CONTRA_ASSET',       0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('2000', 'Accounts payable (control)',         'LIABILITY', 'PAYABLE',            1, 'AP',        0, '2000-01-01T00:00:00Z', 1),
    ('2100', 'Tax payable',                        'LIABILITY', 'TAX',                1, 'TAX',       0, '2000-01-01T00:00:00Z', 1),
    ('2200', 'Commission payable',                 'LIABILITY', 'COMMISSION',         1, 'COMMISSION', 0, '2000-01-01T00:00:00Z', 1),
    ('2300', 'Customer advances',                  'LIABILITY', 'CUSTOMER_ADVANCE',   0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('2400', 'Accrued expenses',                   'LIABILITY', 'OTHER_LIABILITY',    0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('3000', 'Capital',                            'EQUITY',    'CAPITAL',            0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('3100', 'Drawings',                           'EQUITY',    'DRAWINGS',           0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('3200', 'Retained earnings',                  'EQUITY',    'RETAINED',           0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('3900', 'Opening balance equity',             'EQUITY',    'OPENING',            0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('4000', 'Sales – spare parts',                'INCOME',    'REVENUE',            0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('4010', 'Sales – lubricants',                 'INCOME',    'REVENUE',            0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('4100', 'Sales returns',                      'INCOME',    'REVENUE',            0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('4200', 'Service & other sales',              'INCOME',    'REVENUE',            0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('4300', 'Discount received',                  'INCOME',    'OTHER_INCOME',       0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('4400', 'Stock gain',                         'INCOME',    'OTHER_INCOME',       0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('4900', 'Other income',                       'INCOME',    'OTHER_INCOME',       0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('5000', 'Cost of sales',                      'EXPENSE',   'COST_OF_SALES',      0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('5010', 'Purchase price variance',            'EXPENSE',   'COST_OF_SALES',      0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('5100', 'Discount allowed',                   'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('5200', 'Stock write-off',                    'EXPENSE',   'COST_OF_SALES',      0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('5300', 'Commission',                         'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6000', 'Salaries & wages',                   'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6100', 'Rent',                               'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6200', 'Electricity & water',                'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6300', 'Telephone & internet',               'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6400', 'Transport & freight',                'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6500', 'Bank charges',                       'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6600', 'Repairs & maintenance',              'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6700', 'Bad debts',                          'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6800', 'Depreciation',                       'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6900', 'Cash over / short',                  'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6950', 'Rounding',                           'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1),
    ('6990', 'Sundry expenses',                    'EXPENSE',   'OPERATING_EXPENSE',  0, NULL,        1, '2000-01-01T00:00:00Z', 1);

-- ── Seed: default posting map (F16-FR-002; editable) ────────────────────────
-- Keys whose account depends on a bank account (SALE.TENDER.BANK, RECEIPT.BANK)
-- are left unmapped on purpose: go-live stays blocked until the owner maps them
-- (posting_map_validate reports them).

INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
SELECT m.k, NULL, a.id, '2000-01-01T00:00:00Z', 1
FROM (
    SELECT 'SALE.REVENUE' AS k, '4000' AS code
    UNION ALL SELECT 'SALE.RETURN', '4100'
    UNION ALL SELECT 'SALE.COST', '5000'
    UNION ALL SELECT 'SALE.INVENTORY', '1300'
    UNION ALL SELECT 'SALE.TENDER.CASH', '1000'
    UNION ALL SELECT 'SALE.TENDER.CHEQUE', '1020'
    UNION ALL SELECT 'SALE.TENDER.CARD', '1040'
    UNION ALL SELECT 'SALE.TENDER.ON_ACCOUNT', '1200'
    UNION ALL SELECT 'SALE.ROUNDING', '6950'
    UNION ALL SELECT 'SALE.CASH_OVER_SHORT', '6900'
    UNION ALL SELECT 'GRN.INVENTORY', '1300'
    UNION ALL SELECT 'GRN.PAYABLE', '2000'
    UNION ALL SELECT 'GRN.PPV', '5010'
    UNION ALL SELECT 'GRN.EXTRA_COST', '1300'
    UNION ALL SELECT 'STOCK.ADJUST.LOSS', '5200'
    UNION ALL SELECT 'STOCK.ADJUST.GAIN', '4400'
    UNION ALL SELECT 'COMMISSION.EXPENSE', '5300'
    UNION ALL SELECT 'COMMISSION.PAYABLE', '2200'
    UNION ALL SELECT 'RECEIPT.CASH', '1000'
    UNION ALL SELECT 'RECEIPT.CHEQUE', '1020'
    UNION ALL SELECT 'RECEIPT.AR', '1200'
    UNION ALL SELECT 'RECEIPT.ADVANCE', '2300'
    UNION ALL SELECT 'PAYMENT.SUPPLIER', '2000'
    UNION ALL SELECT 'DISCOUNT.ALLOWED', '5100'
    UNION ALL SELECT 'DISCOUNT.RECEIVED', '4300'
    UNION ALL SELECT 'BANK.CHARGES', '6500'
    UNION ALL SELECT 'BAD_DEBT', '6700'
    UNION ALL SELECT 'TAX.OUTPUT', '2100'
    UNION ALL SELECT 'TAX.INPUT', '1400'
) AS m
JOIN gl_accounts a ON a.code = m.code;

