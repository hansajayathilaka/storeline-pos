-- 0027_tax: F17 tax engine (built, off by default; `tax.enabled` = off).
--
-- Tax codes and their rates (rates are effective-dated, F17-FR-008), per-document
-- tax lines (F17 §6) that feed the tax reports, party tax status (F17-FR-004),
-- tax amounts on the GRN and sales-return lines, and the immutability of tax
-- history. Settings (`tax.enabled`, `tax.price_basis`, `tax.invoice_mode`,
-- `tax.effective_from`) live in the code catalogue (D-4), not here.
-- The TAX- number series (F02) and the TAX.OUTPUT / TAX.INPUT posting keys (F16)
-- already exist from 0002 / 0017.

CREATE TABLE tax_codes (
    id                INTEGER PRIMARY KEY,
    code              TEXT NOT NULL UNIQUE
                      CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 10),
    name              TEXT NOT NULL CHECK (length(trim(name)) > 0),
    kind              TEXT NOT NULL
                      CHECK (kind IN ('STANDARD', 'ZERO_RATED', 'EXEMPT', 'OUT_OF_SCOPE')),
    -- Output tax (sales) and input tax (purchases) accounts (F16 control kind TAX).
    output_account_id INTEGER REFERENCES gl_accounts(id),
    input_account_id  INTEGER REFERENCES gl_accounts(id),
    -- Input tax on purchases with this code is claimable; otherwise it is a cost.
    recoverable       INTEGER NOT NULL DEFAULT 1 CHECK (recoverable IN (0, 1)),
    is_active         INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at        TEXT NOT NULL,
    created_by        INTEGER REFERENCES users(id),
    updated_at        TEXT,
    updated_by        INTEGER REFERENCES users(id),
    row_version       INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1)
);

