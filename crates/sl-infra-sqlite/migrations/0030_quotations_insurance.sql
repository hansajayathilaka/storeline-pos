-- 0030_quotations_insurance: F08 quotations and proforma invoices, and F09 insurance
-- claim bills (UI wiring slice 6).
--
-- Neither document touches stock, receivables, the ledger or commission (F08-BR-001,
-- F09-FR-002). Both are numbered when issued from the QT-/PF- and INS- series that
-- migration 0002 seeds; a draft has no number.
--
-- Revisions (F08-FR-003, F09-FR-004): an edit to an issued document is a new row with
-- the same number and the next revision. The old row is kept and points at its
-- successor (`superseded_by`). At most one draft revision exists per number.
--
-- Status: DRAFT, ISSUED, CONVERTED (quotations), CANCELLED. EXPIRED is not stored: a
-- quotation that is ISSUED past its valid-until date is shown as expired (F08-AC-003).
--
-- Guards: an issued document and its lines are immutable except for the counters and
-- links below; status moves only along the allowed transitions; the conversion link
-- rows are removable only while the invoice they point at is still a draft.

------------------------------------------------------------------------------
-- Quotations (F08 §6)
------------------------------------------------------------------------------

CREATE TABLE quotations (
    id                  INTEGER PRIMARY KEY,
    number              TEXT,
    kind                TEXT NOT NULL CHECK (kind IN ('QUOTE', 'PROFORMA')),
    revision            INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
    status              TEXT NOT NULL CHECK (status IN ('DRAFT', 'ISSUED', 'CONVERTED', 'CANCELLED')),
    business_date       TEXT NOT NULL
                        CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    valid_until         TEXT NOT NULL
                        CHECK (valid_until GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    customer_id         INTEGER REFERENCES customers(id),
    customer_name       TEXT CHECK (customer_name IS NULL OR length(trim(customer_name)) BETWEEN 1 AND 120),
    customer_address    TEXT,
    customer_phone      TEXT,
    salesperson_user_id INTEGER NOT NULL REFERENCES users(id),
    mechanic_id         INTEGER REFERENCES mechanics(id),
    gross               INTEGER NOT NULL DEFAULT 0,
    discount            INTEGER NOT NULL DEFAULT 0 CHECK (discount >= 0),
    net_total           INTEGER NOT NULL DEFAULT 0 CHECK (net_total >= 0),
    notes               TEXT,
    superseded_by       INTEGER REFERENCES quotations(id),
    cancel_reason       TEXT,
    cancelled_at        TEXT,
    cancelled_by        INTEGER REFERENCES users(id),
    issued_at           TEXT,
    issued_by           INTEGER REFERENCES users(id),
    printed_count       INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    created_at          TEXT NOT NULL,
    created_by          INTEGER NOT NULL REFERENCES users(id),
    updated_at          TEXT,
    updated_by          INTEGER REFERENCES users(id),
    row_version         INTEGER NOT NULL DEFAULT 1,
    UNIQUE (number, revision),
    CHECK (status = 'DRAFT' OR number IS NOT NULL),
    CHECK (status <> 'CANCELLED' OR cancelled_at IS NOT NULL),
    CHECK (valid_until >= business_date)
);

-- One draft revision per issued number (a second edit waits for the first).
CREATE UNIQUE INDEX ux_quotations_one_draft_revision ON quotations (number)
    WHERE status = 'DRAFT' AND number IS NOT NULL;
CREATE INDEX idx_quotations_status_date ON quotations (status, business_date);
CREATE INDEX idx_quotations_customer ON quotations (customer_id);
CREATE INDEX idx_quotations_number ON quotations (number);

CREATE TABLE quotation_lines (
    id              INTEGER PRIMARY KEY,
    quotation_id    INTEGER NOT NULL REFERENCES quotations(id),
    line_no         INTEGER NOT NULL CHECK (line_no >= 1),
    -- NULL for a typed (sundry) line: the line has no stock item (F06 §6 convention).
    item_id         INTEGER REFERENCES items(id),
    item_code       TEXT,
    description     TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 200),
    unit            TEXT,
    qty             INTEGER NOT NULL CHECK (qty > 0),
    unit_price      INTEGER NOT NULL CHECK (unit_price >= 0),
    discount_bp     INTEGER NOT NULL DEFAULT 0 CHECK (discount_bp BETWEEN 0 AND 10000),
    discount_amount INTEGER NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    net_unit_price  INTEGER NOT NULL CHECK (net_unit_price >= 0),
    amount          INTEGER NOT NULL CHECK (amount >= 0),
    price_reason    TEXT,
    -- Quantity already put on invoice drafts or posted invoices (F08-FR-004, partial
    -- conversion). Only this column changes on an issued quotation.
    converted_qty   INTEGER NOT NULL DEFAULT 0 CHECK (converted_qty >= 0 AND converted_qty <= qty),
    UNIQUE (quotation_id, line_no)
);

CREATE INDEX idx_quotation_lines_quotation ON quotation_lines (quotation_id);

-- One row per quantity put on an invoice draft. The row is removed only when that
-- draft is discarded (see the guard below); once the invoice is posted it is kept.
CREATE TABLE quotation_invoice_links (
    id                 INTEGER PRIMARY KEY,
    quotation_id       INTEGER NOT NULL REFERENCES quotations(id),
    quotation_line_id  INTEGER NOT NULL REFERENCES quotation_lines(id),
    invoice_id         INTEGER NOT NULL REFERENCES sales_invoices(id),
    qty                INTEGER NOT NULL CHECK (qty > 0),
    created_at         TEXT NOT NULL,
    created_by         INTEGER NOT NULL REFERENCES users(id)
);

CREATE INDEX idx_quotation_links_quotation ON quotation_invoice_links (quotation_id);
CREATE INDEX idx_quotation_links_invoice ON quotation_invoice_links (invoice_id);

------------------------------------------------------------------------------
-- Insurance claim bills (F09 §4)
------------------------------------------------------------------------------

CREATE TABLE insurance_bills (
    id                  INTEGER PRIMARY KEY,
    number              TEXT,
    revision            INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
    status              TEXT NOT NULL CHECK (status IN ('DRAFT', 'ISSUED', 'CANCELLED')),
    business_date       TEXT NOT NULL
                        CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    customer_id         INTEGER REFERENCES customers(id),
    claimant_name       TEXT CHECK (claimant_name IS NULL OR length(trim(claimant_name)) BETWEEN 1 AND 120),
    claimant_address    TEXT,
    claimant_phone      TEXT,
    insurer_name        TEXT CHECK (insurer_name IS NULL OR length(trim(insurer_name)) BETWEEN 1 AND 120),
    policy_no           TEXT,
    claim_no            TEXT,
    vehicle_no          TEXT,
    vehicle_model       TEXT,
    salesperson_user_id INTEGER NOT NULL REFERENCES users(id),
    gross               INTEGER NOT NULL DEFAULT 0,
    discount            INTEGER NOT NULL DEFAULT 0 CHECK (discount >= 0),
    net_total           INTEGER NOT NULL DEFAULT 0 CHECK (net_total >= 0),
    notes               TEXT,
    superseded_by      INTEGER REFERENCES insurance_bills(id),
    cancel_reason       TEXT,
    cancelled_at        TEXT,
    cancelled_by        INTEGER REFERENCES users(id),
    issued_at           TEXT,
    issued_by           INTEGER REFERENCES users(id),
    printed_count       INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    created_at          TEXT NOT NULL,
    created_by          INTEGER NOT NULL REFERENCES users(id),
    updated_at          TEXT,
    updated_by          INTEGER REFERENCES users(id),
    row_version         INTEGER NOT NULL DEFAULT 1,
    UNIQUE (number, revision),
    CHECK (status = 'DRAFT' OR number IS NOT NULL),
    CHECK (status <> 'CANCELLED' OR cancelled_at IS NOT NULL)
);