-- Rate rows are append-only: a change is a new row with a later effective date.
-- A document uses the latest row whose effective_from is on or before its date.
CREATE TABLE tax_rates (
    id             INTEGER PRIMARY KEY,
    tax_code_id    INTEGER NOT NULL REFERENCES tax_codes(id),
    effective_from TEXT NOT NULL
                   CHECK (effective_from GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    rate_bp        INTEGER NOT NULL CHECK (rate_bp BETWEEN 0 AND 10000),
    created_at     TEXT NOT NULL,
    created_by     INTEGER REFERENCES users(id),
    UNIQUE (tax_code_id, effective_from)
);

-- Tax per document and code (F17 §6). Reversals are new rows with negative
-- amounts (SALE_RETURN, SALE_VOID, PURCHASE_RETURN, GRN_REVERSAL); nothing is
-- ever updated or deleted.
CREATE TABLE document_tax_lines (
    id              INTEGER PRIMARY KEY,
    doc_type        TEXT NOT NULL CHECK (doc_type IN
                    ('SALE', 'SALE_RETURN', 'SALE_VOID', 'GRN', 'GRN_REVERSAL', 'PURCHASE_RETURN')),
    doc_id          INTEGER NOT NULL,
    doc_line_id     INTEGER,
    direction       TEXT NOT NULL CHECK (direction IN ('OUTPUT', 'INPUT')),
    tax_code_id     INTEGER NOT NULL REFERENCES tax_codes(id),
    business_date   TEXT NOT NULL
                    CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    rate_bp         INTEGER NOT NULL CHECK (rate_bp BETWEEN 0 AND 10000),
    recoverable     INTEGER NOT NULL DEFAULT 1 CHECK (recoverable IN (0, 1)),
    -- The price basis of the document (F17-BR-003): a return follows its sale's basis.
    price_basis     TEXT NOT NULL DEFAULT 'INCLUSIVE' CHECK (price_basis IN ('INCLUSIVE', 'EXCLUSIVE')),
    taxable_amount  INTEGER NOT NULL,
    tax_amount      INTEGER NOT NULL,
    created_at      TEXT NOT NULL,
    CHECK ((direction = 'OUTPUT') = (doc_type IN ('SALE', 'SALE_RETURN', 'SALE_VOID')))
);

CREATE INDEX idx_document_tax_lines_doc ON document_tax_lines(doc_type, doc_id);
CREATE INDEX idx_document_tax_lines_period ON document_tax_lines(direction, business_date);
CREATE INDEX idx_document_tax_lines_code ON document_tax_lines(tax_code_id, business_date);

CREATE TRIGGER tax_rates_no_update BEFORE UPDATE ON tax_rates
BEGIN SELECT RAISE(ABORT, 'tax rates are append-only (F17-FR-008)'); END;
CREATE TRIGGER tax_rates_no_delete BEFORE DELETE ON tax_rates
BEGIN SELECT RAISE(ABORT, 'tax rates are append-only (F17-FR-008)'); END;
CREATE TRIGGER document_tax_lines_no_update BEFORE UPDATE ON document_tax_lines
BEGIN SELECT RAISE(ABORT, 'document tax lines are append-only (F17-BR-003)'); END;
CREATE TRIGGER document_tax_lines_no_delete BEFORE DELETE ON document_tax_lines
BEGIN SELECT RAISE(ABORT, 'document tax lines are append-only (F17-BR-003)'); END;

-- Party tax status (F17-FR-004).
ALTER TABLE customers ADD COLUMN tax_status TEXT NOT NULL DEFAULT 'UNREGISTERED'
    CHECK (tax_status IN ('REGISTERED', 'UNREGISTERED', 'EXEMPT'));
ALTER TABLE customers ADD COLUMN tax_no TEXT;
ALTER TABLE suppliers ADD COLUMN tax_status TEXT NOT NULL DEFAULT 'UNREGISTERED'
    CHECK (tax_status IN ('REGISTERED', 'UNREGISTERED', 'EXEMPT'));
ALTER TABLE suppliers ADD COLUMN tax_no TEXT;

-- Tax on the lines of goods-receipt, sales-return and purchase-return documents.
-- Sales invoice lines already carry tax_code_id / tax_amount (0009).
ALTER TABLE grn_lines ADD COLUMN tax_amount INTEGER NOT NULL DEFAULT 0 CHECK (tax_amount >= 0);
ALTER TABLE sales_return_lines ADD COLUMN tax_code_id INTEGER REFERENCES tax_codes(id);
ALTER TABLE sales_return_lines ADD COLUMN tax_amount INTEGER NOT NULL DEFAULT 0 CHECK (tax_amount >= 0);
ALTER TABLE purchase_return_lines ADD COLUMN tax_code_id INTEGER REFERENCES tax_codes(id);
ALTER TABLE purchase_return_lines ADD COLUMN tax_amount INTEGER NOT NULL DEFAULT 0 CHECK (tax_amount >= 0);

-- Seed codes (F17-FR-002). VAT's rate is entered at enablement, so it has no rate row yet.
-- ZERO is zero-rated at 0 %; EXEMPT and OUT_OF_SCOPE carry no tax.
INSERT INTO tax_codes (code, name, kind, output_account_id, input_account_id, recoverable,
                       created_at, created_by)
VALUES
    ('VAT', 'Standard VAT', 'STANDARD',
        (SELECT id FROM gl_accounts WHERE code = '2100'),
        (SELECT id FROM gl_accounts WHERE code = '1400'), 1, '2000-01-01T00:00:00Z', 1),
    ('ZERO', 'Zero-rated', 'ZERO_RATED', NULL, NULL, 1, '2000-01-01T00:00:00Z', 1),
    ('EXEMPT', 'Exempt', 'EXEMPT', NULL, NULL, 0, '2000-01-01T00:00:00Z', 1);

INSERT INTO tax_rates (tax_code_id, effective_from, rate_bp, created_at, created_by)
VALUES ((SELECT id FROM tax_codes WHERE code = 'ZERO'), '2000-01-01', 0, '2000-01-01T00:00:00Z', 1);