CREATE UNIQUE INDEX ux_insurance_bills_one_draft_revision ON insurance_bills (number)
    WHERE status = 'DRAFT' AND number IS NOT NULL;
CREATE INDEX idx_insurance_bills_status_date ON insurance_bills (status, business_date);
CREATE INDEX idx_insurance_bills_insurer ON insurance_bills (insurer_name);
CREATE INDEX idx_insurance_bills_customer ON insurance_bills (customer_id);
CREATE INDEX idx_insurance_bills_number ON insurance_bills (number);

CREATE TABLE insurance_bill_lines (
    id              INTEGER PRIMARY KEY,
    bill_id         INTEGER NOT NULL REFERENCES insurance_bills(id),
    line_no         INTEGER NOT NULL CHECK (line_no >= 1),
    item_id         INTEGER REFERENCES items(id),
    item_code       TEXT,
    description     TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 200),
    unit            TEXT,
    qty             INTEGER NOT NULL CHECK (qty > 0),
    unit_price      INTEGER NOT NULL CHECK (unit_price >= 0),
    discount_bp     INTEGER NOT NULL DEFAULT 0 CHECK (discount_bp BETWEEN 0 AND 10000),
    discount_amount INTEGER NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    net_unit_price  INTEGER NOT NULL CHECK (net_unit_price >= 0),
    amount          INTEGER NOT NULL CHECK (amount >= 0),
    price_reason    TEXT,
    UNIQUE (bill_id, line_no)
);

CREATE INDEX idx_insurance_bill_lines_bill ON insurance_bill_lines (bill_id);

-- The sales invoices a bill was made from (F09-FR-003). Kept: a bill never deletes them.
CREATE TABLE insurance_bill_invoice_links (
    id          INTEGER PRIMARY KEY,
    bill_id     INTEGER NOT NULL REFERENCES insurance_bills(id),
    invoice_id  INTEGER NOT NULL REFERENCES sales_invoices(id),
    created_at  TEXT NOT NULL,
    created_by  INTEGER NOT NULL REFERENCES users(id),
    UNIQUE (bill_id, invoice_id)
);

CREATE INDEX idx_insurance_links_invoice ON insurance_bill_invoice_links (invoice_id);

------------------------------------------------------------------------------
-- Guards
------------------------------------------------------------------------------

-- Quotations: a DRAFT is editable; an issued row changes only in its status (along the
-- transitions below), its print count, its cancel, supersede and conversion fields.
CREATE TRIGGER quotations_status_transition BEFORE UPDATE OF status ON quotations
WHEN NEW.status IS NOT OLD.status AND NOT (
       (OLD.status = 'DRAFT' AND NEW.status IN ('ISSUED', 'CANCELLED'))
    OR (OLD.status = 'ISSUED' AND NEW.status IN ('CONVERTED', 'CANCELLED'))
    OR (OLD.status = 'CONVERTED' AND NEW.status = 'ISSUED'))
BEGIN
    SELECT RAISE(ABORT, 'quotations: illegal status change');
END;

CREATE TRIGGER quotations_issued_frozen BEFORE UPDATE ON quotations
WHEN OLD.status <> 'DRAFT'
 AND (NEW.kind IS NOT OLD.kind
   OR NEW.number IS NOT OLD.number
   OR NEW.revision IS NOT OLD.revision
   OR NEW.business_date IS NOT OLD.business_date
   OR NEW.valid_until IS NOT OLD.valid_until
   OR NEW.customer_id IS NOT OLD.customer_id
   OR NEW.customer_name IS NOT OLD.customer_name
   OR NEW.customer_address IS NOT OLD.customer_address
   OR NEW.customer_phone IS NOT OLD.customer_phone
   OR NEW.salesperson_user_id IS NOT OLD.salesperson_user_id
   OR NEW.mechanic_id IS NOT OLD.mechanic_id
   OR NEW.gross IS NOT OLD.gross
   OR NEW.discount IS NOT OLD.discount
   OR NEW.net_total IS NOT OLD.net_total
   OR NEW.notes IS NOT OLD.notes
   OR NEW.created_at IS NOT OLD.created_at
   OR NEW.created_by IS NOT OLD.created_by
   OR (OLD.superseded_by IS NOT NULL AND NEW.superseded_by IS NOT OLD.superseded_by))
BEGIN
    SELECT RAISE(ABORT, 'quotations: an issued quotation is immutable');
END;

CREATE TRIGGER quotations_no_delete BEFORE DELETE ON quotations
WHEN OLD.status <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'quotations: only a draft quotation may be deleted');
END;

CREATE TRIGGER quotation_lines_insert_guard BEFORE INSERT ON quotation_lines
WHEN (SELECT status FROM quotations WHERE id = NEW.quotation_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'quotation_lines: lines of an issued quotation are immutable');
END;

-- Only converted_qty may change on an issued quotation's line.
CREATE TRIGGER quotation_lines_update_guard BEFORE UPDATE ON quotation_lines
WHEN (SELECT status FROM quotations WHERE id = OLD.quotation_id) IS NOT 'DRAFT'
 AND (NEW.quotation_id IS NOT OLD.quotation_id
   OR NEW.line_no IS NOT OLD.line_no
   OR NEW.item_id IS NOT OLD.item_id
   OR NEW.item_code IS NOT OLD.item_code
   OR NEW.description IS NOT OLD.description
   OR NEW.unit IS NOT OLD.unit
   OR NEW.qty IS NOT OLD.qty
   OR NEW.unit_price IS NOT OLD.unit_price
   OR NEW.discount_bp IS NOT OLD.discount_bp
   OR NEW.discount_amount IS NOT OLD.discount_amount
   OR NEW.net_unit_price IS NOT OLD.net_unit_price
   OR NEW.amount IS NOT OLD.amount
   OR NEW.price_reason IS NOT OLD.price_reason)
BEGIN
    SELECT RAISE(ABORT, 'quotation_lines: lines of an issued quotation are immutable');
END;

CREATE TRIGGER quotation_lines_delete_guard BEFORE DELETE ON quotation_lines
WHEN (SELECT status FROM quotations WHERE id = OLD.quotation_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'quotation_lines: lines of an issued quotation are immutable');
END;

-- A link is written when a line is put on an invoice draft and removed only when that
-- draft is discarded. A posted (or voided) invoice keeps its links.
CREATE TRIGGER quotation_links_insert_guard BEFORE INSERT ON quotation_invoice_links
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'quotation_invoice_links: a link is made to a draft invoice only');
END;

CREATE TRIGGER quotation_links_no_update BEFORE UPDATE ON quotation_invoice_links
BEGIN
    SELECT RAISE(ABORT, 'quotation_invoice_links: a link is never changed');
END;

CREATE TRIGGER quotation_links_delete_guard BEFORE DELETE ON quotation_invoice_links
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'quotation_invoice_links: a link of a posted invoice is kept');
END;

-- Insurance bills: the same rules as quotations.
CREATE TRIGGER insurance_bills_status_transition BEFORE UPDATE OF status ON insurance_bills
WHEN NEW.status IS NOT OLD.status AND NOT (
       (OLD.status = 'DRAFT' AND NEW.status IN ('ISSUED', 'CANCELLED'))
    OR (OLD.status = 'ISSUED' AND NEW.status = 'CANCELLED'))
BEGIN
    SELECT RAISE(ABORT, 'insurance_bills: illegal status change');
END;

CREATE TRIGGER insurance_bills_issued_frozen BEFORE UPDATE ON insurance_bills
WHEN OLD.status <> 'DRAFT'
 AND (NEW.number IS NOT OLD.number
   OR NEW.revision IS NOT OLD.revision
   OR NEW.business_date IS NOT OLD.business_date
   OR NEW.customer_id IS NOT OLD.customer_id
   OR NEW.claimant_name IS NOT OLD.claimant_name
   OR NEW.claimant_address IS NOT OLD.claimant_address
   OR NEW.claimant_phone IS NOT OLD.claimant_phone
   OR NEW.insurer_name IS NOT OLD.insurer_name
   OR NEW.policy_no IS NOT OLD.policy_no
   OR NEW.claim_no IS NOT OLD.claim_no
   OR NEW.vehicle_no IS NOT OLD.vehicle_no
   OR NEW.vehicle_model IS NOT OLD.vehicle_model
   OR NEW.salesperson_user_id IS NOT OLD.salesperson_user_id
   OR NEW.gross IS NOT OLD.gross
   OR NEW.discount IS NOT OLD.discount
   OR NEW.net_total IS NOT OLD.net_total
   OR NEW.notes IS NOT OLD.notes
   OR NEW.created_at IS NOT OLD.created_at
   OR NEW.created_by IS NOT OLD.created_by
   OR (OLD.superseded_by IS NOT NULL AND NEW.superseded_by IS NOT OLD.superseded_by))
BEGIN
    SELECT RAISE(ABORT, 'insurance_bills: an issued bill is immutable');
END;

CREATE TRIGGER insurance_bills_no_delete BEFORE DELETE ON insurance_bills
WHEN OLD.status <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'insurance_bills: only a draft bill may be deleted');
END;

CREATE TRIGGER insurance_lines_insert_guard BEFORE INSERT ON insurance_bill_lines
WHEN (SELECT status FROM insurance_bills WHERE id = NEW.bill_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'insurance_bill_lines: lines of an issued bill are immutable');
END;

CREATE TRIGGER insurance_lines_update_guard BEFORE UPDATE ON insurance_bill_lines
WHEN (SELECT status FROM insurance_bills WHERE id = OLD.bill_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'insurance_bill_lines: lines of an issued bill are immutable');
END;

CREATE TRIGGER insurance_lines_delete_guard BEFORE DELETE ON insurance_bill_lines
WHEN (SELECT status FROM insurance_bills WHERE id = OLD.bill_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'insurance_bill_lines: lines of an issued bill are immutable');
END;

CREATE TRIGGER insurance_links_no_update BEFORE UPDATE ON insurance_bill_invoice_links
BEGIN
    SELECT RAISE(ABORT, 'insurance_bill_invoice_links: a link is never changed');
END;

CREATE TRIGGER insurance_links_no_delete BEFORE DELETE ON insurance_bill_invoice_links
BEGIN
    SELECT RAISE(ABORT, 'insurance_bill_invoice_links: a link is never removed');
END;

------------------------------------------------------------------------------
-- Built-in print layouts (F19-FR-003). The series QT, PF and INS are seeded by 0002.
------------------------------------------------------------------------------

INSERT INTO document_templates (doc_type, printer_kind, name, version, source, is_builtin, is_default, created_at, created_by) VALUES
    ('QUOTATION', 'DOT_MATRIX', 'Dot-matrix quotation', 1,
     '{"columns":100,"lines_per_page":30,"show":{"customer_address":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('QUOTATION', 'A4', 'A4 quotation', 1,
     '{"columns":100,"lines_per_page":40,"show":{"customer_address":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('QUOTATION', 'A5', 'A5 quotation', 1,
     '{"columns":80,"lines_per_page":26,"show":{"customer_address":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('INSURANCE_BILL', 'DOT_MATRIX', 'Dot-matrix insurance claim bill', 1,
     '{"columns":100,"lines_per_page":30,"show":{"signature_lines":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('INSURANCE_BILL', 'A4', 'A4 insurance claim bill', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('INSURANCE_BILL', 'A5', 'A5 insurance claim bill', 1,
     '{"columns":80,"lines_per_page":26,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1);
